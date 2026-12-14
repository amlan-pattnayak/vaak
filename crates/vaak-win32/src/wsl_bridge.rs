#[cfg(windows)]
use std::io::{BufRead, BufReader, Write};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(windows)]
use std::sync::Mutex;

#[cfg(windows)]
use anyhow::{anyhow, Result};
#[cfg(windows)]
use vaak_bridge_proto::{
    BridgeMethod, BridgeRequest, BridgeResponse, BridgeResult, InjectParams, NvimNormalPolicy,
    WslContext,
};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
struct BridgeProcess {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

#[cfg(windows)]
impl Drop for BridgeProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Persistent Windows-host client for the WSL2 `vaak-bridge --stdio` child process.
#[cfg(windows)]
pub struct WslBridgeClient {
    distro: String,
    proc: Mutex<Option<BridgeProcess>>,
    next_id: AtomicU64,
    connected: AtomicBool,
}

#[cfg(windows)]
impl WslBridgeClient {
    pub fn new(distro: impl Into<String>) -> Self {
        Self {
            distro: distro.into(),
            proc: Mutex::new(None),
            next_id: AtomicU64::new(1),
            connected: AtomicBool::new(false),
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    fn spawn_proc(&self) -> Result<BridgeProcess> {
        let mut cmd = Command::new("wsl.exe");
        cmd.creation_flags(CREATE_NO_WINDOW);
        if !self.distro.trim().is_empty() {
            cmd.args(["-d", self.distro.trim()]);
        }
        // Prefer user-local `~/.local/bin/vaak-bridge` first (no sudo needed to update), then system path.
        let mut child = cmd
            .args([
                "--",
                "sh",
                "-c",
                "if [ -x \"$HOME/.local/bin/vaak-bridge\" ]; then exec \"$HOME/.local/bin/vaak-bridge\" --stdio; elif [ -x /usr/local/bin/vaak-bridge ]; then exec /usr/local/bin/vaak-bridge --stdio; else exec vaak-bridge --stdio; fi",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("wsl bridge missing stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("wsl bridge missing stdout"))?;

        Ok(BridgeProcess {
            child,
            stdin,
            stdout: BufReader::new(stdout),
        })
    }

    fn call(&self, method: BridgeMethod) -> Result<BridgeResult> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let req = BridgeRequest { id, call: method };
        let line = serde_json::to_string(&req)?;

        let mut guard = self
            .proc
            .lock()
            .map_err(|_| anyhow!("wsl bridge mutex poisoned"))?;

        // Try once on existing proc; if dead/EOF, respawn once cleanly.
        for attempt in 0..2 {
            if guard.is_none() {
                match self.spawn_proc() {
                    Ok(p) => *guard = Some(p),
                    Err(e) => {
                        self.connected.store(false, Ordering::Relaxed);
                        return Err(e);
                    }
                }
            }

            let proc = guard.as_mut().unwrap();
            let io_res = (|| -> Result<BridgeResponse> {
                proc.stdin.write_all(line.as_bytes())?;
                proc.stdin.write_all(b"\n")?;
                proc.stdin.flush()?;

                let mut resp_line = String::new();
                let n = proc.stdout.read_line(&mut resp_line)?;
                if n == 0 {
                    return Err(anyhow!("vaak-bridge EOF"));
                }
                let resp: BridgeResponse = serde_json::from_str(resp_line.trim())?;
                Ok(resp)
            })();

            match io_res {
                Ok(resp) => {
                    self.connected.store(true, Ordering::Relaxed);
                    if let Some(err) = resp.error {
                        return Err(anyhow!("vaak-bridge error: {err}"));
                    }
                    return resp
                        .result
                        .ok_or_else(|| anyhow!("vaak-bridge returned empty result"));
                }
                Err(e) => {
                    *guard = None;
                    self.connected.store(false, Ordering::Relaxed);
                    if attempt == 1 {
                        return Err(e);
                    }
                }
            }
        }

        Err(anyhow!("vaak-bridge unreachable"))
    }

    /// Probes WSL2 tmux/Neovim/git context. Returns `None` if WSL or `vaak-bridge` is unavailable.
    pub fn get_context(&self) -> Option<WslContext> {
        match self.call(BridgeMethod::GetContext) {
            Ok(BridgeResult::Context(ctx)) => Some(ctx),
            _ => None,
        }
    }

    /// Cross-platform entry point used by `vaak-cli` (Windows WSL2 ignores host terminal PID).
    pub fn get_context_for_target(&self, _terminal_pid: u32) -> Option<WslContext> {
        self.get_context()
    }

    /// Injects text directly into Neovim (RPC) or tmux (`paste-buffer -p`).
    pub fn inject_text(
        &self,
        pane_id: Option<String>,
        text: &str,
        auto_send: bool,
    ) -> Result<String> {
        match self.call(BridgeMethod::InjectText(InjectParams {
            pane_id,
            text: text.to_string(),
            nvim_normal_policy: NvimNormalPolicy::Put,
            auto_send,
        }))? {
            BridgeResult::Injected { method } => Ok(method),
            _ => Err(anyhow!("unexpected bridge response to inject_text")),
        }
    }
}
