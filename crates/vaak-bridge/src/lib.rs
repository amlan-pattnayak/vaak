use std::collections::HashSet;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{anyhow, Context, Result};
use vaak_bridge_proto::{
    BridgeMethod, BridgeRequest, BridgeResponse, BridgeResult, InjectParams, NvimNormalPolicy,
    WslContext,
};

pub fn handle_request(req: BridgeRequest) -> BridgeResponse {
    match req.call {
        BridgeMethod::GetContext => match get_context() {
            Ok(ctx) => BridgeResponse {
                id: req.id,
                result: Some(BridgeResult::Context(ctx)),
                error: None,
            },
            Err(e) => BridgeResponse {
                id: req.id,
                result: None,
                error: Some(e.to_string()),
            },
        },
        BridgeMethod::InjectText(params) => match inject_text(&params) {
            Ok(method) => BridgeResponse {
                id: req.id,
                result: Some(BridgeResult::Injected { method }),
                error: None,
            },
            Err(e) => BridgeResponse {
                id: req.id,
                result: None,
                error: Some(e.to_string()),
            },
        },
    }
}

/// Queries the active Linux / WSL2 terminal context in priority order:
/// 1. `herdr` (native `herdr pane current` JSON API)
/// 2. `tmux` (if an active tmux session is running)
/// 3. `zellij` (if an active Zellij session is running)
/// 4. Direct PTY shell / coding agent (works with Rex, Ghostty, WezTerm, Windows Terminal, and bare Linux)
pub fn get_context() -> Result<WslContext> {
    if let Some(ctx) = get_herdr_context() {
        return Ok(ctx);
    }
    if let Some(ctx) = get_tmux_context() {
        return Ok(ctx);
    }
    if let Some(ctx) = get_zellij_context() {
        return Ok(ctx);
    }
    if let Some(ctx) = get_direct_pty_context() {
        return Ok(ctx);
    }
    Ok(WslContext::default())
}

/// Queries terminal context strictly scoped to a focused Linux terminal emulator PID.
///
/// Unlike global [`get_context`] (used in WSL2 where Windows cannot see Linux window PIDs),
/// this walks the focused terminal's descendant process subtree and only queries `herdr`,
/// `tmux`, or `zellij` when that multiplexer is actually running inside the focused terminal.
/// If `terminal_pid == 0` or no matching descendant exists, returns `WslContext::default()` so
/// dictation never hijacks an unrelated terminal window.
pub fn get_context_for_pid(terminal_pid: u32) -> Result<WslContext> {
    if terminal_pid == 0 {
        return Ok(WslContext::default());
    }
    #[cfg(unix)]
    {
        let descendants = collect_descendants(terminal_pid);
        if descendants.is_empty() {
            return Ok(WslContext::default());
        }

        // Check if a multiplexer client actually lives inside this focused terminal's subtree.
        for &pid in &descendants {
            if let Some(cmd) = read_proc_command(pid) {
                let lower = cmd.to_ascii_lowercase();
                if lower.contains("herdr") {
                    if let Some(ctx) = get_herdr_context() {
                        return Ok(ctx);
                    }
                } else if lower == "tmux" || lower.starts_with("tmux:") {
                    if let Some(ctx) = get_tmux_context_for_client(pid) {
                        return Ok(ctx);
                    }
                } else if lower.contains("zellij") {
                    if let Some(ctx) = get_zellij_context() {
                        return Ok(ctx);
                    }
                }
            }
        }

        // Plain terminal (no multiplexer in this window): inspect its deepest foreground process.
        if let Some(&leaf_pid) = descendants.last() {
            if let Some(leaf_cmd) = read_proc_command(leaf_pid) {
                let cwd = std::fs::read_link(format!("/proc/{leaf_pid}/cwd"))
                    .ok()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();
                let (git_branch, repo_terms) = harvest_git_context(&cwd);
                let (nvim_socket, nvim_mode) =
                    detect_nvim_for_process(leaf_pid, &leaf_cmd, &leaf_cmd);
                return Ok(WslContext {
                    in_tmux: false,
                    multiplexer: Some("direct".to_string()),
                    pane_id: None,
                    leaf_command: Some(leaf_cmd.clone()),
                    shell: Some(leaf_cmd),
                    cwd: if cwd.is_empty() { None } else { Some(cwd) },
                    git_branch,
                    repo_terms,
                    nvim_socket,
                    nvim_mode,
                });
            }
        }
    }
    Ok(WslContext::default())
}

#[cfg(unix)]
fn collect_descendants(root_pid: u32) -> Vec<u32> {
    let mut visited = HashSet::new();
    visited.insert(root_pid);
    let mut queue = std::collections::VecDeque::new();
    queue.push_back(root_pid);
    let mut out = Vec::new();

    while let Some(pid) = queue.pop_front() {
        if out.len() >= 128 {
            break;
        }
        let task_dir = format!("/proc/{pid}/task");
        let Ok(tasks) = std::fs::read_dir(&task_dir) else {
            continue;
        };
        for entry in tasks.flatten() {
            let children_path = entry.path().join("children");
            let Ok(raw) = std::fs::read_to_string(&children_path) else {
                continue;
            };
            for child in raw.split_whitespace().filter_map(|s| s.parse::<u32>().ok()) {
                if visited.insert(child) {
                    out.push(child);
                    queue.push_back(child);
                }
            }
        }
    }
    out
}

/// Parsed `herdr pane current`: pane id, the agent herdr reports (if any), a program name
/// guessed from the terminal title, and the cwd.
struct HerdrPane {
    pane_id: String,
    agent: Option<String>,
    title_guess: Option<String>,
    cwd: String,
}

fn parse_herdr_pane_json(raw: &str) -> Option<HerdrPane> {
    let val: serde_json::Value = serde_json::from_str(raw.trim()).ok()?;
    let pane = val.get("result")?.get("pane")?;
    let pane_id = pane.get("pane_id")?.as_str()?.to_string();
    let agent = pane
        .get("agent")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    // Only a guess: at a shell prompt the title is `user@host:~/dir`, which this reads as `dir`.
    let title_guess = pane
        .get("terminal_title_stripped")
        .and_then(|v| v.as_str())
        .and_then(|t| t.split_whitespace().next())
        .and_then(classify_script_arg);
    let cwd = pane
        .get("foreground_cwd")
        .and_then(|v| v.as_str())
        .or_else(|| pane.get("cwd").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();
    Some(HerdrPane {
        pane_id,
        agent,
        title_guess,
        cwd,
    })
}

/// From `herdr pane process-info --pane <id>`: the foreground process group id, and the name
/// herdr gives the first foreground process (e.g. `zsh` at a bare prompt, `nvim`, `sleep`).
fn parse_herdr_process_info(raw: &str) -> Option<(Option<u32>, Option<String>)> {
    let val: serde_json::Value = serde_json::from_str(raw.trim()).ok()?;
    let info = val.get("result")?.get("process_info")?;
    let pgid = info
        .get("foreground_process_group_id")
        .and_then(|v| v.as_u64())
        .and_then(|n| u32::try_from(n).ok());
    let name = info
        .get("foreground_processes")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|p| p.get("name"))
        .and_then(|v| v.as_str())
        .map(normalize_command_name)
        .filter(|s| !s.is_empty());
    Some((pgid, name))
}

/// `-zsh` (a login shell's argv[0]) → `zsh`.
fn normalize_command_name(name: &str) -> String {
    name.trim().trim_start_matches('-').to_string()
}

/// The program in the foreground of a herdr pane, for panes where herdr reports no agent.
fn herdr_foreground_command(bin: &str, pane_id: &str) -> Option<String> {
    let out = Command::new(bin)
        .args(["pane", "process-info", "--pane", pane_id])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let (pgid, name) = parse_herdr_process_info(&String::from_utf8_lossy(&out.stdout))?;
    // /proc names agents run through node/python (`node …/claude` → `claude`); herdr's name
    // is the kernel's 15-character `comm`.
    #[cfg(unix)]
    {
        if let Some(cmd) = pgid.and_then(read_proc_command) {
            let cmd = normalize_command_name(&cmd);
            if !cmd.is_empty() {
                return Some(cmd);
            }
        }
    }
    #[cfg(not(unix))]
    let _ = pgid;
    name
}

fn get_herdr_context() -> Option<WslContext> {
    // Check both `$HOME/.local/bin/herdr` and PATH `herdr` (wsl.exe non-login shells may not include ~/.local/bin).
    let bin = std::env::var("HOME")
        .ok()
        .map(|h| format!("{h}/.local/bin/herdr"))
        .filter(|p| Path::new(p).is_file())
        .unwrap_or_else(|| "herdr".to_string());

    let out = Command::new(&bin)
        .args(["pane", "current"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }

    let HerdrPane {
        pane_id,
        agent,
        title_guess,
        cwd,
    } = parse_herdr_pane_json(&String::from_utf8_lossy(&out.stdout))?;
    let (git_branch, repo_terms) = harvest_git_context(&cwd);
    let leaf = agent
        .or_else(|| herdr_foreground_command(&bin, &pane_id))
        .or(title_guess)
        .unwrap_or_else(|| "herdr".to_string());
    let (nvim_socket, nvim_mode) = detect_nvim_for_process(0, &leaf, "");

    Some(WslContext {
        in_tmux: false,
        multiplexer: Some("herdr".to_string()),
        pane_id: Some(pane_id),
        leaf_command: Some(leaf),
        shell: Some("herdr".to_string()),
        cwd: if cwd.is_empty() { None } else { Some(cwd) },
        git_branch,
        repo_terms,
        nvim_socket,
        nvim_mode,
    })
}

fn get_tmux_context() -> Option<WslContext> {
    get_tmux_context_target(None)
}

#[cfg(unix)]
fn get_tmux_context_for_client(client_pid: u32) -> Option<WslContext> {
    if let Ok(out) = Command::new("tmux")
        .args(["list-clients", "-F", "#{client_pid}\t#{client_tty}"])
        .output()
    {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                let mut parts = line.split('\t');
                let pid = parts.next().and_then(|s| s.trim().parse::<u32>().ok());
                let tty = parts.next().map(str::trim).filter(|s| !s.is_empty());
                if pid == Some(client_pid) {
                    if let Some(tty) = tty {
                        return get_tmux_context_target(Some(tty));
                    }
                }
            }
        }
    }
    get_tmux_context_target(None)
}

fn get_tmux_context_target(target_client: Option<&str>) -> Option<WslContext> {
    let mut cmd = Command::new("tmux");
    cmd.arg("display-message");
    if let Some(target) = target_client {
        cmd.args(["-t", target]);
    }
    let out = cmd
        .args([
            "-p",
            "#{pane_id}\t#{pane_pid}\t#{pane_current_command}\t#{pane_current_path}",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }

    let raw = String::from_utf8_lossy(&out.stdout);
    let parts: Vec<&str> = raw.trim_end_matches('\n').split('\t').collect();
    if parts.len() < 4 || parts[0].is_empty() {
        return None;
    }

    let pane_id = parts[0].to_string();
    let pane_pid: u32 = parts[1].parse().unwrap_or(0);
    let pane_cmd = parts[2].to_string();
    let cwd = parts[3].to_string();

    let (leaf_pid, leaf_cmd) = if pane_pid > 0 {
        find_leaf_process(pane_pid).unwrap_or((pane_pid, pane_cmd.clone()))
    } else {
        (0, pane_cmd.clone())
    };

    let (git_branch, repo_terms) = harvest_git_context(&cwd);
    let (nvim_socket, nvim_mode) = detect_nvim_for_process(leaf_pid, &leaf_cmd, &pane_cmd);

    Some(WslContext {
        in_tmux: true,
        multiplexer: Some("tmux".to_string()),
        pane_id: Some(pane_id),
        leaf_command: Some(leaf_cmd),
        shell: Some(pane_cmd),
        cwd: Some(cwd),
        git_branch,
        repo_terms,
        nvim_socket,
        nvim_mode,
    })
}

fn parse_active_zellij_session(stdout: &str) -> Option<String> {
    let mut fallback: Option<String> = None;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.contains("EXITED") {
            continue;
        }
        let name = trimmed.split_whitespace().next()?.to_string();
        if trimmed.contains("(current)") {
            return Some(name);
        }
        if fallback.is_none() {
            fallback = Some(name);
        }
    }
    fallback
}

fn get_zellij_context() -> Option<WslContext> {
    let out = Command::new("zellij")
        .args(["list-sessions", "--no-formatting"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let session = parse_active_zellij_session(&String::from_utf8_lossy(&out.stdout))?;

    // Enrich with active PTY leaf process + cwd + git + Neovim if available.
    let direct = get_direct_pty_context().unwrap_or_default();
    Some(WslContext {
        in_tmux: false,
        multiplexer: Some("zellij".to_string()),
        pane_id: Some(session),
        leaf_command: direct.leaf_command,
        shell: direct.shell,
        cwd: direct.cwd,
        git_branch: direct.git_branch,
        repo_terms: direct.repo_terms,
        nvim_socket: direct.nvim_socket,
        nvim_mode: direct.nvim_mode,
    })
}

/// Scans `/proc` for the most recently active PTY-attached interactive shell or coding agent.
/// Enables context awareness (leaf command, git repo terms, Neovim RPC) without tmux or Zellij.
fn get_direct_pty_context() -> Option<WslContext> {
    #[cfg(unix)]
    {
        let my_pid = std::process::id();
        let mut best: Option<(u32, String, String, String)> = None; // (pid, shell, leaf, cwd)

        let entries = std::fs::read_dir("/proc").ok()?;
        for entry in entries.flatten() {
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            if pid == my_pid {
                continue;
            }
            // Check if stdin (fd/0) is attached to a PTY (/dev/pts/*).
            let Ok(fd0) = std::fs::read_link(format!("/proc/{pid}/fd/0")) else {
                continue;
            };
            if !fd0.to_string_lossy().starts_with("/dev/pts/") {
                continue;
            }
            let Some(cmd) = read_proc_command(pid) else {
                continue;
            };
            let lower = cmd.to_ascii_lowercase();
            let is_shell = matches!(
                lower.as_str(),
                "zsh" | "bash" | "fish" | "nu" | "pwsh" | "sh"
            );
            let is_known_app = matches!(
                lower.as_str(),
                "claude"
                    | "codex"
                    | "herdr"
                    | "aider"
                    | "opencode"
                    | "gemini"
                    | "agy"
                    | "amp"
                    | "goose"
                    | "nvim"
            );
            if !is_shell && !is_known_app {
                continue;
            }
            let (leaf_pid, leaf_cmd) = find_leaf_process(pid).unwrap_or((pid, cmd.clone()));
            if leaf_pid == my_pid || leaf_cmd.eq_ignore_ascii_case("vaak-bridge") {
                continue;
            }
            let cwd = std::fs::read_link(format!("/proc/{leaf_pid}/cwd"))
                .or_else(|_| std::fs::read_link(format!("/proc/{pid}/cwd")))
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();

            // Prefer higher PID (more recently spawned interactive session), prioritizing known apps.
            let replace = match &best {
                None => true,
                Some((best_pid, _, best_leaf, _)) => {
                    let cur_is_app = !matches!(
                        leaf_cmd.to_ascii_lowercase().as_str(),
                        "zsh" | "bash" | "fish" | "nu" | "pwsh" | "sh"
                    );
                    let best_is_app = !matches!(
                        best_leaf.to_ascii_lowercase().as_str(),
                        "zsh" | "bash" | "fish" | "nu" | "pwsh" | "sh"
                    );
                    (cur_is_app && !best_is_app) || (cur_is_app == best_is_app && leaf_pid > *best_pid)
                }
            };
            if replace {
                best = Some((leaf_pid, cmd, leaf_cmd, cwd));
            }
        }

        let (leaf_pid, shell, leaf_cmd, cwd) = best?;
        let (git_branch, repo_terms) = harvest_git_context(&cwd);
        let (nvim_socket, nvim_mode) = detect_nvim_for_process(leaf_pid, &leaf_cmd, &shell);

        Some(WslContext {
            in_tmux: false,
            multiplexer: Some("direct".to_string()),
            pane_id: None,
            leaf_command: Some(leaf_cmd),
            shell: Some(shell),
            cwd: if cwd.is_empty() { None } else { Some(cwd) },
            git_branch,
            repo_terms,
            nvim_socket,
            nvim_mode,
        })
    }
    #[cfg(not(unix))]
    {
        None
    }
}

fn detect_nvim_for_process(
    leaf_pid: u32,
    leaf_cmd: &str,
    shell_cmd: &str,
) -> (Option<String>, Option<String>) {
    if leaf_cmd.eq_ignore_ascii_case("nvim") || shell_cmd.eq_ignore_ascii_case("nvim") {
        if let Some(sock) = find_nvim_socket(leaf_pid) {
            let mode = nvim_get_mode(&sock).ok();
            return (Some(sock), mode);
        }
    }
    (None, None)
}

/// Walks `/proc/<pid>/task/<pid>/children` to find the deepest foreground process and its command name.
fn find_leaf_process(root_pid: u32) -> Option<(u32, String)> {
    #[cfg(unix)]
    {
        let mut current = root_pid;
        for _ in 0..16 {
            let children_path = format!("/proc/{current}/task/{current}/children");
            let Ok(raw) = std::fs::read_to_string(&children_path) else {
                break;
            };
            let next = raw
                .split_whitespace()
                .filter_map(|s| s.parse::<u32>().ok())
                .last();
            match next {
                Some(child) if child != current => current = child,
                _ => break,
            }
        }
        let name = read_proc_command(current)?;
        Some((current, name))
    }
    #[cfg(not(unix))]
    {
        let _ = root_pid;
        None
    }
}

/// Normalizes a script path/name passed to `node`, `bun`, `python`, etc. into a known CLI agent name.
fn classify_script_arg(arg: &str) -> Option<String> {
    let stem = Path::new(arg).file_name().and_then(|s| s.to_str())?;
    let lower = stem.to_ascii_lowercase();
    for known in [
        "claude", "codex", "herdr", "aider", "opencode", "gemini", "agy", "amp", "goose",
    ] {
        if lower.contains(known) {
            return Some(known.to_string());
        }
    }
    Some(stem.to_string())
}

#[cfg(unix)]
fn read_proc_command(pid: u32) -> Option<String> {
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let args: Vec<String> = cmdline
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).to_string())
        .collect();
    if args.is_empty() {
        return std::fs::read_to_string(format!("/proc/{pid}/comm"))
            .ok()
            .map(|s| s.trim().to_string());
    }
    let first = Path::new(&args[0])
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&args[0])
        .to_string();

    // Distinguish `claude`, `codex`, `herdr`, `agy`, etc. when launched via `node` or `python`.
    if matches!(
        first.as_str(),
        "node" | "nodejs" | "bun" | "deno" | "python" | "python3"
    ) {
        for arg in args.iter().skip(1) {
            if arg.starts_with('-') {
                continue;
            }
            if let Some(name) = classify_script_arg(arg) {
                return Some(name);
            }
        }
    }
    Some(first)
}

fn harvest_git_context(cwd: &str) -> (Option<String>, Vec<String>) {
    if cwd.is_empty() {
        return (None, Vec::new());
    }
    let branch = Command::new("git")
        .args(["-C", cwd, "branch", "--show-current"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());

    let mut seen = HashSet::new();
    let mut terms = Vec::new();

    if let Ok(out) = Command::new("git")
        .args(["-C", cwd, "status", "--short"])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if let Some(path_str) = line.get(3..) {
                    let path_str = path_str.trim().trim_matches('"');
                    if let Some(fname) = Path::new(path_str).file_name().and_then(|s| s.to_str()) {
                        if seen.insert(fname.to_string()) {
                            terms.push(fname.to_string());
                            if terms.len() >= 15 {
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    (branch, terms)
}

fn find_nvim_socket(pid: u32) -> Option<String> {
    #[cfg(unix)]
    {
        let mut candidates = Vec::new();
        if let Ok(xdg) = std::env::var("XDG_RUNTIME_DIR") {
            if pid > 0 {
                candidates.push(format!("{xdg}/nvim.{pid}.0"));
            }
            if let Ok(entries) = std::fs::read_dir(&xdg) {
                for e in entries.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if name.starts_with("nvim.") && name.ends_with(".0") {
                        candidates.push(e.path().to_string_lossy().to_string());
                    }
                }
            }
        }
        for c in candidates {
            if Path::new(&c).exists() {
                return Some(c);
            }
        }
        None
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        None
    }
}

#[cfg(unix)]
fn nvim_rpc_call(socket: &str, method: &str, params: Vec<rmpv::Value>) -> Result<rmpv::Value> {
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    let mut stream =
        UnixStream::connect(socket).with_context(|| format!("failed to connect to {socket}"))?;
    stream.set_read_timeout(Some(Duration::from_millis(800)))?;
    stream.set_write_timeout(Some(Duration::from_millis(800)))?;

    // MessagePack-RPC request: [type=0, msgid=1, method, params]
    let req = rmpv::Value::Array(vec![
        rmpv::Value::from(0u64),
        rmpv::Value::from(1u64),
        rmpv::Value::from(method),
        rmpv::Value::Array(params),
    ]);
    rmpv::encode::write_value(&mut stream, &req)?;
    stream.flush()?;

    // Read response: [type=1, msgid=1, error, result]
    let resp = rmpv::decode::read_value(&mut stream)?;
    let arr = resp
        .as_array()
        .ok_or_else(|| anyhow!("unexpected nvim RPC response"))?;
    if arr.len() < 4 {
        return Err(anyhow!("short nvim RPC response"));
    }
    if !arr[2].is_nil() {
        return Err(anyhow!("nvim RPC error: {:?}", arr[2]));
    }
    Ok(arr[3].clone())
}

#[cfg(not(unix))]
fn nvim_rpc_call(_socket: &str, _method: &str, _params: Vec<rmpv::Value>) -> Result<rmpv::Value> {
    Err(anyhow!("nvim RPC requires Unix domain sockets"))
}

fn nvim_get_mode(socket: &str) -> Result<String> {
    let val = nvim_rpc_call(socket, "nvim_get_mode", vec![])?;
    if let Some(map) = val.as_map() {
        for (k, v) in map {
            if k.as_str() == Some("mode") {
                if let Some(m) = v.as_str() {
                    return Ok(m.to_string());
                }
            }
        }
    }
    Err(anyhow!("nvim_get_mode missing mode field"))
}

pub fn inject_text(params: &InjectParams) -> Result<String> {
    // 1. Check if active tmux pane is Neovim with a live RPC socket.
    let ctx = get_context().unwrap_or_default();
    if let Some(sock) = ctx.nvim_socket.as_deref() {
        let mode = nvim_get_mode(sock).unwrap_or_else(|_| "i".to_string());
        let is_insert_like = mode.starts_with('i') || mode.starts_with('R') || mode.starts_with('t');
        if is_insert_like {
            nvim_rpc_call(
                sock,
                "nvim_paste",
                vec![
                    rmpv::Value::from(params.text.as_str()),
                    rmpv::Value::from(true),
                    rmpv::Value::from(-1i64),
                ],
            )?;
            return Ok("nvim_paste".to_string());
        }

        match params.nvim_normal_policy {
            NvimNormalPolicy::Put => {
                let lines: Vec<rmpv::Value> = params
                    .text
                    .split('\n')
                    .map(|l| rmpv::Value::from(l))
                    .collect();
                nvim_rpc_call(
                    sock,
                    "nvim_put",
                    vec![
                        rmpv::Value::Array(lines),
                        rmpv::Value::from("c"),
                        rmpv::Value::from(true),
                        rmpv::Value::from(true),
                    ],
                )?;
                return Ok("nvim_put".to_string());
            }
            NvimNormalPolicy::AutoInsert => {
                nvim_rpc_call(
                    sock,
                    "nvim_feedkeys",
                    vec![
                        rmpv::Value::from("a"),
                        rmpv::Value::from("n"),
                        rmpv::Value::from(false),
                    ],
                )?;
                nvim_rpc_call(
                    sock,
                    "nvim_paste",
                    vec![
                        rmpv::Value::from(params.text.as_str()),
                        rmpv::Value::from(true),
                        rmpv::Value::from(-1i64),
                    ],
                )?;
                return Ok("nvim_auto_insert_paste".to_string());
            }
            NvimNormalPolicy::YankOnly => {
                nvim_rpc_call(
                    sock,
                    "nvim_call_function",
                    vec![
                        rmpv::Value::from("setreg"),
                        rmpv::Value::Array(vec![
                            rmpv::Value::from("+"),
                            rmpv::Value::from(params.text.as_str()),
                        ]),
                    ],
                )?;
                return Ok("nvim_yank".to_string());
            }
        }
    }

    // 2. If active multiplexer is Zellij, inject via `zellij action write-chars`.
    if ctx.multiplexer.as_deref() == Some("zellij") {
        let mut cmd = Command::new("zellij");
        if let Some(session) = params.pane_id.as_deref().or(ctx.pane_id.as_deref()) {
            cmd.args(["--session", session]);
        }
        let out = cmd
            .args(["action", "write-chars", &params.text])
            .output()
            .context("failed to run zellij action write-chars")?;
        if !out.status.success() {
            return Err(anyhow!(
                "zellij write-chars failed: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        if params.auto_send {
            let mut enter = Command::new("zellij");
            if let Some(session) = params.pane_id.as_deref().or(ctx.pane_id.as_deref()) {
                enter.args(["--session", session]);
            }
            let _ = enter.args(["action", "write", "13"]).status();
        }
        return Ok("zellij_write".to_string());
    }

    // 3. Otherwise inject into tmux pane using a dedicated named buffer + bracketed paste (-p).
    let pane_id = params
        .pane_id
        .as_deref()
        .or(ctx.pane_id.as_deref())
        .ok_or_else(|| anyhow!("no active tmux pane_id for injection"))?;

    let mut load = Command::new("tmux")
        .args(["load-buffer", "-b", "vaak", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .context("failed to spawn tmux load-buffer")?;

    if let Some(mut stdin) = load.stdin.take() {
        stdin.write_all(params.text.as_bytes())?;
    }
    let load_out = load.wait_with_output()?;
    if !load_out.status.success() {
        return Err(anyhow!(
            "tmux load-buffer failed: {}",
            String::from_utf8_lossy(&load_out.stderr)
        ));
    }

    let paste_out = Command::new("tmux")
        .args(["paste-buffer", "-p", "-d", "-b", "vaak", "-t", pane_id])
        .output()
        .context("failed to run tmux paste-buffer")?;
    if !paste_out.status.success() {
        return Err(anyhow!(
            "tmux paste-buffer failed: {}",
            String::from_utf8_lossy(&paste_out.stderr)
        ));
    }

    if params.auto_send {
        let _ = Command::new("tmux")
            .args(["send-keys", "-t", pane_id, "Enter"])
            .status();
    }

    Ok("tmux_paste".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_herdr_pane_current_json() {
        let raw = r#"{"id":"cli:pane:current","result":{"pane":{"agent":"agy","cwd":"/home/user/vaak","foreground_cwd":"/home/user/vaak","pane_id":"w5:pAN","terminal_title_stripped":"agy --conversation=123"},"type":"pane_current"}}"#;
        let pane = parse_herdr_pane_json(raw).expect("valid herdr pane json");
        assert_eq!(pane.pane_id, "w5:pAN");
        assert_eq!(pane.agent.as_deref(), Some("agy"));
        assert_eq!(pane.cwd, "/home/user/vaak");
    }

    #[test]
    fn bare_shell_pane_title_is_only_a_guess() {
        // herdr 0.9.5, a zsh prompt: no agent, and the title's first word is `user@host:~/dir`.
        let raw = r#"{"id":"cli:pane:current","result":{"pane":{"agent":null,"cwd":"/home/user/projects/vaak","pane_id":"w5:pAQ","terminal_title_stripped":"user@laptop:~/projects/vaak"},"type":"pane_current"}}"#;
        let pane = parse_herdr_pane_json(raw).expect("valid herdr pane json");
        assert_eq!(pane.agent, None);
        // The old code used this as the running program, so the badge read `herdr · vaak`.
        assert_eq!(pane.title_guess.as_deref(), Some("vaak"));
    }

    #[test]
    fn parses_herdr_process_info_for_a_bare_shell() {
        // `herdr pane process-info --pane w5:pAQ` on herdr 0.9.5.
        let raw = r#"{"id":"cli:pane:process_info","result":{"process_info":{"foreground_process_group_id":12855,"foreground_processes":[{"argv":["/usr/bin/zsh"],"cmdline":"/usr/bin/zsh","cwd":"/home/user/projects/vaak","name":"zsh","pid":12855}],"pane_id":"w5:pAQ","shell_pid":12855},"type":"pane_process_info"}}"#;
        assert_eq!(
            parse_herdr_process_info(raw),
            Some((Some(12855), Some("zsh".to_string())))
        );
        let login = r#"{"result":{"process_info":{"foreground_process_group_id":7,"foreground_processes":[{"name":"-bash","pid":7}]}}}"#;
        assert_eq!(
            parse_herdr_process_info(login),
            Some((Some(7), Some("bash".to_string())))
        );
        assert_eq!(parse_herdr_process_info("not json"), None);
    }

    #[test]
    fn parses_active_zellij_session_ignoring_exited() {
        let sample = "old-session [EXITED - attach to resurrect]\ndev-box [Created 2m ago] (current)\nother [Created 10m ago]\n";
        assert_eq!(parse_active_zellij_session(sample).as_deref(), Some("dev-box"));

        let no_current = "old [EXITED]\nmain [Created 5m ago]\n";
        assert_eq!(parse_active_zellij_session(no_current).as_deref(), Some("main"));
    }

    #[test]
    fn classifies_wrapped_cli_agents() {
        assert_eq!(
            classify_script_arg("/usr/local/lib/node_modules/@anthropic/claude-code/cli.js")
                .as_deref(),
            Some("cli.js")
        );
        assert_eq!(
            classify_script_arg("/home/user/.local/bin/herdr").as_deref(),
            Some("herdr")
        );
        assert_eq!(
            classify_script_arg("/opt/bin/claude-cli").as_deref(),
            Some("claude")
        );
        assert_eq!(
            classify_script_arg("/usr/bin/opencode").as_deref(),
            Some("opencode")
        );
    }

    #[test]
    fn get_context_for_pid_zero_does_not_leak_global_multiplexer() {
        let ctx = get_context_for_pid(0).expect("pid 0 returns empty context");
        assert!(!ctx.in_tmux);
        assert!(ctx.multiplexer.is_none());
        assert!(ctx.pane_id.is_none());
        assert!(!ctx.can_bridge_inject());
    }
}
