use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::Result;
use vaak_core::config::{
    default_config_root, detect_nvidia_cuda_version, ensure_default_workspace,
    is_local_stt_model_ready, load_modes, path_size_mb, resolve_llama_bin, resolve_mode,
    resolve_onnx_bin, resolve_whisper_bin, DictionaryConfig, ResolvedLlm, ResolvedStt, VaakConfig,
};
use vaak_core::ipc::ipc_endpoint_display;
use vaak_core::pipeline::{
    effective_auto_send, effective_mode_system_prompt, format_target_badge, is_transform_mode,
    is_windows_shell_title, prepare_cleanup_stage,
};
use vaak_core::plugins::{ensure_default_plugins, PluginRegistry};
use vaak_core::sidecar::{CleanupVerdict, SidecarManager};
use vaak_core::wav::{encode_wav_16khz, trim_silence, TARGET_SAMPLE_RATE};

#[cfg(windows)]
mod sys {
    pub use vaak_win32::action::{
        ActionFailure, ActionOutcome, Win32ActionExecutor as PlatformActionExecutor,
    };
    pub use vaak_win32::audio::{
        default_input_device_name, WasapiAudioCapture as PlatformAudioCapture,
    };
    pub use vaak_win32::clipboard::{
        capture_selection_text, write_clipboard_only, SelectionCapture,
        Win32ClipboardInjector as PlatformClipboardInjector,
    };
    pub use vaak_win32::context::Win32ContextDetector as PlatformContextDetector;
    pub use vaak_win32::hotkey::wait_modifiers_released;
    pub use vaak_win32::hotkey::Win32HotkeyProvider as PlatformHotkeyProvider;
    pub use vaak_win32::ipc_server::{run_ipc_server, IpcCommand, IpcServerHandles};
    pub use vaak_win32::memory::{gpu_bytes_by_process, processes_mb, system_mb};
    pub use vaak_win32::sound::{play as play_sound, SoundCue};
    pub use vaak_win32::wsl_bridge::WslBridgeClient as PlatformBridgeClient;
    pub use vaak_win32::SingleInstanceGuard;
    pub const SETTINGS_BIN: &str = "vaak-settings.exe";
}

#[cfg(target_os = "linux")]
mod sys {
    pub use vaak_linux::action::{
        ActionFailure, ActionOutcome, LinuxActionExecutor as PlatformActionExecutor,
    };
    pub use vaak_linux::audio::{
        default_input_device_name, LinuxAudioCapture as PlatformAudioCapture,
    };
    pub use vaak_linux::clipboard::{
        capture_selection_text, write_clipboard_only, SelectionCapture,
        LinuxClipboardInjector as PlatformClipboardInjector,
    };
    pub use vaak_linux::context::LinuxContextDetector as PlatformContextDetector;
    pub use vaak_linux::hotkey::wait_modifiers_released;
    pub use vaak_linux::hotkey::LinuxHotkeyProvider as PlatformHotkeyProvider;
    pub use vaak_linux::ipc_server::{run_ipc_server, IpcCommand, IpcServerHandles};
    pub use vaak_linux::memory::{gpu_bytes_by_process, processes_mb, system_mb};
    pub use vaak_linux::sound::{play as play_sound, SoundCue};
    pub use vaak_linux::wsl_bridge::WslBridgeClient as PlatformBridgeClient;
    pub use vaak_linux::SingleInstanceGuard;
    pub const SETTINGS_BIN: &str = "vaak-settings";
}

fn config_root() -> PathBuf {
    default_config_root()
}

fn check_gpu() -> String {
    match Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total,memory.free",
            "--format=csv,noheader",
        ])
        .output()
    {
        Ok(out) if out.status.success() => {
            format!("PASS  {}", String::from_utf8_lossy(&out.stdout).trim())
        }
        _ => "WARN  nvidia-smi not found (CPU or BYOK fallback required)".to_string(),
    }
}

#[cfg(any(windows, target_os = "linux"))]
/// The graphics card's memory in use, split into vaak's share (`vaak_pids`: itself and its model servers) and other
/// apps when per-process counters say; one "In use" figure when they don't.
fn query_gpu_status(vaak_pids: &[u32]) -> Option<vaak_core::ipc::GpuStatus> {
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    use vaak_core::ipc::{GpuPart, GpuStatus};

    // At most 3 s: a reading that hangs is stopped and skipped, so the sampler (and the meters) never freeze on it.
    let mut cmd = Command::new("nvidia-smi");
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let mut child = cmd
        .args([
            "--query-gpu=name,memory.total,memory.used",
            "--format=csv,noheader,nounits",
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    // one short line, well inside the pipe's buffer, so reading after the exit can't stall
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&out.stdout);
    let parts: Vec<&str> = line.trim().split(',').map(|s| s.trim()).collect();
    if parts.len() < 3 {
        return None;
    }
    let name = parts[0].to_string();
    let total_mb = parts[1].parse::<u64>().ok()?;
    let used_mb = parts[2].parse::<u64>().unwrap_or(0);
    let by_process = sys::gpu_bytes_by_process();
    let parts = if by_process.is_empty() {
        vec![GpuPart { label: "In use".to_string(), mb: used_mb }]
    } else {
        let vaak_bytes: u64 = by_process
            .iter()
            .filter(|(pid, _)| vaak_pids.contains(*pid))
            .map(|(_, b)| *b)
            .sum();
        let vaak_mb = (vaak_bytes / (1024 * 1024)).min(used_mb);
        vec![
            GpuPart { label: "vaak".to_string(), mb: vaak_mb },
            GpuPart { label: "Other apps".to_string(), mb: used_mb - vaak_mb },
        ]
    };
    Some(GpuStatus { name, total_mb, parts })
}

fn run_doctor(root: &Path) -> Result<()> {
    println!("vaak doctor — config root: {}\n", root.display());
    println!("[GPU]    {}", check_gpu());

    let cfg_path = root.join("config.toml");
    match VaakConfig::load(&cfg_path) {
        Ok(cfg) => {
            println!("[Config] PASS  loaded {}", cfg_path.display());
            let w_bin = resolve_whisper_bin(root, &cfg.stt.local_bin).is_some();
            let o_bin = resolve_onnx_bin(root, &cfg.stt.onnx_bin).is_some();
            let l_bin = resolve_llama_bin(root, &cfg.llm.local_bin).is_some();
            println!(
                "[Bins]   {}  vaak-stt-onnx={} | whisper-server={} | llama-server={}",
                if o_bin || w_bin { "PASS" } else { "WARN" },
                if o_bin { "present" } else { "missing" },
                if w_bin { "present" } else { "optional/missing" },
                if l_bin { "present" } else { "optional/missing" },
            );
            let stt_ok = is_local_stt_model_ready(
                &root.join(&cfg.stt.local_model),
                cfg.stt.effective_local_engine(),
            );
            let llm_ok = root.join(&cfg.llm.local_model).exists();
            println!(
                "[Models] {}  stt ({})={} | llm={}",
                if stt_ok { "PASS" } else { "WARN" },
                cfg.stt.effective_local_engine().as_str(),
                if stt_ok {
                    "present"
                } else {
                    "missing (download in Settings → Models)"
                },
                if llm_ok {
                    "present"
                } else {
                    "optional/missing"
                },
            );
            println!(
                "[BYOK]   INFO  groq.enabled={} (local-only default)",
                cfg.byok.groq.enabled
            );
        }
        Err(e) => {
            println!("[Config] FAIL  {e}");
        }
    }

    let dict_path = root.join("dictionary.toml");
    match DictionaryConfig::load(&dict_path) {
        Ok(d) => println!(
            "[Dict]   PASS  {} prime terms, {} phonetic rules",
            d.whisper_prime.terms.len(),
            d.phonetic_map.len()
        ),
        Err(e) => println!("[Dict]   WARN  {e}"),
    }

    let modes_dir = root.join("modes");
    match load_modes(&modes_dir) {
        Ok(modes) => {
            let names: Vec<String> = modes.iter().map(|m| m.id.clone()).collect();
            println!("[Modes]  PASS  {} loaded ({})", modes.len(), names.join(", "));
        }
        Err(e) => println!("[Modes]  WARN  {e}"),
    }

    ensure_default_plugins(root);
    let plugins_dir = root.join("plugins");
    match PluginRegistry::load_dir(&plugins_dir) {
        Ok(reg) => {
            let names: Vec<String> = reg.plugins().iter().map(|p| p.id.clone()).collect();
            println!(
                "[Plugin] PASS  {} loaded ({})",
                names.len(),
                if names.is_empty() {
                    "none".to_string()
                } else {
                    names.join(", ")
                }
            );
            for e in reg.load_errors() {
                println!("[Plugin] WARN  skipped {e}");
            }
        }
        Err(e) => println!("[Plugin] WARN  {e}"),
    }

    #[cfg(target_os = "linux")]
    {
        let sess = vaak_linux::session_display_label();
        let evdev_n = vaak_linux::hotkey::evdev_keyboard_count();
        println!(
            "[Linux]  {}  session={sess} | evdev keyboards={evdev_n}{}",
            if evdev_n > 0 || sess == "X11" { "PASS" } else { "WARN" },
            if evdev_n == 0 {
                " (run `sudo usermod -aG input $USER` for Wayland hotkeys)"
            } else {
                ""
            }
        );
        let mic = sys::default_input_device_name();
        println!(
            "[Audio]  {}  default mic={}",
            if mic.is_some() { "PASS" } else { "WARN" },
            mic.as_deref().unwrap_or("none detected")
        );
    }

    Ok(())
}

#[cfg(any(windows, target_os = "linux"))]
async fn run_test_record(root: &Path) -> Result<()> {
    use vaak_core::ports::{AudioCapture, TargetContext};

    let cfg = VaakConfig::load(&root.join("config.toml"))?;
    let dict = DictionaryConfig::load(&root.join("dictionary.toml")).unwrap_or_default();
    let modes = load_modes(&root.join("modes"))?;
    let mode = resolve_mode(
        &modes,
        &cfg.general.default_mode,
        &TargetContext::default(),
        false,
    )
    .expect("at least one mode profile");

    println!("Starting local speech sidecar (+ llama-server if configured)...");
    let sidecars = SidecarManager::start(&cfg, root)?;
    sidecars.wait_ready(Duration::from_secs(45)).await?;
    println!("Sidecars ready! Speak now for 5 seconds...");

    let audio = sys::PlatformAudioCapture::new();
    audio.start_recording(Box::new(|_| {}))?;
    tokio::time::sleep(Duration::from_secs(5)).await;
    let raw_pcm = audio.stop_recording()?;

    let t0 = Instant::now();
    let trimmed = trim_silence(&raw_pcm, TARGET_SAMPLE_RATE, 0.008);
    if trimmed.len() < (TARGET_SAMPLE_RATE as usize / 4) {
        println!(
            "No speech detected above threshold (captured {} samples).",
            raw_pcm.len()
        );
        return Ok(());
    }
    let wav = encode_wav_16khz(&trimmed);
    let vad_ms = t0.elapsed().as_millis();

    let t_stt = Instant::now();
    let prime = dict.build_whisper_prompt(&[]);
    let raw_text = match cfg.resolve_stt() {
        ResolvedStt::External {
            id,
            provider,
            model,
            ..
        } => {
            sidecars
                .transcribe_provider(&id, &provider, &model, &cfg.stt.language, wav, &prime)
                .await?
        }
        ResolvedStt::LocalSidecar => {
            let lang = if cfg.stt.effective_local_engine().is_onnx() {
                cfg.stt.language.as_str()
            } else {
                ""
            };
            sidecars.transcribe_wav_lang(wav, &prime, lang).await?
        }
    };
    let stt_ms = t_stt.elapsed().as_millis();

    let (tier0_text, run_llm) = prepare_cleanup_stage(&raw_text, &cfg, &dict, mode)?;

    let t_llm = Instant::now();
    let final_text = if run_llm && !tier0_text.is_empty() {
        match cfg.resolve_llm() {
            ResolvedLlm::External {
                id,
                provider,
                model,
                ..
            } => match sidecars
                .cleanup_provider_checked(
                    &id,
                    &provider,
                    &model,
                    &mode.prompt.system,
                    &dict.whisper_prime.terms,
                    &tier0_text,
                )
                .await?
            {
                CleanupVerdict::Accepted(text) => text,
                CleanupVerdict::Rejected { .. } => tier0_text.clone(),
            },
            ResolvedLlm::LocalSidecar => {
                sidecars
                    .cleanup_text(&mode.prompt.system, &dict.whisper_prime.terms, &tier0_text)
                    .await?
            }
            ResolvedLlm::None => tier0_text.clone(),
        }
    } else {
        tier0_text.clone()
    };
    let llm_ms = t_llm.elapsed().as_millis();

    println!("\n--- vaak test-record ---");
    println!("Raw STT ({stt_ms} ms): {raw_text}");
    println!("Tier 0:              {tier0_text}");
    println!(
        "Final ({llm_ms} ms, total {} ms): {final_text}",
        vad_ms + stt_ms + llm_ms
    );
    Ok(())
}

/// Pill message and History note for a dictation that couldn't be pasted because the clipboard
/// couldn't be used (another app holding it open, or a failed write). The text survives in History,
/// unless history is turned off (`history_limit = 0`), so the pill only points there when it's on.
#[cfg(any(windows, target_os = "linux"))]
fn paste_failed_messages(history_on: bool) -> (String, String) {
    let pill = if history_on {
        "Not pasted — copy it from History"
    } else {
        "Not pasted — clipboard unavailable"
    };
    (
        pill.to_string(),
        "Couldn't use the clipboard, so this wasn't pasted. Copy it from here.".to_string(),
    )
}

/// Pill text and History note for a voice action that stopped part-way
/// ([`ActionOutcome::Failed`]). Every note says earlier steps may have run, because any step
/// can follow others (a custom pack may send keys or paste before it opens a page).
#[cfg(any(windows, target_os = "linux"))]
fn action_failed_messages(failure: sys::ActionFailure) -> (&'static str, &'static str) {
    match failure {
        sys::ActionFailure::Launch => (
            "Couldn't open the browser",
            "Couldn't open the page in your browser, so this command stopped there. Earlier steps of the command may have run.",
        ),
        sys::ActionFailure::Keys => (
            "Couldn't send the keys",
            "Couldn't send this command's keystrokes, and no recovery copy was made. Earlier steps of the command may have run.",
        ),
        sys::ActionFailure::WindowChanged => (
            "Window changed — command stopped",
            "A different app came to the front, so this command stopped before its next step, and no recovery copy was made. Earlier steps of the command may have run.",
        ),
        sys::ActionFailure::AppNotFound => (
            "App isn't open — command stopped",
            "This command works in another app, and no open window of that app was found (or it did not come to the front in time), so the command stopped there. Earlier steps of the command may have run.",
        ),
        sys::ActionFailure::FocusRefused => (
            "Couldn't switch windows — command stopped",
            "This command needed to bring another window to the front and could not, so it stopped there. Earlier steps of the command may have run.",
        ),
        sys::ActionFailure::ModifierHeld => (
            "Ctrl or Shift held — command stopped",
            "Ctrl or Shift was held while this command was running, so it stopped before its next keystroke. Earlier steps of the command may have run.",
        ),
    }
}

/// Pill shown when a past dictation is copied for the user to paste (History → Paste elsewhere /
/// Play, tray → Replay). Those requests come from Settings or the tray, so the window in front
/// is not where the text belongs, and vaak copies instead of pasting.
#[cfg(any(windows, target_os = "linux"))]
const COPIED_FOR_PASTE: &str = "Copied — press Ctrl+V where you want it";
/// Reply to a Dictionary voice sample or test sentence asked for while a dictation is recording.
const MIC_BUSY_DICTATING: &str = "vaak is recording a dictation — finish it, then try again";

/// Hides the pill after `ms`, for messages that should only show briefly.
#[cfg(any(windows, target_os = "linux"))]
/// Counts recordings started. A delayed pill hide belongs to the recording that scheduled it:
/// if another has started since, the pill is showing that one's progress and must stay.
///
/// A mutex, not an atomic: a delayed hide holds it across "is this still my recording?" and
/// the hide itself, and a new recording takes it to count itself before it shows anything.
/// So the hide either finishes before the new recording's first pill state, or sees the new
/// count and does nothing. It can never land in between.
static RECORDINGS_STARTED: std::sync::Mutex<u64> = std::sync::Mutex::new(0);

/// Marks the start of a recording. Call before showing any pill state for it.
fn note_recording_started() {
    *RECORDINGS_STARTED.lock().unwrap_or_else(|e| e.into_inner()) += 1;
}

/// Hides the pill after `ms`, unless a new recording has started in the meantime.
fn hide_hud_after(hud: &std::sync::Arc<dyn vaak_core::ports::HudOverlay>, ms: u64) {
    let hud = std::sync::Arc::clone(hud);
    let scheduled_in = *RECORDINGS_STARTED.lock().unwrap_or_else(|e| e.into_inner());
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(ms)).await;
        // Held across the check and the hide; no await in between.
        let started = RECORDINGS_STARTED.lock().unwrap_or_else(|e| e.into_inner());
        if *started == scheduled_in {
            hud.set_state(vaak_core::ports::HudState::Hidden);
        }
    });
}

/// The "what can I say" list for the current hold of the command key. The daemon loop, the
/// microphone callback and the timers that open and close the list all read and change it, so
/// it sits behind a mutex. The lock is never held across an await.
#[cfg(any(windows, target_os = "linux"))]
#[derive(Default)]
struct ListHold {
    /// The hold the list may open for. `None` when the command key is not held.
    hold_id: Option<u64>,
    silence: vaak_core::command_list::SilentHold,
    /// What this window can be told, worked out when the hold began.
    list: Option<vaak_core::command_list::CommandList>,
    /// The short list is on screen for this hold.
    shown: bool,
    /// The full list is on screen after "more". It stays through the next hold.
    pinned: bool,
    /// Counts pins, so a close timer closes only the pin that set it.
    pin_id: u64,
}

#[cfg(any(windows, target_os = "linux"))]
type SharedListHold = std::sync::Arc<std::sync::Mutex<ListHold>>;

/// How long the full list stays up waiting for a command before it closes by itself.
#[cfg(any(windows, target_os = "linux"))]
const PINNED_LIST_MS: u64 = 20_000;

#[cfg(any(windows, target_os = "linux"))]
fn lock_list(state: &SharedListHold) -> std::sync::MutexGuard<'_, ListHold> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

/// Shows the short list once the command key has been held in silence for
/// `SilentHold::OPEN_AFTER_MS`. It does nothing if the key was let go, if another hold has
/// begun, if anything was said, or if the full list is already up.
#[cfg(any(windows, target_os = "linux"))]
fn open_list_after_silence(
    hud: &std::sync::Arc<dyn vaak_core::ports::HudOverlay>,
    state: &SharedListHold,
    hold_id: u64,
) {
    use vaak_core::command_list::{CommandPanel, SilentHold};
    let hud = std::sync::Arc::clone(hud);
    let state = std::sync::Arc::clone(state);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(SilentHold::OPEN_AFTER_MS)).await;
        let mut st = lock_list(&state);
        if st.hold_id != Some(hold_id) || st.pinned || st.silence.heard_speech() {
            return;
        }
        let Some(list) = st.list.clone().filter(|l| !l.is_empty()) else {
            return;
        };
        // `false` from a pill that cannot draw the list: then nothing is "shown", and "more"
        // stays an ordinary word.
        st.shown = hud.set_command_panel(Some(CommandPanel { list, full: false }));
    });
}

/// Closes the full list after `PINNED_LIST_MS` if no command came. A hold in progress is left
/// alone: its release closes the list.
#[cfg(any(windows, target_os = "linux"))]
fn close_pinned_list_later(
    hud: &std::sync::Arc<dyn vaak_core::ports::HudOverlay>,
    state: &SharedListHold,
    pin_id: u64,
) {
    let hud = std::sync::Arc::clone(hud);
    let state = std::sync::Arc::clone(state);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(PINNED_LIST_MS)).await;
        let mut st = lock_list(&state);
        if st.pinned && st.pin_id == pin_id && st.hold_id.is_none() {
            st.pinned = false;
            hud.set_command_panel(None);
        }
    });
}

/// Closes the list when the handling of a released key ends, however it ends (there are many
/// early exits between the release and the command running). `keep` leaves it up, for "more".
#[cfg(any(windows, target_os = "linux"))]
struct ListGuard {
    hud: std::sync::Arc<dyn vaak_core::ports::HudOverlay>,
    state: SharedListHold,
    up: bool,
}

#[cfg(any(windows, target_os = "linux"))]
impl ListGuard {
    fn close(&mut self) {
        if std::mem::take(&mut self.up) {
            lock_list(&self.state).pinned = false;
            self.hud.set_command_panel(None);
        }
    }

    fn keep(&mut self) {
        self.up = false;
    }
}

#[cfg(any(windows, target_os = "linux"))]
impl Drop for ListGuard {
    fn drop(&mut self) {
        self.close();
    }
}

/// Silence after speech that ends a Dictionary voice sample: `audio.vad_min_silence_ms`, kept
/// within 250–3000 ms (a note is logged when the configured value is outside). "Test sentence"
/// waits 150 ms longer. Called at the start of each recording, so a config reload applies to
/// the next one.
#[cfg(any(windows, target_os = "linux"))]
fn sample_end_silence_ms(cfg: &VaakConfig) -> u64 {
    let ms = cfg.audio.vad_min_silence_ms;
    let used = ms.clamp(250, 3000);
    if used != ms {
        println!("[VAD]  audio.vad_min_silence_ms = {ms} is outside 250-3000; using {used}");
    }
    used
}

#[cfg(any(windows, target_os = "linux"))]
fn friendly_app_name(ctx: &vaak_core::ports::TargetContext) -> (String, String) {
    let lower = ctx.process_name.to_ascii_lowercase();
    if ctx.kind == vaak_core::ports::TargetKind::TerminalWsl {
        let name = if lower.contains("wezterm") {
            "WezTerm"
        } else if lower.contains("windowsterminal") || lower == "wt.exe" {
            "Windows Terminal"
        } else if lower == "rex.exe" {
            "Rex"
        } else if lower.contains("ghostty") {
            "Ghostty"
        } else if lower.contains("alacritty") {
            "Alacritty"
        } else if lower.contains("kitty") {
            "Kitty"
        } else if lower == "rio.exe" {
            "Rio"
        } else if lower == "warp.exe" {
            "Warp"
        } else if lower == "tabby.exe" {
            "Tabby"
        } else {
            ctx.process_name.trim_end_matches(".exe")
        };
        return (name.to_string(), "terminal".to_string());
    }
    let kind = if lower.contains("chrome") || lower.contains("msedge") || lower.contains("firefox")
    {
        "browser"
    } else if lower.contains("slack") || lower.contains("discord") || lower.contains("teams") {
        "chat"
    } else {
        "editor"
    };
    let stem = ctx
        .process_name
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE");
    let app = if stem.is_empty() {
        "Windows".to_string()
    } else {
        let mut chars = stem.chars();
        match chars.next() {
            Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
            None => "Windows".to_string(),
        }
    };
    (app, kind.to_string())
}

#[cfg(any(windows, target_os = "linux"))]
fn launch_settings_exe() {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let settings = dir.join(sys::SETTINGS_BIN);
            if settings.exists() {
                println!("[TRAY] launching {}", settings.display());
                if let Err(e) = Command::new(&settings).spawn() {
                    eprintln!("[ERR]  failed to launch {}: {e}", settings.display());
                }
                return;
            }
        }
    }
    println!("[TRAY] launching {} from PATH", sys::SETTINGS_BIN);
    if let Err(e) = Command::new(sys::SETTINGS_BIN).spawn() {
        eprintln!("[ERR]  failed to launch {}: {e}", sys::SETTINGS_BIN);
    }
}

#[cfg(any(windows, target_os = "linux"))]
fn launch_answer_popup(root: &Path, title: &str, body: &str) {
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    #[cfg(windows)]
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let payload = serde_json::json!({
        "title": title,
        "body": body,
    });
    if let Ok(raw) = serde_json::to_string_pretty(&payload) {
        let _ = std::fs::write(root.join("last_answer.json"), raw);
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let settings = dir.join(sys::SETTINGS_BIN);
            if settings.exists() {
                let mut cmd = Command::new(&settings);
                #[cfg(windows)]
                cmd.creation_flags(CREATE_NO_WINDOW);
                let _ = cmd.arg("--answer").spawn();
                return;
            }
        }
    }
    let mut cmd = Command::new(sys::SETTINGS_BIN);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let _ = cmd.arg("--answer").spawn();
}

/// What vaak tells the settings window about itself. `speech_state`: "ready", "sleeping", "loading", "missing" or
/// "stopped"; the caller knows which.
#[cfg(any(windows, target_os = "linux"))]
fn daemon_status(
    cfg: &VaakConfig,
    root: &Path,
    speech_state: &str,
    gpu: Option<vaak_core::ipc::GpuStatus>,
    wsl_connected: bool,
    paused: bool,
    typical_ms: Option<[u64; 2]>,
    memory: Option<vaak_core::ipc::MemoryStatus>,
) -> vaak_core::ipc::DaemonStatus {
    use vaak_core::ipc::{CleanupStatus, DaemonStatus, MicStatus, SpeechStatus};
    let local_model_path = root.join(&cfg.stt.local_model);
    let size_mb = path_size_mb(&local_model_path);
    let local_is_onnx = cfg.stt.effective_local_engine().is_onnx();
    let mic_name = sys::default_input_device_name();
    DaemonStatus {
        running: true,
        paused,
        speech: match cfg.resolve_stt() {
            ResolvedStt::External {
                id,
                provider,
                model,
                leaves_pc,
            } => SpeechStatus {
                model,
                size_mb: 0,
                device: if leaves_pc { "Cloud".into() } else { "Local".into() },
                state: "ready".to_string(),
                typical_ms,
                provider: Some(id),
                provider_label: Some(provider.label),
                leaves_pc,
            },
            ResolvedStt::LocalSidecar => SpeechStatus {
                model: cfg
                    .stt
                    .local_model
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("ggml-large-v3-turbo-q5_0.bin")
                    .to_string(),
                size_mb,
                device: if local_is_onnx {
                    "CPU".into()
                } else if gpu.is_some() {
                    "GPU".into()
                } else {
                    "CPU".into()
                },
                state: speech_state.to_string(),
                typical_ms,
                provider: Some("local".to_string()),
                provider_label: None,
                leaves_pc: false,
            },
        },
        cleanup: match cfg.resolve_llm() {
            ResolvedLlm::None => CleanupStatus {
                provider: "none".to_string(),
                model: None,
                provider_label: None,
                leaves_pc: false,
            },
            ResolvedLlm::LocalSidecar => CleanupStatus {
                provider: "local".to_string(),
                model: cfg
                    .llm
                    .local_model
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(String::from),
                provider_label: Some("Qwen3 1.7B".to_string()),
                leaves_pc: false,
            },
            ResolvedLlm::External {
                id,
                provider,
                model,
                leaves_pc,
            } => CleanupStatus {
                provider: id,
                model: Some(model),
                provider_label: Some(provider.label),
                leaves_pc,
            },
        },
        cloud: cfg.is_any_cloud_active(),
        wsl: if wsl_connected { "connected".to_string() } else { "not-set-up".to_string() },
        gpu,
        memory,
        mic: MicStatus {
            connected: mic_name.is_some(),
            chosen: if cfg.audio.device == "default" {
                mic_name.unwrap_or_else(|| "System default".to_string())
            } else {
                cfg.audio.device.clone()
            },
            using_instead: None,
        },
    }
}

#[cfg(any(windows, target_os = "linux"))]
async fn run_daemon(
    root: &Path,
    hud: std::sync::Arc<dyn vaak_core::ports::HudOverlay>,
    rune_hud: Option<std::sync::Arc<vaak_hud_rune::RunePillHud>>,
    mut tray_rx: Option<tokio::sync::mpsc::UnboundedReceiver<vaak_hud_rune::TrayAction>>,
) -> Result<()> {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use crossbeam_channel::unbounded;
    use tokio::sync::mpsc;
    use vaak_core::history::{new_record_id, now_iso_utc, DictationRecord, HistoryStore};
    use vaak_core::ipc::{DaemonStatus, IpcMessage, IpcRequest};
    use vaak_core::ports::{
        AudioCapture, ContextDetector, HotkeyEvent, HotkeyProvider, HudState, InjectOutcome,
        RecordIntent, TargetContext,
    };
    use vaak_hud_rune::TrayAction;
    use sys::{
        run_ipc_server, ActionOutcome, IpcCommand, IpcServerHandles, PlatformActionExecutor,
        PlatformAudioCapture, PlatformBridgeClient, PlatformClipboardInjector,
        PlatformContextDetector, PlatformHotkeyProvider,
    };

    ensure_default_plugins(root);
    let mut cfg = VaakConfig::load(&root.join("config.toml"))?;
    let mut dict = DictionaryConfig::load(&root.join("dictionary.toml")).unwrap_or_default();
    let mut modes = load_modes(&root.join("modes"))?;
    // What the packs folder looked like when it was last read, to notice a pack saved by hand.
    // Taken before the read, here and wherever the packs are read again: a file saved while
    // they are being read then differs from this at the next key press, and is read then.
    let packs_at_start = vaak_core::plugins::packs_fingerprint(&root.join("plugins"));
    // A read that fails leaves no packs and nothing seen, so the next key press reads again.
    let (mut plugins, mut packs_seen) = match PluginRegistry::load_dir(&root.join("plugins")) {
        Ok(plugins) => (plugins, packs_at_start),
        Err(e) => {
            println!("[Plugin] WARN  could not read the packs: {e}");
            (PluginRegistry::default(), Vec::new())
        }
    };
    // A broken pack file is skipped (the others still load); say which one.
    for e in plugins.load_errors() {
        println!("[Plugin] skipped: {e}");
    }

    hud.set_state(HudState::WarmingGpu);

    let audio = Arc::new(PlatformAudioCapture::new());
    let ctx_detector = PlatformContextDetector;
    // Linux learns the focused control from accessibility events, so listen from startup.
    #[cfg(target_os = "linux")]
    vaak_linux::focus::start();
    let injector = PlatformClipboardInjector;
    let wsl_bridge = Arc::new(PlatformBridgeClient::new(""));
    let hotkeys = Arc::new(PlatformHotkeyProvider::new(cfg.hotkeys.double_tap_ms));

    // Probe WSL bridge in background at startup so status reflects connectivity immediately.
    let wsl_probe = Arc::clone(&wsl_bridge);
    tokio::task::spawn_blocking(move || {
        let _ = wsl_probe.get_context();
    });

    let (hk_tx, hk_rx) = unbounded::<HotkeyEvent>();
    hotkeys.start(hk_tx)?;

    // Forward crossbeam hotkey events into a tokio mpsc channel so the daemon can select! cleanly.
    let (ev_tx, mut ev_rx) = mpsc::channel::<HotkeyEvent>(32);
    std::thread::spawn(move || {
        while let Ok(ev) = hk_rx.recv() {
            if ev_tx.blocking_send(ev).is_err() {
                break;
            }
        }
    });

    // Cache GPU telemetry in a background task so IpcRequest::GetStatus never blocks the main loop on nvidia-smi.
    // It also re-reads at once when models load or unload (`gpu_refresh`): a reading taken just before a load said
    // 0 GB in use for up to 12 s, and that is the reading Home showed.
    let gpu_cache: Arc<std::sync::Mutex<Option<vaak_core::ipc::GpuStatus>>> =
        Arc::new(std::sync::Mutex::new(None));
    let gpu_refresh = Arc::new(tokio::sync::Notify::new());
    // vaak's own process ids (itself and its model servers), kept current by the main loop for the sampler
    let vaak_pids: Arc<std::sync::Mutex<Vec<u32>>> = Arc::new(std::sync::Mutex::new(vec![std::process::id()]));
    {
        let gpu_cache_bg = Arc::clone(&gpu_cache);
        let refresh_bg = Arc::clone(&gpu_refresh);
        let pids_bg = Arc::clone(&vaak_pids);
        tokio::spawn(async move {
            // A model fills graphics memory over a few seconds, so after a load or unload read every second for a
            // while (one reading at the start said 0 GB for 8 s); otherwise every 12 s.
            let mut burst_until = Instant::now();
            loop {
                let pids = pids_bg.lock().map(|p| p.clone()).unwrap_or_default();
                let sampled = tokio::task::spawn_blocking(move || query_gpu_status(&pids)).await.ok().flatten();
                if let Ok(mut g) = gpu_cache_bg.lock() {
                    *g = sampled;
                }
                let wait = if Instant::now() < burst_until { Duration::from_secs(1) } else { Duration::from_secs(12) };
                tokio::select! {
                    _ = tokio::time::sleep(wait) => {}
                    _ = refresh_bg.notified() => {
                        burst_until = Instant::now() + Duration::from_secs(10);
                    }
                }
            }
        });
    }

    // What the settings window hears while the loop below is busy (loading models, transcribing): the last status
    // it was sent, with the speech engine marked "loading" while models load. Without it, the window kept its last
    // answer ("Ready") while the pill said "Loading models", or decided vaak wasn't running.
    let boot_speech = if matches!(cfg.resolve_stt(), ResolvedStt::External { .. }) {
        "ready"
    } else if !is_local_stt_model_ready(
        &root.join(&cfg.stt.local_model),
        cfg.stt.effective_local_engine(),
    ) {
        "missing"
    } else {
        "loading"
    };
    let last_status: Arc<std::sync::Mutex<Option<DaemonStatus>>> = Arc::new(std::sync::Mutex::new(Some(
        daemon_status(&cfg, root, boot_speech, None, false, false, None, None),
    )));
    let models_loading = Arc::new(AtomicBool::new(true));
    let status_when_busy = {
        let last = Arc::clone(&last_status);
        let loading = Arc::clone(&models_loading);
        let gpu = Arc::clone(&gpu_cache);
        move || -> Option<IpcMessage> {
            let mut st = last.lock().ok()?.clone()?;
            if loading.load(Ordering::Relaxed) && st.speech.state != "missing" {
                st.speech.state = "loading".to_string();
            }
            if let Some(g) = gpu.lock().ok().and_then(|g| g.clone()) {
                st.gpu = Some(g);
                st.speech.device = "GPU".to_string();
            }
            Some(IpcMessage::Status(st))
        }
    };

    // Start the Windows named-pipe IPC server for `vaak-settings.exe`.
    let (ipc_tx, mut ipc_rx) = mpsc::channel::<IpcCommand>(32);
    let audio_ipc = Arc::clone(&audio);
    let hk_ipc_keys = Arc::clone(&hotkeys);
    let hk_ipc_cap = Arc::clone(&hotkeys);
    let ipc_handles = Arc::new(IpcServerHandles {
        cmd_tx: ipc_tx,
        level_rx_factory: Arc::new(move || audio_ipc.subscribe_levels()),
        key_rx_factory: Arc::new(move || hk_ipc_keys.subscribe_keys()),
        set_key_capture: Arc::new(move |en| hk_ipc_cap.set_capture_mode(en)),
        status_when_busy: Arc::new(status_when_busy),
    });
    tokio::spawn(run_ipc_server(ipc_handles));

    // The models load once the settings window can already ask (it hears "loading" until they're up).
    println!("Booting vaak sidecars...");
    let mut sidecars = SidecarManager::start(&cfg, root)?;
    sidecars.wait_ready(Duration::from_secs(45)).await?;
    models_loading.store(false, Ordering::Relaxed);
    gpu_refresh.notify_one();

    let mut history = HistoryStore::open(
        root,
        cfg.general.history_limit,
        cfg.general.audio_ring_buffer,
    )?;
    let mut active_ctx = TargetContext::default();
    let mut active_structured = false;
    let mut active_intent = RecordIntent::Dictate;
    let mut is_recording = false;
    // The "what can I say" list, and a count of command-key holds for its timers.
    let list_hold: SharedListHold = Arc::new(std::sync::Mutex::new(ListHold::default()));
    let mut hold_seq: u64 = 0;
    let mut sidecars_sleeping = false;
    let mut rec_started = Instant::now();
    // Whether the recording under way began with the start sound. The setting can change
    // while the key is held, and the sound is already in the recording by then.
    let mut rec_had_cue = false;
    let mut last_activity = Instant::now();
    let mut idle_tick = tokio::time::interval(Duration::from_secs(60));

    hud.set_state(HudState::Done {
        preview: "Ready — hold Right-Alt".to_string(),
    });
    let hud_boot = Arc::clone(&hud);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        hud_boot.set_state(HudState::Hidden);
    });

    println!("\nvaak is LIVE (IPC {} ready)!", ipc_endpoint_display());
    println!("  • Hold Right-Alt to dictate (double-tap for hands-free)");
    println!("  • Hold Right-Alt + Shift for structured Agent Prompt mode");
    println!("  • Hold Ctrl, then Right-Alt, for a voice command");
    println!("  • Press Escape to cancel, or Ctrl+C here to quit.\n");

    loop {
        if let Ok(mut p) = vaak_pids.lock() {
            let mut now = sidecars.pids();
            now.push(std::process::id());
            *p = now;
        }
        if models_loading.swap(false, Ordering::Relaxed) {
            gpu_refresh.notify_one();
        }
        tokio::select! {
            Some(action) = async {
                match tray_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            } => {
                match action {
                    TrayAction::OpenSettings => launch_settings_exe(),
                    TrayAction::TogglePause => {
                        let next = !hotkeys.is_paused();
                        hotkeys.set_paused(next);
                        if let Some(ref rh) = rune_hud {
                            rh.set_paused(next);
                        }
                        println!("[TRAY] paused={next}");
                    }
                    TrayAction::ReplayLast => {
                        // Clicking the tray puts the taskbar in front, not the app the user
                        // dictated into, so the new transcript is copied rather than pasted.
                        if let Some(last) = history.latest().cloned() {
                            if let Ok(wav) = history.read_audio(&last.id) {
                                let prime = dict.build_whisper_prompt(&[]);
                                // Same engine choice and start-up as the IPC Replay handler:
                                // after an idle unload the local engine must be started first
                                // (OI-05), and a cloud STT provider has no local engine at all.
                                last_activity = Instant::now();
                                let stt_res = match cfg.resolve_stt() {
                                    ResolvedStt::External {
                                        id,
                                        provider,
                                        model,
                                        ..
                                    } => {
                                        sidecars
                                            .transcribe_provider(
                                                &id,
                                                &provider,
                                                &model,
                                                &cfg.stt.language,
                                                wav,
                                                &prime,
                                            )
                                            .await
                                    }
                                    ResolvedStt::LocalSidecar => {
                                        if !sidecars.is_whisper_running() {
                                            models_loading.store(true, Ordering::Relaxed);
                                        }
                                        if sidecars.ensure_started(&cfg, root).is_ok() {
                                            sidecars_sleeping = false;
                                        }
                                        let _ = sidecars.wait_ready(Duration::from_secs(30)).await;
                                        let lang = if cfg.stt.effective_local_engine().is_onnx() {
                                            cfg.stt.language.as_str()
                                        } else {
                                            ""
                                        };
                                        sidecars.transcribe_wav_lang(wav, &prime, lang).await
                                    }
                                };
                                if let Ok(raw_text) = stt_res {
                                    let text = raw_text.trim();
                                    if !text.is_empty()
                                        && sys::write_clipboard_only(text).is_ok()
                                    {
                                        println!("[TRAY] replayed last dictation; copied\n       -> {text}");
                                        hud.set_state(HudState::Done {
                                            preview: COPIED_FOR_PASTE.to_string(),
                                        });
                                        hide_hud_after(&hud, 1800);
                                    }
                                }
                            }
                        }
                    }
                    TrayAction::Quit => {
                        println!("[TRAY] quitting vaak...");
                        sidecars.unload_idle();
                        break Ok(());
                    }
                }
            }
            _ = idle_tick.tick() => {
                let unload_min = cfg.general.idle_unload_minutes;
                if unload_min > 0
                    && !is_recording
                    && last_activity.elapsed() >= Duration::from_secs(unload_min * 60)
                    && (sidecars.is_whisper_running() || sidecars.is_llama_running())
                {
                    println!("[IDLE] Unloading local GPU sidecars after {unload_min}m idle.");
                    sidecars.unload_idle();
                    sidecars_sleeping = true;
                    gpu_refresh.notify_one();
                }
            }
            Some(cmd) = ipc_rx.recv() => {
                let resp = match cmd.req {
                    IpcRequest::GetStatus => {
                        let gpu = gpu_cache.lock().ok().and_then(|g| g.clone());
                        let model_path = root.join(&cfg.stt.local_model);
                        let speech_state = if matches!(cfg.resolve_stt(), ResolvedStt::External { .. }) {
                            "ready"
                        } else if !is_local_stt_model_ready(&model_path, cfg.stt.effective_local_engine()) {
                            "missing"
                        } else if sidecars.is_whisper_running() {
                            "ready"
                        } else if sidecars_sleeping {
                            "sleeping"
                        } else {
                            "stopped"
                        };
                        let typical_ms = {
                            let times: Vec<u64> = history
                                .records()
                                .iter()
                                .take(5)
                                .map(|r| r.total_ms)
                                .collect();
                            if times.is_empty() {
                                None
                            } else {
                                let lo = *times.iter().min().unwrap();
                                let hi = *times.iter().max().unwrap();
                                Some([lo, hi])
                            }
                        };
                        let status = daemon_status(
                            &cfg,
                            root,
                            speech_state,
                            gpu,
                            wsl_bridge.is_connected(),
                            hotkeys.is_paused(),
                            typical_ms,
                            {
                                let mut pids = sidecars.pids();
                                pids.push(std::process::id());
                                let (in_use_mb, total_mb) = sys::system_mb();
                                (total_mb > 0).then(|| vaak_core::ipc::MemoryStatus {
                                    in_use_mb,
                                    vaak_mb: sys::processes_mb(&pids),
                                    total_mb,
                                })
                            },
                        );
                        if let Ok(mut last) = last_status.lock() {
                            *last = Some(status.clone());
                        }
                        IpcMessage::Status(status)
                    }
                    IpcRequest::ReloadConfig => {
                        match (
                            VaakConfig::load(&root.join("config.toml")),
                            DictionaryConfig::load(&root.join("dictionary.toml")),
                            load_modes(&root.join("modes")),
                        ) {
                            (Ok(new_cfg), Ok(new_dict), Ok(new_modes)) => {
                                let speech_changed = new_cfg.stt.local_model != cfg.stt.local_model
                                    || new_cfg.stt.effective_local_engine() != cfg.stt.effective_local_engine()
                                    || new_cfg.stt.language != cfg.stt.language;
                                hotkeys.set_double_tap_ms(new_cfg.hotkeys.double_tap_ms);
                                // Settings edits history.json directly (clear, delete) and then asks for this reload:
                                // re-read it first, or set_limits would write the old records back.
                                history.reload();
                                let _ = history.set_limits(
                                    new_cfg.general.history_limit,
                                    new_cfg.general.audio_ring_buffer,
                                );
                                if let Some(ref rh) = rune_hud {
                                    rh.update_hud_config(&new_cfg.hud);
                                }
                                cfg = new_cfg;
                                dict = new_dict;
                                modes = new_modes;
                                let packs_now = vaak_core::plugins::packs_fingerprint(&root.join("plugins"));
                                if let Ok(new_plugins) = PluginRegistry::load_dir(&root.join("plugins")) {
                                    for e in new_plugins.load_errors() {
                                        println!("[Plugin] skipped: {e}");
                                    }
                                    plugins = new_plugins;
                                    packs_seen = packs_now;
                                }
                                // Keep local STT sidecar lifecycle aligned with live Settings changes.
                                if matches!(cfg.resolve_stt(), ResolvedStt::External { .. }) {
                                    if sidecars.is_whisper_running() {
                                        println!("[CFG]  External STT active — stopping local STT sidecar to free memory.");
                                        sidecars.stop_whisper();
                                    }
                                } else if !is_local_stt_model_ready(
                                    &root.join(&cfg.stt.local_model),
                                    cfg.stt.effective_local_engine(),
                                ) {
                                    if sidecars.is_whisper_running() {
                                        println!("[CFG]  Local STT model missing — stopping speech sidecar.");
                                        sidecars.stop_whisper();
                                        gpu_refresh.notify_one();
                                    }
                                } else if speech_changed || !sidecars.is_whisper_running() {
                                    println!(
                                        "[CFG]  Local STT changed ({}) — reloading speech sidecar...",
                                        cfg.stt.effective_local_engine().as_str()
                                    );
                                    models_loading.store(true, Ordering::Relaxed);
                                    match sidecars.restart_speech(&cfg, root) {
                                        Ok(()) => {
                                            sidecars_sleeping = false;
                                            if let Err(e) = sidecars.wait_ready(Duration::from_secs(45)).await {
                                                eprintln!("[ERR]  local STT sidecar not ready after change: {e}");
                                            }
                                        }
                                        Err(e) => eprintln!("[ERR]  failed to reload local STT sidecar: {e}"),
                                    }
                                }
                                if cfg.llm.provider == "local" && !sidecars.is_llama_running() {
                                    println!("[CFG]  Local Clean-up enabled — starting llama-server...");
                                    models_loading.store(true, Ordering::Relaxed);
                                    // ensure_started also brings Whisper back if it was paused
                                    match sidecars.ensure_started(&cfg, root) {
                                        Ok(()) => sidecars_sleeping = false,
                                        Err(e) => eprintln!("[ERR]  failed to start llama-server on reload: {e}"),
                                    }
                                } else if cfg.llm.provider != "local" && sidecars.is_llama_running() {
                                    println!("[CFG]  Local Clean-up disabled — stopping llama-server to free VRAM.");
                                    sidecars.stop_llama();
                                    gpu_refresh.notify_one();
                                }
                                println!("[CFG]  Reloaded config, dictionary, modes, and plugins.");
                                IpcMessage::Ok
                            }
                            (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => IpcMessage::Error {
                                message: format!("reload failed: {e}"),
                            },
                        }
                    }
                    IpcRequest::SetPaused { paused } => {
                        hotkeys.set_paused(paused);
                        if let Some(ref rh) = rune_hud {
                            rh.set_paused(paused);
                        }
                        println!("[IPC]  paused={paused}");
                        IpcMessage::Ok
                    }
                    IpcRequest::Quit => {
                        println!("[IPC]  quitting vaak...");
                        sidecars.unload_idle();
                        let _ = cmd.reply.send(IpcMessage::Ok);
                        break Ok(());
                    }
                    IpcRequest::StopSpeech => {
                        if sidecars.is_whisper_running() {
                            println!("[IPC]  stopping local speech sidecar...");
                            sidecars.stop_whisper();
                            gpu_refresh.notify_one();
                        }
                        IpcMessage::Ok
                    }
                    IpcRequest::StopLlm => {
                        if sidecars.is_llama_running() {
                            println!("[IPC]  stopping local LLM sidecar...");
                            sidecars.stop_llama();
                            gpu_refresh.notify_one();
                        }
                        IpcMessage::Ok
                    }
                    IpcRequest::RestartSpeech => {
                        last_activity = Instant::now();
                        models_loading.store(true, Ordering::Relaxed);
                        match sidecars.restart_speech(&cfg, root) {
                            Ok(()) => {
                                sidecars_sleeping = false;
                                match sidecars.wait_ready(Duration::from_secs(45)).await {
                                    Ok(()) => IpcMessage::Ok,
                                    Err(e) => IpcMessage::Error {
                                        message: format!("speech restart timed out: {e}"),
                                    },
                                }
                            }
                            Err(e) => IpcMessage::Error {
                                message: format!("speech restart failed: {e}"),
                            },
                        }
                    }
                    IpcRequest::PasteAgain { id } => {
                        // Sent from Settings → History, so Settings is the window in front:
                        // copy the text for the user to paste where they want it.
                        if let Some(rec) = history.get(&id) {
                            if rec.text.trim().is_empty() {
                                IpcMessage::Error {
                                    message: "this dictation has no text to copy".to_string(),
                                }
                            } else {
                                match sys::write_clipboard_only(&rec.text) {
                                    Ok(()) => {
                                        println!("[IPC]  copied dictation {id} to the clipboard");
                                        hud.set_state(HudState::Done {
                                            preview: COPIED_FOR_PASTE.to_string(),
                                        });
                                        hide_hud_after(&hud, 1800);
                                        IpcMessage::Ok
                                    }
                                    Err(e) => IpcMessage::Error {
                                        message: format!("copy failed: {e}"),
                                    },
                                }
                            }
                        } else {
                            IpcMessage::Error {
                                message: format!("dictation {id} not found"),
                            }
                        }
                    }
                    IpcRequest::Replay { id } => {
                        // Sent from Settings → History. Transcribes the kept audio again and
                        // processes it in the dictation's own mode (the default mode if that
                        // mode no longer exists). Settings is the window in front, so the result
                        // is copied for the user to paste, not pasted.
                        let orig_record = history.get(&id).cloned();
                        let orig_mode_id = orig_record.as_ref().map(|r| r.mode.clone());
                        let orig_app = orig_record.as_ref().map(|r| r.app.clone());
                        let orig_detail = orig_record.as_ref().and_then(|r| r.detail.clone());
                        match history.read_audio(&id) {
                            Ok(wav) => {
                                let prime = dict.build_whisper_prompt(&[]);
                                let stt_res = match cfg.resolve_stt() {
                                    ResolvedStt::External {
                                        id,
                                        provider,
                                        model,
                                        ..
                                    } => {
                                        sidecars
                                            .transcribe_provider(
                                                &id,
                                                &provider,
                                                &model,
                                                &cfg.stt.language,
                                                wav,
                                                &prime,
                                            )
                                            .await
                                    }
                                    ResolvedStt::LocalSidecar => {
                                        if !sidecars.is_whisper_running() {
                                            models_loading.store(true, Ordering::Relaxed);
                                        }
                                        if sidecars.ensure_started(&cfg, root).is_ok() {
                                            sidecars_sleeping = false;
                                        }
                                        let _ = sidecars.wait_ready(Duration::from_secs(30)).await;
                                        let lang = if cfg.stt.effective_local_engine().is_onnx() {
                                            cfg.stt.language.as_str()
                                        } else {
                                            ""
                                        };
                                        sidecars.transcribe_wav_lang(wav, &prime, lang).await
                                    }
                                };
                                match stt_res {
                                    Ok(raw_text) => {
                                        let mode = orig_mode_id
                                            .as_deref()
                                            .and_then(|mid| modes.iter().find(|m| m.id == mid))
                                            .or_else(|| {
                                                resolve_mode(
                                                    &modes,
                                                    &cfg.general.default_mode,
                                                    &TargetContext::default(),
                                                    false,
                                                )
                                            });
                                        let mode_label = mode
                                            .map(|m| m.label.clone())
                                            .unwrap_or_else(|| "DEFAULT".to_string());
                                        let final_text = if let Some(m) = mode {
                                            let (t0, run_llm) =
                                                prepare_cleanup_stage(&raw_text, &cfg, &dict, m)
                                                    .unwrap_or((raw_text.clone(), false));
                                            if run_llm && !t0.is_empty() {
                                                let transform = is_transform_mode(m);
                                                let is_shell = m.id == "shell-translate";
                                                let mode_prompt =
                                                    vaak_core::pipeline::effective_mode_system_prompt_for_replay(
                                                        m,
                                                        orig_app.as_deref(),
                                                        orig_detail.as_deref(),
                                                    );
                                                match cfg.resolve_llm() {
                                                    ResolvedLlm::External {
                                                        id,
                                                        provider,
                                                        model,
                                                        ..
                                                    } => {
                                                        let res = if transform {
                                                            sidecars
                                                                .transform_mode_provider_checked(
                                                                    &id,
                                                                    &provider,
                                                                    &model,
                                                                    &mode_prompt,
                                                                    &dict.whisper_prime.terms,
                                                                    &t0,
                                                                    is_shell,
                                                                )
                                                                .await
                                                        } else {
                                                            sidecars
                                                                .cleanup_provider_checked(
                                                                    &id,
                                                                    &provider,
                                                                    &model,
                                                                    &mode_prompt,
                                                                    &dict.whisper_prime.terms,
                                                                    &t0,
                                                                )
                                                                .await
                                                        };
                                                        match res {
                                                            Ok(CleanupVerdict::Accepted(text)) => text,
                                                            Ok(CleanupVerdict::Rejected { reason }) => {
                                                                println!(
                                                                    "[LLM]  replay {} ({}) output rejected ({reason}); using the spoken words",
                                                                    m.label, provider.label
                                                                );
                                                                t0
                                                            }
                                                            Err(_) => t0,
                                                        }
                                                    }
                                                    ResolvedLlm::LocalSidecar => {
                                                        // Same as a live dictation: wake an idle-unloaded
                                                        // llama-server so the mode's clean-up actually runs.
                                                        if !sidecars.is_llama_running() {
                                                            models_loading.store(true, Ordering::Relaxed);
                                                            if sidecars.ensure_started(&cfg, root).is_ok() {
                                                                let _ = sidecars.wait_ready(Duration::from_secs(45)).await;
                                                            }
                                                        }
                                                        let res = if transform {
                                                            sidecars
                                                                .transform_mode_checked(
                                                                    &mode_prompt,
                                                                    &t0,
                                                                    is_shell,
                                                                )
                                                                .await
                                                        } else {
                                                            sidecars
                                                                .cleanup_text_checked(
                                                                    &mode_prompt,
                                                                    &dict.whisper_prime.terms,
                                                                    &t0,
                                                                )
                                                                .await
                                                        };
                                                        match res {
                                                            Ok(CleanupVerdict::Accepted(text)) => text,
                                                            Ok(CleanupVerdict::Rejected { reason }) => {
                                                                println!(
                                                                    "[LLM]  replay {} output rejected ({reason}); using the spoken words",
                                                                    m.label
                                                                );
                                                                t0
                                                            }
                                                            Err(_) => t0,
                                                        }
                                                    }
                                                    ResolvedLlm::None => t0,
                                                }
                                            } else {
                                                t0
                                            }
                                        } else {
                                            raw_text
                                        };
                                        let final_text = final_text.trim();
                                        if final_text.is_empty() {
                                            hud.set_state(HudState::Warning {
                                                message: "Replay heard no words".to_string(),
                                            });
                                            hide_hud_after(&hud, 2400);
                                            IpcMessage::Error {
                                                message: "replay heard no words".to_string(),
                                            }
                                        } else {
                                            match sys::write_clipboard_only(final_text) {
                                                Ok(()) => {
                                                    println!(
                                                        "[IPC]  replayed dictation {id} · {mode_label}; copied\n       -> {final_text}"
                                                    );
                                                    hud.set_state(HudState::Done {
                                                        preview: COPIED_FOR_PASTE.to_string(),
                                                    });
                                                    hide_hud_after(&hud, 1800);
                                                    IpcMessage::Ok
                                                }
                                                Err(e) => {
                                                    hud.set_state(HudState::Warning {
                                                        message: "Replay done but couldn't copy it".to_string(),
                                                    });
                                                    hide_hud_after(&hud, 2400);
                                                    IpcMessage::Error {
                                                        message: format!("copy failed: {e}"),
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        // Settings may have stopped waiting (its request times
                                        // out after 90 s), so the pill reports the failure too.
                                        hud.set_state(HudState::Warning {
                                            message: "Replay failed — speech recognition error".to_string(),
                                        });
                                        hide_hud_after(&hud, 2400);
                                        IpcMessage::Error {
                                            message: format!("replay STT failed: {e}"),
                                        }
                                    }
                                }
                            }
                            Err(e) => IpcMessage::Error {
                                message: format!("replay audio unavailable: {e}"),
                            },
                        }
                    }
                    IpcRequest::RecordSample { duration_ms } => {
                        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
                        last_activity = Instant::now();
                        let max_ms = duration_ms.clamp(1500, 4500);
                        let end_silence_ms = sample_end_silence_ms(&cfg);
                        let heard_speech = Arc::new(AtomicBool::new(false));
                        let last_speech_ms = Arc::new(AtomicU64::new(0));
                        let started = Instant::now();
                        let vad_thresh = cfg.audio.vad_threshold.clamp(0.008, 0.03);
                        let hs = Arc::clone(&heard_speech);
                        let ls = Arc::clone(&last_speech_ms);
                        // The hotkey dictation shares this capture buffer: starting a sample
                        // now would replace the audio of a dictation in progress (OI-02).
                        if is_recording {
                            IpcMessage::Error {
                                message: MIC_BUSY_DICTATING.to_string(),
                            }
                        } else if let Err(e) = audio.start_recording(Box::new(move |rms| {
                            if rms >= vad_thresh {
                                hs.store(true, Ordering::Relaxed);
                                ls.store(started.elapsed().as_millis() as u64, Ordering::Relaxed);
                            }
                        })) {
                            IpcMessage::Error {
                                message: format!("mic start failed: {e}"),
                            }
                        } else {
                            // Smart VAD endpointing: auto-stop `audio.vad_min_silence_ms` after
                            // speech ends, or at max_ms.
                            loop {
                                tokio::time::sleep(Duration::from_millis(40)).await;
                                let elapsed = started.elapsed().as_millis() as u64;
                                if elapsed >= max_ms {
                                    break;
                                }
                                if heard_speech.load(Ordering::Relaxed) && elapsed >= 850 {
                                    let since = elapsed
                                        .saturating_sub(last_speech_ms.load(Ordering::Relaxed));
                                    if since >= end_silence_ms {
                                        break;
                                    }
                                }
                            }
                            match audio.stop_recording() {
                                Ok(raw_pcm) => {
                                    let trimmed = trim_silence(&raw_pcm, TARGET_SAMPLE_RATE, 0.002);
                                    if trimmed.len() < (TARGET_SAMPLE_RATE as usize / 8) {
                                        IpcMessage::Error {
                                            message: "No speech heard — try speaking a little louder".into(),
                                        }
                                    } else {
                                        let wav = encode_wav_16khz(&trimmed);
                                        // Transcribe with empty prompt so we capture Whisper's raw mishearing.
                                        let stt_res = match cfg.resolve_stt() {
                                            ResolvedStt::External {
                                                id,
                                                provider,
                                                model,
                                                ..
                                            } => {
                                                sidecars
                                                    .transcribe_provider(
                                                        &id,
                                                        &provider,
                                                        &model,
                                                        &cfg.stt.language,
                                                        wav,
                                                        "",
                                                    )
                                                    .await
                                            }
                                            ResolvedStt::LocalSidecar => {
                                                if !sidecars.is_whisper_running() {
                                                    models_loading.store(true, Ordering::Relaxed);
                                                }
                                                if sidecars.ensure_started(&cfg, root).is_ok() {
                                                    sidecars_sleeping = false;
                                                }
                                                let _ = sidecars.wait_ready(Duration::from_secs(30)).await;
                                                let lang = if cfg.stt.effective_local_engine().is_onnx() {
                                                    cfg.stt.language.as_str()
                                                } else {
                                                    ""
                                                };
                                                sidecars.transcribe_wav_lang(wav, "", lang).await
                                            }
                                        };
                                        match stt_res {
                                            Ok(text) => {
                                                let heard = text
                                                    .trim()
                                                    .trim_end_matches(|c: char| matches!(c, '.' | ',' | '?' | '!'))
                                                    .trim()
                                                    .to_string();
                                                if vaak_core::tier0::is_whisper_hallucination(&heard) {
                                                    IpcMessage::Error {
                                                        message: "No speech heard — try saying the word a little clearer".into(),
                                                    }
                                                } else {
                                                    IpcMessage::SampleHeard { heard }
                                                }
                                            }
                                            Err(e) => IpcMessage::Error {
                                                message: format!("STT failed: {e}"),
                                            },
                                        }
                                    }
                                }
                                Err(e) => IpcMessage::Error {
                                    message: format!("mic stop failed: {e}"),
                                },
                            }
                        }
                    }
                    IpcRequest::TestDictionary { duration_ms } => {
                        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
                        last_activity = Instant::now();
                        let max_ms = duration_ms.clamp(2000, 6000);
                        // A sentence has longer pauses than a single word: wait 150 ms more.
                        let end_silence_ms = sample_end_silence_ms(&cfg) + 150;
                        let heard_speech = Arc::new(AtomicBool::new(false));
                        let last_speech_ms = Arc::new(AtomicU64::new(0));
                        let started = Instant::now();
                        let vad_thresh = cfg.audio.vad_threshold.clamp(0.008, 0.03);
                        let hs = Arc::clone(&heard_speech);
                        let ls = Arc::clone(&last_speech_ms);
                        // The hotkey dictation shares this capture buffer: starting a sample
                        // now would replace the audio of a dictation in progress (OI-02).
                        if is_recording {
                            IpcMessage::Error {
                                message: MIC_BUSY_DICTATING.to_string(),
                            }
                        } else if let Err(e) = audio.start_recording(Box::new(move |rms| {
                            if rms >= vad_thresh {
                                hs.store(true, Ordering::Relaxed);
                                ls.store(started.elapsed().as_millis() as u64, Ordering::Relaxed);
                            }
                        })) {
                            IpcMessage::Error {
                                message: format!("mic start failed: {e}"),
                            }
                        } else {
                            loop {
                                tokio::time::sleep(Duration::from_millis(40)).await;
                                let elapsed = started.elapsed().as_millis() as u64;
                                if elapsed >= max_ms {
                                    break;
                                }
                                if heard_speech.load(Ordering::Relaxed) && elapsed >= 1100 {
                                    let since = elapsed
                                        .saturating_sub(last_speech_ms.load(Ordering::Relaxed));
                                    if since >= end_silence_ms {
                                        break;
                                    }
                                }
                            }
                            match audio.stop_recording() {
                                Ok(raw_pcm) => {
                                    let trimmed = trim_silence(&raw_pcm, TARGET_SAMPLE_RATE, 0.002);
                                    if trimmed.len() < (TARGET_SAMPLE_RATE as usize / 8) {
                                        IpcMessage::Error {
                                            message: "No speech heard — try speaking a short sentence".into(),
                                        }
                                    } else {
                                        let wav = encode_wav_16khz(&trimmed);
                                        let prime = dict.build_whisper_prompt(&[]);
                                        let stt_res = match cfg.resolve_stt() {
                                            ResolvedStt::External {
                                                id,
                                                provider,
                                                model,
                                                ..
                                            } => {
                                                sidecars
                                                    .transcribe_provider(
                                                        &id,
                                                        &provider,
                                                        &model,
                                                        &cfg.stt.language,
                                                        wav,
                                                        &prime,
                                                    )
                                                    .await
                                            }
                                            ResolvedStt::LocalSidecar => {
                                                if !sidecars.is_whisper_running() {
                                                    models_loading.store(true, Ordering::Relaxed);
                                                }
                                                if sidecars.ensure_started(&cfg, root).is_ok() {
                                                    sidecars_sleeping = false;
                                                }
                                                let _ = sidecars.wait_ready(Duration::from_secs(30)).await;
                                                let lang = if cfg.stt.effective_local_engine().is_onnx() {
                                                    cfg.stt.language.as_str()
                                                } else {
                                                    ""
                                                };
                                                sidecars.transcribe_wav_lang(wav, &prime, lang).await
                                            }
                                        };
                                        match stt_res {
                                            Ok(raw) => {
                                                let raw_clean = raw.trim().to_string();
                                                if vaak_core::tier0::is_whisper_hallucination(&raw_clean) {
                                                    IpcMessage::Error {
                                                        message: "No speech heard — try speaking a short sentence".into(),
                                                    }
                                                } else {
                                                    let t0 = vaak_core::tier0::run_tier0(
                                                        &raw_clean,
                                                        &dict.phonetic_map,
                                                        cfg.llm.bypass_max_words,
                                                        true,
                                                    );
                                                    IpcMessage::DictionaryTest {
                                                        raw: raw_clean,
                                                        corrected: t0.text,
                                                    }
                                                }
                                            }
                                            Err(e) => IpcMessage::Error {
                                                message: format!("STT failed: {e}"),
                                            },
                                        }
                                    }
                                }
                                Err(e) => IpcMessage::Error {
                                    message: format!("mic stop failed: {e}"),
                                },
                            }
                        }
                    }
                    IpcRequest::SubscribeLevels | IpcRequest::SubscribeKeys => IpcMessage::Ok,
                };
                let _ = cmd.reply.send(resp);
            }
            Some(ev) = ev_rx.recv() => {
                match ev {
                    HotkeyEvent::StartRecording { intent } => {
                        if is_recording {
                            continue;
                        }
                        // Pending pill hides from earlier recordings no longer apply.
                        note_recording_started();
                        // Nor does a list timer from an earlier hold. The dictation key also
                        // closes a list left up by "more": it was waiting for a command.
                        {
                            let mut st = lock_list(&list_hold);
                            st.hold_id = None;
                            st.shown = false;
                            st.silence = Default::default();
                            if intent != RecordIntent::Command && st.pinned {
                                st.pinned = false;
                                hud.set_command_panel(None);
                            }
                        }
                        last_activity = Instant::now();
                        // A pack edited by hand takes effect on the next key press: no
                        // restart, and no need to open Settings. Looking costs a directory
                        // listing; the packs are read again only when a file has changed.
                        let packs_now = vaak_core::plugins::packs_fingerprint(&root.join("plugins"));
                        if packs_now != packs_seen {
                            match PluginRegistry::load_dir(&root.join("plugins")) {
                                Ok(new_plugins) => {
                                    // Only a read that worked counts as seen; one that failed
                                    // is tried again at the next key press.
                                    packs_seen = packs_now;
                                    println!("[Plugin] packs changed on disk; read again.");
                                    for e in new_plugins.load_errors() {
                                        println!("[Plugin] skipped: {e}");
                                    }
                                    plugins = new_plugins;
                                }
                                Err(e) => println!("[Plugin] WARN  could not read the packs again: {e}"),
                            }
                        }
                        active_ctx = ctx_detector.detect().unwrap_or_default();
                        if active_ctx.kind == vaak_core::ports::TargetKind::TerminalWsl
                            && !is_windows_shell_title(&active_ctx.window_title)
                        {
                            let bridge = Arc::clone(&wsl_bridge);
                            let target_pid = active_ctx.pid;
                            active_ctx.wsl = tokio::time::timeout(
                                Duration::from_millis(800),
                                tokio::task::spawn_blocking(move || {
                                    bridge.get_context_for_target(target_pid)
                                }),
                            )
                            .await
                            .ok()
                            .and_then(|res| res.ok())
                            .flatten();
                        }
                        active_intent = intent;
                        active_structured = intent == RecordIntent::Structured;
                        let mode = resolve_mode(
                            &modes,
                            &cfg.general.default_mode,
                            &active_ctx,
                            active_structured,
                        );
                        let matched_plug = if !active_ctx.focus_editable {
                            plugins.matched_plugin(&active_ctx)
                        } else {
                            None
                        };
                        let badge = matched_plug
                            .map(|p| p.label.clone())
                            .unwrap_or_else(|| format_target_badge(&active_ctx));
                        // On the command key (Ctrl + Right Alt) the words are matched against
                        // voice commands and never pasted as dictation, whatever mode the window resolves to.
                        let mode_label = if intent == RecordIntent::Command {
                            "COMMAND".to_string()
                        } else {
                            mode.map(|m| m.label.clone())
                                .unwrap_or_else(|| "DEFAULT".to_string())
                        };
                        let cloud_active = mode.map(|m| cfg.is_cloud_active(m)).unwrap_or(false);

                        println!(
                            "[REC]  {badge} (editable={}, title={:?}) · {mode_label} ...",
                            active_ctx.focus_editable, active_ctx.window_title
                        );
                        hud.set_state(HudState::Listening {
                            target_badge: badge.clone(),
                            mode_badge: mode_label.clone(),
                            cloud_active,
                            rms: 0.0,
                        });

                        let hud_rms = Arc::clone(&hud);
                        let badge_rms = badge.clone();
                        let mode_rms = mode_label.clone();
                        let last_draw = std::sync::Mutex::new(Instant::now());
                        let list_rms = Arc::clone(&list_hold);
                        let heard_from = Instant::now();
                        // When the start sound plays, in ms after `heard_from`. Opening the
                        // microphone can take hundreds of ms (a stream being recovered), and
                        // the sound plays only once it is open, so the part of the hold that
                        // is not judged is counted from the sound, not from here.
                        const NOT_YET: u64 = u64::MAX;
                        let cue_at = Arc::new(std::sync::atomic::AtomicU64::new(NOT_YET));
                        let cue_at_rms = Arc::clone(&cue_at);

                        if let Err(e) = audio.start_recording(Box::new(move |rms| {
                            // Every level counts towards "has anything been said". Never
                            // wait on the lock here: this is the audio thread.
                            let cue = cue_at_rms.load(Ordering::Relaxed);
                            if cue != NOT_YET {
                                if let Ok(mut st) = list_rms.try_lock() {
                                    let since_cue =
                                        (heard_from.elapsed().as_millis() as u64).saturating_sub(cue);
                                    st.silence.hear(since_cue, rms);
                                }
                            }
                            if let Ok(mut last) = last_draw.try_lock() {
                                if last.elapsed() >= Duration::from_millis(33) {
                                    *last = Instant::now();
                                    hud_rms.set_state(HudState::Listening {
                                        target_badge: badge_rms.clone(),
                                        mode_badge: mode_rms.clone(),
                                        cloud_active,
                                        rms,
                                    });
                                }
                            }
                        })) {
                            eprintln!("[ERR]  mic start failed: {e}");
                            hud.set_state(HudState::Warning {
                                message: "Mic error — check default input".to_string(),
                            });
                            hide_hud_after(&hud, 2400);
                            continue;
                        }
                        rec_started = Instant::now();
                        is_recording = true;
                        cue_at.store(heard_from.elapsed().as_millis() as u64, Ordering::Relaxed);
                        rec_had_cue = cfg.general.sounds;
                        if cfg.general.sounds {
                            sys::play_sound(sys::SoundCue::Start);
                        }
                        // The command key held in silence shows what can be said here. The
                        // list is worked out now, for the window the hold began in. A full
                        // list already up from "more" stays up, and is drawn again if this
                        // window can be told something else (another app in front, or the
                        // cursor now in a text field), so it never offers what would not run.
                        if intent == RecordIntent::Command {
                            hold_seq += 1;
                            let app = plugins
                                .matched_plugin(&active_ctx)
                                .map(|p| p.label.clone())
                                .unwrap_or_else(|| friendly_app_name(&active_ctx).0);
                            let list = plugins.commands_for(&active_ctx, &app);
                            let redraw = {
                                let mut st = lock_list(&list_hold);
                                st.hold_id = Some(hold_seq);
                                let changed = st.list.as_ref() != Some(&list);
                                st.list = Some(list.clone());
                                st.pinned && changed
                            };
                            if redraw {
                                hud.set_command_panel(Some(
                                    vaak_core::command_list::CommandPanel { list, full: true },
                                ));
                            }
                            open_list_after_silence(&hud, &list_hold, hold_seq);
                        }
                    }
                    HotkeyEvent::Cancel => {
                        if is_recording {
                            {
                                let mut st = lock_list(&list_hold);
                                st.hold_id = None;
                                st.shown = false;
                                st.pinned = false;
                            }
                            hud.set_command_panel(None);
                            let _ = audio.stop_recording();
                            is_recording = false;
                            if cfg.general.sounds {
                                sys::play_sound(sys::SoundCue::Cancel);
                            }
                            hud.set_state(HudState::Hidden);
                            println!("[SKIP] cancelled.");
                        }
                    }
                    HotkeyEvent::StopRecording => {
                        if !is_recording {
                            continue;
                        }
                        is_recording = false;
                        last_activity = Instant::now();
                        let hold_ms = rec_started.elapsed().as_millis() as u64;
                        let t_all = Instant::now();

                        // The hold is over: its list timer no longer applies. If the list is
                        // up, it closes when this release has been dealt with, unless the
                        // word said was "more".
                        let (list_was_up, hold_peak) = {
                            let mut st = lock_list(&list_hold);
                            let up = st.shown || st.pinned;
                            st.hold_id = None;
                            st.shown = false;
                            (up, st.silence.peak)
                        };
                        let mut list_guard = ListGuard {
                            hud: Arc::clone(&hud),
                            state: Arc::clone(&list_hold),
                            up: list_was_up,
                        };
                        if active_intent == RecordIntent::Command {
                            // The speech level is a first guess; this line is how to check it.
                            println!(
                                "[LIST] hold {hold_ms}ms, loudest level {hold_peak:.4} (speech from {:.3}), list {}",
                                vaak_core::command_list::SilentHold::SPEECH_RMS,
                                if list_was_up { "shown" } else { "not shown" }
                            );
                        }

                        let raw_pcm = match audio.stop_recording() {
                            Ok(pcm) => {
                                if cfg.general.sounds {
                                    sys::play_sound(sys::SoundCue::Stop);
                                }
                                pcm
                            }
                            Err(e) => {
                                eprintln!("[ERR]  mic stop failed: {e}");
                                hud.set_state(HudState::Hidden);
                                continue;
                            }
                        };

                        // Whether anything was said is decided from the recording itself, as
                        // for every other hold. The level that opens the list is only a
                        // guess for that purpose: it skips the start of the hold and sits
                        // well above quiet speech, so it must not throw a command away.
                        //
                        // With the list up, what counts is how much sound there is, not how
                        // long the trimmed recording is: the start sound, picked up by the
                        // microphone, is one short burst that trimming pads past its limit.
                        let trimmed = trim_silence(&raw_pcm, TARGET_SAMPLE_RATE, 0.002);
                        // That only applies when the start sound plays: without it, any
                        // sound in the recording is the speaker.
                        let nothing_said = trimmed.len() < (TARGET_SAMPLE_RATE as usize / 6)
                            || (rec_had_cue
                                && vaak_core::wav::active_ms(&raw_pcm, TARGET_SAMPLE_RATE, 0.002)
                                    < vaak_core::command_list::SilentHold::SPOKEN_MS);
                        if list_was_up && nothing_said {
                            // The list was read and the key let go with nothing said. That is
                            // how the list is closed, not a failed command: no speech engine,
                            // no warning, nothing in History.
                            println!("[LIST] closed without a command.");
                            hud.set_state(HudState::Hidden);
                            continue;
                        }
                        if trimmed.len() < (TARGET_SAMPLE_RATE as usize / 6) {
                            let peak = raw_pcm.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
                            let raw_ms = (raw_pcm.len() * 1000) / TARGET_SAMPLE_RATE as usize;
                            println!(
                                "[SKIP] too short / silence (held={}ms, raw_ms={}, peak={:.4}).",
                                hold_ms, raw_ms, peak
                            );
                            if hold_ms >= 250 {
                                hud.set_state(HudState::Warning {
                                    message: format!("No audio (held {hold_ms}ms · peak {peak:.3})"),
                                });
                                let hud_hide = Arc::clone(&hud);
                                tokio::spawn(async move {
                                    tokio::time::sleep(Duration::from_millis(1400)).await;
                                    hud_hide.set_state(HudState::Hidden);
                                });
                            } else {
                                hud.set_state(HudState::Hidden);
                            }
                            continue;
                        }

                        // RAII guard: suppress new hotkey queuing while STT / LLM / action runs,
                        // and drain any stale events when this dictation finishes.
                        struct BusyGuard(Arc<PlatformHotkeyProvider>);
                        impl Drop for BusyGuard {
                            fn drop(&mut self) {
                                self.0.set_busy(false);
                            }
                        }
                        hotkeys.set_busy(true);
                        let _busy_guard = BusyGuard(Arc::clone(&hotkeys));

                        let Some(mode) = resolve_mode(
                            &modes,
                            &cfg.general.default_mode,
                            &active_ctx,
                            active_structured,
                        ) else {
                            hud.set_state(HudState::Hidden);
                            continue;
                        };

                        let badge = if !active_ctx.focus_editable {
                            plugins
                                .matched_plugin(&active_ctx)
                                .map(|p| p.label.clone())
                                .unwrap_or_else(|| format_target_badge(&active_ctx))
                        } else {
                            format_target_badge(&active_ctx)
                        };
                        let cloud_active = cfg.is_cloud_active(mode);
                        let is_command = active_intent == RecordIntent::Command;
                        let mode_badge = if is_command {
                            "COMMAND".to_string()
                        } else {
                            mode.label.clone()
                        };
                        hud.set_state(HudState::Processing {
                            target_badge: badge.clone(),
                            mode_badge: mode_badge.clone(),
                            cloud_active,
                        });

                        let wav = encode_wav_16khz(&trimmed);
                        let audio_ms = (trimmed.len() as u64 * 1000) / TARGET_SAMPLE_RATE as u64;
                        let dynamic_terms = active_ctx
                            .wsl
                            .as_ref()
                            .map(|w| w.repo_terms.as_slice())
                            .unwrap_or(&[]);
                        let prime = dict.build_whisper_prompt(dynamic_terms);

                        let t_stt = Instant::now();
                        let stt_result = match cfg.resolve_stt() {
                            ResolvedStt::External {
                                id,
                                provider,
                                model,
                                ..
                            } => {
                                sidecars
                                    .transcribe_provider(
                                        &id,
                                        &provider,
                                        &model,
                                        &cfg.stt.language,
                                        wav.clone(),
                                        &prime,
                                    )
                                    .await
                            }
                            ResolvedStt::LocalSidecar => {
                                if !sidecars.is_whisper_running() {
                                    hud.set_state(HudState::WarmingGpu);
                                    models_loading.store(true, Ordering::Relaxed);
                                    if let Err(e) = sidecars.ensure_started(&cfg, root) {
                                        eprintln!("[ERR]  sidecar start failed: {e}");
                                        hud.set_state(HudState::Warning {
                                            message: "Speech engine failed to start".to_string(),
                                        });
                                        hide_hud_after(&hud, 2400);
                                        continue;
                                    }
                                    sidecars_sleeping = false;
                                    if let Err(e) = sidecars.wait_ready(Duration::from_secs(45)).await {
                                        eprintln!("[ERR]  sidecar ready timeout: {e}");
                                        hud.set_state(HudState::Warning {
                                            message: "Speech engine timed out".to_string(),
                                        });
                                        hide_hud_after(&hud, 2400);
                                        continue;
                                    }
                                    hud.set_state(HudState::Processing {
                                        target_badge: badge.clone(),
                                        mode_badge: mode_badge.clone(),
                                        cloud_active,
                                    });
                                }
                                let lang = if cfg.stt.effective_local_engine().is_onnx() {
                                    cfg.stt.language.as_str()
                                } else {
                                    ""
                                };
                                sidecars.transcribe_wav_lang(wav.clone(), &prime, lang).await
                            }
                        };

                        let raw_text = match stt_result {
                            Ok(t) => t,
                            Err(e) => {
                                eprintln!("[ERR]  STT failed: {e}");
                                hud.set_state(HudState::Warning {
                                    message: "Speech recognition error".to_string(),
                                });
                                hide_hud_after(&hud, 2400);
                                continue;
                            }
                        };
                        let stt_ms = t_stt.elapsed().as_millis();
                        println!("[RAW]  ({stt_ms}ms) {raw_text}");

                        // No `?` inside this loop: an error here would end `run_daemon` and quit vaak.
                        let (tier0_text, run_llm) =
                            match prepare_cleanup_stage(&raw_text, &cfg, &dict, mode) {
                                Ok(v) => v,
                                Err(e) => {
                                    eprintln!("[WARN] Tier 0 failed ({e}); using the raw transcript");
                                    (raw_text.trim().to_string(), false)
                                }
                            };
                        if tier0_text.is_empty() {
                            println!("[SKIP] empty after Tier 0.");
                            hud.set_state(HudState::Hidden);
                            continue;
                        }

                        // "more", said while the list is up, grows it into the full list. The
                        // full list stays up without the key held, for the next command or
                        // until it times out. At any other time "more" is an ordinary word.
                        if is_command
                            && list_was_up
                            && vaak_core::command_list::asks_for_more(&tier0_text)
                        {
                            let pinned = {
                                let mut st = lock_list(&list_hold);
                                st.list.clone().map(|list| {
                                    st.pinned = true;
                                    st.pin_id += 1;
                                    (list, st.pin_id)
                                })
                            };
                            if let Some((list, pin_id)) = pinned {
                                hud.set_command_panel(Some(
                                    vaak_core::command_list::CommandPanel { list, full: true },
                                ));
                                list_guard.keep();
                                close_pinned_list_later(&hud, &list_hold, pin_id);
                                println!("[LIST] more: the full list is up.");
                                hud.set_state(HudState::Hidden);
                                continue;
                            }
                        }
                        // Anything else said is a command, or not one: either way the list
                        // has done its job.
                        list_guard.close();

                        // Contextual plugin fast-path (runs at 0 ms right after Tier 0, before LLM).
                        let mut plugin_plan = if is_command {
                            plugins.match_command(&tier0_text, &active_ctx)
                        } else {
                            plugins.match_intent(&tier0_text, &active_ctx)
                        };
                        // A short one-word command spoken on the dictation key ("pause",
                        // "google rust async") is typed like any dictation, with a hint that
                        // the command key would have run it.
                        let command_hint = active_intent == RecordIntent::Dictate
                            && plugin_plan.is_none()
                            && plugins.looks_like_command_key_command(&tier0_text, &active_ctx);

                        // Why a command-key utterance ran nothing; shown on the pill and in History.
                        let mut command_miss: &'static str = "No command matched";
                        // The command chord leaves Ctrl held for a moment after Right Alt is
                        // released. Wait for it (and Shift) before any keystroke is sent, or `k`
                        // would arrive as Ctrl+K and the selection copy as Ctrl+Shift+C.
                        if is_command && plugin_plan.is_some() {
                            let released = tokio::task::spawn_blocking(|| {
                                sys::wait_modifiers_released(Duration::from_millis(1200))
                            })
                            .await
                            .unwrap_or(false);
                            if !released {
                                plugin_plan = None;
                                command_miss = "Release Ctrl first — command not run";
                            }
                        }

                        // An AI action only applies if there's something to act on. With nothing
                        // selected (or clean-up off for an action that doesn't read the selection),
                        // the words were ordinary dictation that started like a command, so they
                        // are pasted below instead of dropped. `match_intent` never returns a
                        // selection action for a terminal, so this Ctrl+C only reaches normal apps.
                        let (is_ai_action, needs_selection) = plugin_plan
                            .as_ref()
                            .map(|p| (p.llm_transform_step().is_some(), p.needs_selection()))
                            .unwrap_or((false, false));
                        let llm_on = !matches!(cfg.resolve_llm(), ResolvedLlm::None);
                        let mut selection = String::new();
                        if is_ai_action {
                            if is_command && !llm_on {
                                // Checked before the selection is read: the edit cannot run, so
                                // don't send Ctrl+C, and let the common refusal below record it.
                                println!("[EDIT] Clean-up LLM is off.");
                                command_miss = "Turn on Clean-up in Models first";
                                plugin_plan = None;
                            } else if needs_selection {
                                use sys::SelectionCapture;
                                let hwnd = active_ctx.hwnd;
                                match tokio::task::spawn_blocking(move || {
                                    sys::capture_selection_text(hwnd)
                                })
                                .await
                                .unwrap_or(SelectionCapture::NothingSelected)
                                {
                                    SelectionCapture::Text(s) => selection = s,
                                    SelectionCapture::NothingSelected => {
                                        if is_command {
                                            println!("[EDIT] no text selected.");
                                            command_miss = "Nothing selected";
                                        } else {
                                            println!("[EDIT] no text selected — pasting as dictation.");
                                        }
                                        plugin_plan = None;
                                    }
                                    refused @ (SelectionCapture::WindowChanged
                                    | SelectionCapture::Unclear) => {
                                        // WindowChanged: the words were a command for a selection
                                        // in the window the user has left. Unclear: text may be
                                        // selected, but it could not be read for certain. Either
                                        // way don't paste the words anywhere (they could replace
                                        // the selection) and don't copy them either.
                                        let (pill, note) = if refused == SelectionCapture::Unclear {
                                            (
                                                "Couldn't read the selection — nothing edited",
                                                "Couldn't tell whether text was selected, so nothing was edited. Copy something else, select the text again and retry.",
                                            )
                                        } else {
                                            (
                                                "Window changed — nothing edited",
                                                "Window changed before the selection was read — nothing edited",
                                            )
                                        };
                                        println!("[EDIT] {pill}");
                                        hud.set_state(HudState::Warning {
                                            message: pill.to_string(),
                                        });
                                        hide_hud_after(&hud, 2400);
                                        let total_ms = t_all.elapsed().as_millis() as u64;
                                        let (app, kind) = friendly_app_name(&active_ctx);
                                        let (detail, method) = plugin_plan
                                            .as_ref()
                                            .map(|p| (Some(p.detail_label()), p.method_name()))
                                            .unwrap_or((None, "plugin".to_string()));
                                        let _ = history.push(
                                            DictationRecord {
                                                id: new_record_id(),
                                                at: now_iso_utc(),
                                                app,
                                                detail,
                                                kind,
                                                mode: mode.id.clone(),
                                                text: tier0_text.clone(),
                                                words: tier0_text.split_whitespace().count(),
                                                outcome: "failed".to_string(),
                                                method,
                                                note: Some(note.to_string()),
                                                audio_ms: Some(audio_ms),
                                                total_ms,
                                            },
                                            Some(&wav),
                                        );
                                        continue;
                                    }
                                }
                            } else if !llm_on {
                                println!("[EDIT] Clean-up LLM is off — pasting as dictation.");
                                plugin_plan = None;
                            }
                        }

                        // The command key never types. If nothing ran, say why and stop here;
                        // the clipboard is left alone and History keeps the words.
                        if is_command && plugin_plan.is_none() {
                            println!("[CMD]  {command_miss}; nothing typed\n       -> {tier0_text}");
                            hud.set_state(HudState::Warning {
                                message: command_miss.to_string(),
                            });
                            hide_hud_after(&hud, 2400);
                            let total_ms = t_all.elapsed().as_millis() as u64;
                            let (app, kind) = friendly_app_name(&active_ctx);
                            let _ = history.push(
                                DictationRecord {
                                    id: new_record_id(),
                                    at: now_iso_utc(),
                                    app,
                                    detail: None,
                                    kind,
                                    mode: mode.id.clone(),
                                    text: tier0_text.clone(),
                                    words: tier0_text.split_whitespace().count(),
                                    outcome: "failed".to_string(),
                                    method: "command".to_string(),
                                    note: Some(format!("{command_miss} — nothing typed")),
                                    audio_ms: Some(audio_ms),
                                    total_ms,
                                },
                                Some(&wav),
                            );
                            continue;
                        }

                        if let Some(plan) = plugin_plan {
                            if let Some((sys_prompt, output_mode)) = plan.llm_transform_step() {
                                let resolved_llm = cfg.resolve_llm();
                                if matches!(resolved_llm, ResolvedLlm::None) {
                                    // Only reached with text selected: never paste the spoken
                                    // command over the user's selection.
                                    println!("[EDIT] skipped — Clean-up LLM is off in Models.");
                                    hud.set_state(HudState::Warning {
                                        message: "Turn on Clean-up in Models to edit selection".to_string(),
                                    });
                                    hide_hud_after(&hud, 2400);
                                    continue;
                                }
                                let cloud_active = matches!(
                                    resolved_llm,
                                    ResolvedLlm::External { leaves_pc: true, .. }
                                );
                                let use_local = matches!(resolved_llm, ResolvedLlm::LocalSidecar);

                                hud.set_state(HudState::Processing {
                                    target_badge: plan.action_label.clone(),
                                    mode_badge: "EDIT".to_string(),
                                    cloud_active,
                                });

                                let user_input = vaak_core::plugins::build_transform_user_prompt(
                                    &selection,
                                    &plan.payload,
                                );
                                // Ensure local llama-server is actually running & healthy (e.g. if just toggled on or idle-unloaded).
                                if use_local && !sidecars.is_llama_running() {
                                    hud.set_state(HudState::WarmingGpu);
                                    models_loading.store(true, Ordering::Relaxed);
                                    if let Err(e) = sidecars.ensure_started(&cfg, root) {
                                        eprintln!("[ERR]  llama-server start failed: {e}");
                                        hud.set_state(HudState::Warning {
                                            message: "Clean-up model failed to start".to_string(),
                                        });
                                        hide_hud_after(&hud, 2400);
                                        continue;
                                    }
                                    if let Err(e) = sidecars.wait_ready(Duration::from_secs(45)).await {
                                        eprintln!("[ERR]  llama-server ready timeout: {e}");
                                        hud.set_state(HudState::Warning {
                                            message: "Clean-up model timed out".to_string(),
                                        });
                                        hide_hud_after(&hud, 2400);
                                        continue;
                                    }
                                    hud.set_state(HudState::Processing {
                                        target_badge: plan.action_label.clone(),
                                        mode_badge: "EDIT".to_string(),
                                        cloud_active: false,
                                    });
                                }
                                let t_llm = Instant::now();
                                let llm_res = match resolved_llm {
                                    ResolvedLlm::External {
                                        id,
                                        provider,
                                        model,
                                        ..
                                    } => {
                                        sidecars
                                            .transform_provider(&id, &provider, &model, sys_prompt, &user_input)
                                            .await
                                    }
                                    ResolvedLlm::LocalSidecar => {
                                        sidecars
                                            .transform_text(sys_prompt, &user_input)
                                            .await
                                    }
                                    ResolvedLlm::None => unreachable!(),
                                };
                                let llm_ms = t_llm.elapsed().as_millis();

                                let transformed = match llm_res {
                                    Ok(t) if !t.trim().is_empty() => t.trim().to_string(),
                                    Ok(_) => {
                                        hud.set_state(HudState::Warning {
                                            message: "LLM returned empty result".to_string(),
                                        });
                                        hide_hud_after(&hud, 2400);
                                        continue;
                                    }
                                    Err(e) => {
                                        eprintln!("[ERR]  selection LLM transform failed: {e}");
                                        hud.set_state(HudState::Warning {
                                            message: "Edit failed — check Clean-up model".to_string(),
                                        });
                                        hide_hud_after(&hud, 2400);
                                        continue;
                                    }
                                };

                                let total_ms = t_all.elapsed().as_millis() as u64;
                                let (app, kind) = friendly_app_name(&active_ctx);
                                let words = transformed.split_whitespace().count();
                                let (outcome_str, method_str, note) = match output_mode {
                                    vaak_core::plugins::TransformOutput::Clipboard => {
                                        let _ = sys::write_clipboard_only(&transformed);
                                        launch_answer_popup(root, &plan.action_label, &transformed);
                                        let short: String = transformed.chars().take(54).collect();
                                        println!(
                                            "[EDIT] {} | {total_ms}ms (stt {stt_ms}ms, llm {llm_ms}ms) -> popup + clipboard\n       -> {transformed}",
                                            plan.detail_label()
                                        );
                                        hud.set_state(HudState::Done {
                                            preview: format!("Copied — {short}"),
                                        });
                                        (
                                            "clipboard".to_string(),
                                            plan.method_name(),
                                            Some("Shown in popup & copied to clipboard".to_string()),
                                        )
                                    }
                                    vaak_core::plugins::TransformOutput::Replace => {
                                        match injector.inject_into_start_window(&transformed, &active_ctx, false) {
                                            Ok(InjectOutcome::Injected { method }) => {
                                                println!(
                                                    "[EDIT] {} | {total_ms}ms (stt {stt_ms}ms, llm {llm_ms}ms) via {method}\n       -> {transformed}",
                                                    plan.detail_label()
                                                );
                                                let short: String = transformed.chars().take(54).collect();
                                                hud.set_state(HudState::Done {
                                                    preview: format!("{} — {short}", plan.action_label),
                                                });
                                                ("pasted".to_string(), plan.method_name(), None)
                                            }
                                            Ok(InjectOutcome::BlockedByUipiFallbackClipboard) => {
                                                hud.set_state(HudState::Warning {
                                                    message: "Admin window — press Ctrl+V".to_string(),
                                                });
                                                (
                                                    "clipboard".to_string(),
                                                    plan.method_name(),
                                                    Some("Admin window — copied to clipboard instead".to_string()),
                                                )
                                            }
                                            Ok(InjectOutcome::ForegroundChangedFallbackClipboard) => {
                                                println!(
                                                    "[WARN] {} | window changed before the edit was pasted; copied to clipboard\n       -> {transformed}",
                                                    plan.detail_label()
                                                );
                                                hud.set_state(HudState::Warning {
                                                    message: "Window changed — copied to clipboard".to_string(),
                                                });
                                                (
                                                    "clipboard".to_string(),
                                                    plan.method_name(),
                                                    Some("Window changed — copied to clipboard instead".to_string()),
                                                )
                                            }
                                            Err(e) => {
                                                // The selection was not replaced; the edited text is kept below.
                                                eprintln!(
                                                    "[ERR]  {} paste failed ({e}); not pasted\n       -> {transformed}",
                                                    plan.detail_label()
                                                );
                                                let (pill, note) =
                                                    paste_failed_messages(cfg.general.history_limit > 0);
                                                hud.set_state(HudState::Warning { message: pill });
                                                ("failed".to_string(), plan.method_name(), Some(note))
                                            }
                                        }
                                    }
                                };

                                let _ = history.push(
                                    DictationRecord {
                                        id: new_record_id(),
                                        at: now_iso_utc(),
                                        app,
                                        detail: Some(plan.detail_label()),
                                        kind,
                                        mode: mode.id.clone(),
                                        text: transformed,
                                        words,
                                        outcome: outcome_str,
                                        method: method_str,
                                        note,
                                        audio_ms: Some(audio_ms),
                                        total_ms,
                                    },
                                    Some(&wav),
                                );

                                hide_hud_after(&hud, 1800);
                                continue;
                            }

                            let exec = PlatformActionExecutor::execute(&plan, &active_ctx);
                            let total_ms = t_all.elapsed().as_millis() as u64;
                            let (app, kind) = friendly_app_name(&active_ctx);
                            let words = plan.payload.split_whitespace().count();
                            let (outcome_str, method_str, note) = match exec {
                                Ok(ActionOutcome::Executed { method }) => {
                                    println!(
                                        "[PLUG] {} | {total_ms}ms (stt {stt_ms}ms) via {method}\n       -> {}",
                                        plan.detail_label(),
                                        plan.payload
                                    );
                                    hud.set_state(HudState::Done {
                                        preview: plan.hud_preview(),
                                    });
                                    ("pasted".to_string(), method, None)
                                }
                                Ok(ActionOutcome::ForegroundChangedFallbackClipboard) => {
                                    println!(
                                        "[WARN] Window changed before or during plugin action; text copied to clipboard."
                                    );
                                    hud.set_state(HudState::Warning {
                                        message: "Window changed — copied to clipboard".to_string(),
                                    });
                                    (
                                        "clipboard".to_string(),
                                        plan.method_name(),
                                        Some("Window changed — copied to clipboard instead".to_string()),
                                    )
                                }
                                Ok(ActionOutcome::BlockedByUipiFallbackClipboard) => {
                                    hud.set_state(HudState::Warning {
                                        message: "Admin window — press Ctrl+V".to_string(),
                                    });
                                    (
                                        "clipboard".to_string(),
                                        plan.method_name(),
                                        Some("Admin window — copied to clipboard instead".to_string()),
                                    )
                                }
                                Ok(ActionOutcome::Failed(failure)) => {
                                    let (pill, note) = action_failed_messages(failure);
                                    println!(
                                        "[WARN] {} stopped: {note}\n       -> {}",
                                        plan.detail_label(),
                                        plan.payload
                                    );
                                    hud.set_state(HudState::Warning { message: pill.to_string() });
                                    ("failed".to_string(), plan.method_name(), Some(note.to_string()))
                                }
                                Err(e) => {
                                    // Steps before the failed paste may already have run (e.g. `/` focused search).
                                    eprintln!(
                                        "[ERR]  {} action failed ({e}); not pasted\n       -> {}",
                                        plan.detail_label(),
                                        plan.payload
                                    );
                                    let (pill, note) =
                                        paste_failed_messages(cfg.general.history_limit > 0);
                                    hud.set_state(HudState::Warning { message: pill });
                                    ("failed".to_string(), plan.method_name(), Some(note))
                                }
                            };
                            let action_failed = outcome_str == "failed";

                            let _ = history.push(
                                DictationRecord {
                                    id: new_record_id(),
                                    at: now_iso_utc(),
                                    app,
                                    detail: Some(plan.detail_label()),
                                    kind,
                                    mode: mode.id.clone(),
                                    text: plan.payload,
                                    words,
                                    outcome: outcome_str,
                                    method: method_str,
                                    note,
                                    audio_ms: Some(audio_ms),
                                    total_ms,
                                },
                                Some(&wav),
                            );

                            // A warning is a sentence to read, so it stays a little longer.
                            hide_hud_after(&hud, if action_failed { 2400 } else { 1500 });
                            continue;
                        }

                        let t_llm = Instant::now();
                        // Set when a transform mode (structured prompt, shell command) fell back
                        // to the spoken words, so the pill can say so instead of a silent paste.
                        let mut transform_failed: Option<String> = None;
                        let transform_mode = is_transform_mode(mode);
                        let is_shell_mode = mode.id == "shell-translate";
                        let final_text = if run_llm {
                            let sys_prompt = effective_mode_system_prompt(mode, &active_ctx);
                            let llm_res = match cfg.resolve_llm() {
                                ResolvedLlm::External {
                                    id,
                                    provider,
                                    model,
                                    ..
                                } => {
                                    if transform_mode {
                                        sidecars
                                            .transform_mode_provider_checked(
                                                &id,
                                                &provider,
                                                &model,
                                                &sys_prompt,
                                                &dict.whisper_prime.terms,
                                                &tier0_text,
                                                is_shell_mode,
                                            )
                                            .await
                                    } else {
                                        sidecars
                                            .cleanup_provider_checked(
                                                &id,
                                                &provider,
                                                &model,
                                                &sys_prompt,
                                                &dict.whisper_prime.terms,
                                                &tier0_text,
                                            )
                                            .await
                                    }
                                }
                                ResolvedLlm::LocalSidecar => {
                                    if !sidecars.is_llama_running() {
                                        models_loading.store(true, Ordering::Relaxed);
                                        if sidecars.ensure_started(&cfg, root).is_ok() {
                                            let _ = sidecars.wait_ready(Duration::from_secs(45)).await;
                                        }
                                    }
                                    if transform_mode {
                                        sidecars
                                            .transform_mode_checked(
                                                &sys_prompt,
                                                &tier0_text,
                                                is_shell_mode,
                                            )
                                            .await
                                    } else {
                                        sidecars
                                            .cleanup_text_checked(
                                                &sys_prompt,
                                                &dict.whisper_prime.terms,
                                                &tier0_text,
                                            )
                                            .await
                                    }
                                }
                                ResolvedLlm::None => Ok(CleanupVerdict::Accepted(tier0_text.clone())),
                            };
                            match llm_res {
                                Ok(CleanupVerdict::Accepted(cleaned)) if !cleaned.is_empty() => cleaned,
                                Ok(CleanupVerdict::Accepted(_)) => tier0_text,
                                Ok(CleanupVerdict::Rejected { reason }) => {
                                    println!(
                                        "[LLM]  {} output rejected ({reason}); using the spoken words",
                                        mode.label
                                    );
                                    if transform_mode {
                                        transform_failed = Some(reason.to_string());
                                    }
                                    tier0_text
                                }
                                Err(e) => {
                                    eprintln!("[WARN] llm cleanup failed ({e}); falling back to Tier 0");
                                    if transform_mode {
                                        transform_failed = Some("model unavailable".to_string());
                                    }
                                    tier0_text
                                }
                            }
                        } else {
                            if transform_mode && matches!(cfg.resolve_llm(), ResolvedLlm::None) {
                                transform_failed = Some("Clean-up LLM is off in Models".to_string());
                            }
                            tier0_text
                        };
                        let llm_ms = t_llm.elapsed().as_millis();

                        let auto_send = effective_auto_send(cfg.general.dictate_and_send, mode);
                        let outcome: Result<InjectOutcome> = if active_ctx.kind
                            == vaak_core::ports::TargetKind::TerminalWsl
                            && active_ctx
                                .wsl
                                .as_ref()
                                .is_some_and(|w| w.can_bridge_inject())
                        {
                            let pane_id = active_ctx.wsl.as_ref().and_then(|w| w.pane_id.clone());
                            let bridge = Arc::clone(&wsl_bridge);
                            let text_owned = final_text.clone();
                            let inject_res = tokio::time::timeout(
                                Duration::from_secs(3),
                                tokio::task::spawn_blocking(move || {
                                    bridge.inject_text(pane_id, &text_owned, auto_send)
                                }),
                            )
                            .await;
                            match inject_res {
                                Ok(Ok(Ok(method))) => Ok(InjectOutcome::Injected { method }),
                                Ok(Ok(Err(e))) => {
                                    // The bridge reports errors before its own Enter step, so
                                    // this pane hasn't had Enter yet: the paste below may send it.
                                    eprintln!("[WARN] WSL bridge inject failed ({e}); falling back to clipboard");
                                    injector.inject_into_start_window(&final_text, &active_ctx, auto_send)
                                }
                                _ => {
                                    // The bridge call isn't cancelled by the timeout and may still
                                    // paste and press Enter, so the fallback never adds a second Enter.
                                    eprintln!("[WARN] WSL bridge inject timed out; falling back to clipboard");
                                    injector.inject_into_start_window(&final_text, &active_ctx, false)
                                }
                            }
                        } else {
                            injector.inject_into_start_window(&final_text, &active_ctx, auto_send)
                        };
                        let total_ms = t_all.elapsed().as_millis() as u64;

                        let (app, kind) = friendly_app_name(&active_ctx);
                        let detail = active_ctx
                            .wsl
                            .as_ref()
                            .and_then(|w| w.leaf_command.clone());
                        let words = final_text.split_whitespace().count();

                        let (outcome_str, method_str, note) = match &outcome {
                            Ok(InjectOutcome::Injected { method }) => {
                                println!(
                                    "[DONE] {badge} · {} | {total_ms}ms (stt {stt_ms}ms, llm {llm_ms}ms) via {method}\n       -> {final_text}",
                                    mode.label
                                );
                                if let Some(reason) = &transform_failed {
                                    hud.set_state(HudState::Warning {
                                        message: "Couldn't transform — pasted your words".to_string(),
                                    });
                                    (
                                        "pasted".to_string(),
                                        method.clone(),
                                        Some(format!(
                                            "{} couldn't transform this ({reason}), so your words were pasted as spoken.",
                                            mode.label
                                        )),
                                    )
                                } else if command_hint {
                                    println!("[HINT] typed; the command key would have run this as a command.");
                                    hud.set_state(HudState::Warning {
                                        message: "Typed — hold Ctrl for a command".to_string(),
                                    });
                                    (
                                        "pasted".to_string(),
                                        method.clone(),
                                        Some(
                                            "Typed as dictation. To run it as a voice command, hold Ctrl, then Right Alt."
                                                .to_string(),
                                        ),
                                    )
                                } else {
                                    hud.set_state(HudState::Done {
                                        preview: final_text.clone(),
                                    });
                                    ("pasted".to_string(), method.clone(), None)
                                }
                            }
                            Ok(InjectOutcome::BlockedByUipiFallbackClipboard) => {
                                println!(
                                    "[WARN] Target window is elevated (Admin/UIPI). Transcript copied — press Ctrl+V / Ctrl+Shift+V.\n       -> {final_text}"
                                );
                                hud.set_state(HudState::Warning {
                                    message: "Admin window — press Ctrl+V".to_string(),
                                });
                                (
                                    "clipboard".to_string(),
                                    "clipboard_uipi_fallback".to_string(),
                                    Some("Admin window — copied to clipboard instead".to_string()),
                                )
                            }
                            Ok(InjectOutcome::ForegroundChangedFallbackClipboard) => {
                                println!(
                                    "[WARN] {badge} · {} | window changed before paste; copied to clipboard\n       -> {final_text}",
                                    mode.label
                                );
                                hud.set_state(HudState::Warning {
                                    message: "Window changed — copied to clipboard".to_string(),
                                });
                                (
                                    "clipboard".to_string(),
                                    "clipboard_window_changed".to_string(),
                                    Some("Window changed — copied to clipboard instead".to_string()),
                                )
                            }
                            Err(e) => {
                                eprintln!(
                                    "[ERR]  {badge} · {} paste failed ({e}); not pasted\n       -> {final_text}",
                                    mode.label
                                );
                                let (pill, note) =
                                    paste_failed_messages(cfg.general.history_limit > 0);
                                hud.set_state(HudState::Warning { message: pill });
                                (
                                    "failed".to_string(),
                                    "clipboard_unavailable".to_string(),
                                    Some(note),
                                )
                            }
                        };

                        let _ = history.push(
                            DictationRecord {
                                id: new_record_id(),
                                at: now_iso_utc(),
                                app,
                                detail,
                                kind,
                                mode: mode.id.clone(),
                                text: final_text,
                                words,
                                outcome: outcome_str,
                                method: method_str,
                                note,
                                audio_ms: Some(audio_ms),
                                total_ms,
                            },
                            Some(&wav),
                        );

                        // The hint is a sentence to read, so it stays a little longer.
                        hide_hud_after(&hud, if command_hint { 2600 } else { 1500 });
                    }
                }
            }
        }
    }
}

fn main() -> Result<()> {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .with_ansi(false)
        .with_writer(std::io::stderr)
        .try_init();

    let args: Vec<String> = env::args().skip(1).collect();
    let root = config_root();
    if matches!(
        args.first().map(String::as_str),
        Some("run") | Some("doctor") | Some("test-record")
    ) {
        let _ = ensure_default_workspace(&root, detect_nvidia_cuda_version().is_some());
    }

    match args.first().map(String::as_str) {
        Some("doctor") => run_doctor(&root)?,
        #[cfg(any(windows, target_os = "linux"))]
        Some("test-record") => {
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(run_test_record(&root))?;
        }
        #[cfg(any(windows, target_os = "linux"))]
        Some("run") => {
            let Some(_single_instance) = sys::SingleInstanceGuard::acquire() else {
                eprintln!("vaak is already running; exiting duplicate instance.");
                return Ok(());
            };
            let cfg = VaakConfig::load(&root.join("config.toml"))?;
            #[cfg(windows)]
            if cfg.hud.backend.eq_ignore_ascii_case("gdi") {
                let hud = std::sync::Arc::new(vaak_win32::hud::Win32PillHud::spawn());
                let rt = tokio::runtime::Runtime::new()?;
                rt.block_on(run_daemon(&root, hud, None, None))?;
                return Ok(());
            }
            {
                let (tray_tx, tray_rx) =
                    tokio::sync::mpsc::unbounded_channel::<vaak_hud_rune::TrayAction>();
                let root_worker = root.clone();
                vaak_hud_rune::run_rune_host(
                    cfg.hud.clone(),
                    move |action| {
                        let _ = tray_tx.send(action);
                    },
                    move |rune_hud| {
                        let rt = match tokio::runtime::Runtime::new() {
                            Ok(r) => r,
                            Err(e) => {
                                eprintln!("failed to create tokio runtime: {e}");
                                rune_hud.quit();
                                return;
                            }
                        };
                        let hud_trait: std::sync::Arc<dyn vaak_core::ports::HudOverlay> =
                            rune_hud.clone();
                        if let Err(e) =
                            rt.block_on(run_daemon(&root_worker, hud_trait, Some(rune_hud.clone()), Some(tray_rx)))
                        {
                            eprintln!("vaak daemon error: {e}");
                        }
                        rune_hud.quit();
                    },
                );
            }
        }
        _ => {
            println!("vaak 0.1.0 — developer-first voice dictation for Windows 11 & Linux");
            println!("\nUsage:");
            println!("  vaak doctor        Check GPU, sidecars, models, config, and mode profiles");
            println!("  vaak test-record   Record 5s and print speech + LLM timings");
            println!("  vaak run           Start live Right-Alt dictation daemon");
        }
    }
    Ok(())
}
