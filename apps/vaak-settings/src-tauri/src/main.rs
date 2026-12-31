#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod updater;

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;
use vaak_core::config::{
    default_config_root, detect_nvidia_cuda_version, ensure_default_workspace,
    find_local_stt_catalog, is_local_stt_model_ready, load_modes, path_size_mb, resolve_llama_bin,
    resolve_onnx_bin, resolve_whisper_bin, save_mode, DictionaryConfig, LocalSttEngine,
    ModeProfile, ModelTier, ProviderConfig, ProviderPreset, ResolvedLlm, ResolvedStt, VaakConfig,
    LOCAL_LLM_MODEL_FILE, LOCAL_LLM_MODEL_SIZE_MB, LOCAL_LLM_MODEL_URL, LOCAL_STT_CATALOG,
};
use vaak_core::history::{DictationRecord, HistoryStore};
use vaak_core::ipc::{
    CleanupStatus, DaemonStatus, GpuStatus, IpcMessage, IpcRequest, MicStatus, SpeechStatus,
};

#[cfg(windows)]
mod sys {
    pub use vaak_win32::audio::{default_input_device_name, list_input_devices};
    pub use vaak_win32::is_daemon_mutex_held;
    pub use vaak_win32::sound::{play as play_sound, SoundCue};
    pub const DAEMON_BIN: &str = "vaak.exe";
    pub const ONNX_DEFAULT_REL: &str = "bin/vaak-stt-onnx.exe";
}

#[cfg(target_os = "linux")]
mod sys {
    pub use vaak_linux::audio::{default_input_device_name, list_input_devices};
    pub use vaak_linux::is_daemon_mutex_held;
    pub use vaak_linux::sound::{play as play_sound, SoundCue};
    pub const DAEMON_BIN: &str = "vaak";
    pub const ONNX_DEFAULT_REL: &str = "bin/vaak-stt-onnx";
}
use vaak_core::plugins::{ensure_default_plugins, save_plugin, PluginRegistry, PluginSpec};
use vaak_core::sidecar::{
    check_provider, delete_groq_api_key, delete_provider_api_key, delete_provider_gateway_token,
    get_groq_api_key, get_provider_api_key, get_provider_gateway_token, set_groq_api_key,
    set_provider_api_key, set_provider_gateway_token, verify_groq_key, ProviderCheckResult,
};

struct StreamState {
    level_abort: Mutex<Option<tokio::task::AbortHandle>>,
    key_abort: Mutex<Option<tokio::task::AbortHandle>>,
}

impl Default for StreamState {
    fn default() -> Self {
        Self {
            level_abort: Mutex::new(None),
            key_abort: Mutex::new(None),
        }
    }
}

fn config_root() -> PathBuf {
    default_config_root()
}

fn load_cfg(root: &Path) -> Result<VaakConfig, String> {
    let cfg_path = root.join("config.toml");
    if !cfg_path.exists() {
        let _ = ensure_default_workspace(root, detect_nvidia_cuda_version().is_some());
    }
    VaakConfig::load(&cfg_path).map_err(|e| e.to_string())
}

#[cfg(windows)]
async fn ipc_call_with_timeout(
    req: IpcRequest,
    read_timeout: std::time::Duration,
) -> Result<IpcMessage, String> {
    use std::time::Duration;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::windows::named_pipe::ClientOptions;
    use vaak_core::ipc::PIPE_NAME;

    // Windows named pipes return ERROR_PIPE_BUSY (231) whenever another client connects
    // during the brief window while the server allocates the next pipe instance.
    const ERROR_PIPE_BUSY: i32 = 231;
    let pipe = {
        let mut attempt = 0u32;
        loop {
            match ClientOptions::new().open(PIPE_NAME) {
                Ok(p) => break p,
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && attempt < 15 => {
                    attempt += 1;
                    tokio::time::sleep(Duration::from_millis(35)).await;
                }
                Err(e) => return Err(format!("daemon not reachable: {e}")),
            }
        }
    };

    let (read_half, mut write_half) = tokio::io::split(pipe);
    let mut line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    line.push('\n');
    write_half
        .write_all(line.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    write_half.flush().await.map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(read_half);
    let mut resp_line = String::new();
    let n = tokio::time::timeout(read_timeout, reader.read_line(&mut resp_line))
        .await
        .map_err(|_| "daemon IPC read timed out".to_string())?
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("daemon closed IPC pipe".into());
    }
    serde_json::from_str(resp_line.trim()).map_err(|e| e.to_string())
}

#[cfg(windows)]
async fn ipc_call(req: IpcRequest) -> Result<IpcMessage, String> {
    ipc_call_with_timeout(req, std::time::Duration::from_secs(3)).await
}

#[cfg(target_os = "linux")]
async fn ipc_call_with_timeout(
    req: IpcRequest,
    read_timeout: std::time::Duration,
) -> Result<IpcMessage, String> {
    use tokio::io::{AsyncBufReadExt, BufReader};
    use tokio::net::UnixStream;
    use vaak_core::ipc::unix_socket_path;

    let path = unix_socket_path();
    let stream = UnixStream::connect(&path)
        .await
        .map_err(|e| format!("daemon not reachable: {e}"))?;
    let (read_half, mut write_half) = tokio::io::split(stream);
    let mut line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    line.push('\n');
    write_half
        .write_all(line.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    write_half.flush().await.map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(read_half);
    let mut resp_line = String::new();
    let n = tokio::time::timeout(read_timeout, reader.read_line(&mut resp_line))
        .await
        .map_err(|_| "daemon IPC read timed out".to_string())?
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("daemon closed IPC socket".into());
    }
    serde_json::from_str(resp_line.trim()).map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
async fn ipc_call(req: IpcRequest) -> Result<IpcMessage, String> {
    ipc_call_with_timeout(req, std::time::Duration::from_secs(3)).await
}

#[cfg(not(any(windows, target_os = "linux")))]
async fn ipc_call_with_timeout(
    _req: IpcRequest,
    _read_timeout: std::time::Duration,
) -> Result<IpcMessage, String> {
    Err("daemon IPC is not supported on this OS".into())
}

#[cfg(not(any(windows, target_os = "linux")))]
async fn ipc_call(_req: IpcRequest) -> Result<IpcMessage, String> {
    Err("daemon IPC is not supported on this OS".into())
}

async fn notify_reload() {
    let _ = ipc_call(IpcRequest::ReloadConfig).await;
}

#[derive(Serialize, Deserialize)]
struct AnswerPopup {
    title: String,
    body: String,
}

#[tauri::command]
fn get_answer_popup() -> Option<AnswerPopup> {
    if !env::args().any(|a| a == "--answer") {
        return None;
    }
    let raw = std::fs::read_to_string(config_root().join("last_answer.json")).ok()?;
    serde_json::from_str::<AnswerPopup>(&raw).ok()
}

#[tauri::command]
fn close_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.close();
    }
}

/// The Explain popup's border, drawn by Windows along its rounded corners, in the page's border colour. True when
/// Windows drew it (Windows 11), so the page can drop its own square border.
#[tauri::command]
fn set_window_border(app: AppHandle, r: u8, g: u8, b: u8) -> bool {
    #[cfg(windows)]
    if let Some(win) = app.get_webview_window("main") {
        if let Ok(hwnd) = win.hwnd() {
            return vaak_win32::memory::set_window_border(hwnd.0 as *mut std::ffi::c_void, r, g, b);
        }
    }
    let _ = (app, r, g, b);
    false
}

/// Whether the clean-up model's file is on disk (Home offers "This PC" only then).
#[tauri::command]
fn cleanup_model_present() -> bool {
    let root = config_root();
    load_cfg(&root).map(|cfg| root.join(&cfg.llm.local_model).exists()).unwrap_or(false)
}

#[tauri::command]
fn show_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
    }
}

fn probe_offline_gpu() -> Option<GpuStatus> {
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;

    let mut cmd = Command::new("nvidia-smi");
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = cmd
        .args([
            "--query-gpu=name,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .trim()
        .to_string();
    let mut parts = line.splitn(2, ',');
    let name = parts.next()?.trim().to_string();
    let total_mb = parts
        .next()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);
    if name.is_empty() {
        return None;
    }
    Some(GpuStatus {
        name,
        total_mb,
        parts: Vec::new(),
    })
}

#[tauri::command]
async fn get_status() -> Result<DaemonStatus, String> {
    if let Ok(IpcMessage::Status(status)) = ipc_call(IpcRequest::GetStatus).await {
        return Ok(status);
    }

    // Daemon not running — compute offline status from local files so settings still work.
    let root = config_root();
    let cfg = load_cfg(&root)?;
    let model_path = root.join(&cfg.stt.local_model);
    let local_engine = cfg.stt.effective_local_engine();
    let size_mb = path_size_mb(&model_path);
    let state = if is_local_stt_model_ready(&model_path, local_engine) {
        "stopped"
    } else {
        "missing"
    };
    #[cfg(any(windows, target_os = "linux"))]
    let mic_name = sys::default_input_device_name();
    #[cfg(not(any(windows, target_os = "linux")))]
    let mic_name: Option<String> = None;

    Ok(DaemonStatus {
        running: false,
        paused: false,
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
                typical_ms: None,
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
                device: if local_engine.is_onnx() {
                    "CPU".to_string()
                } else {
                    "GPU".to_string()
                },
                state: state.to_string(),
                typical_ms: None,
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
        wsl: "not-set-up".to_string(),
        gpu: probe_offline_gpu(),
        memory: None,
        mic: MicStatus {
            chosen: if cfg.audio.device == "default" {
                mic_name.clone().unwrap_or_else(|| "System default".into())
            } else {
                cfg.audio.device.clone()
            },
            connected: mic_name.is_some(),
            using_instead: None,
        },
    })
}

#[tauri::command]
fn get_config() -> Result<VaakConfig, String> {
    load_cfg(&config_root())
}

#[tauri::command]
async fn save_config(cfg: VaakConfig) -> Result<(), String> {
    let root = config_root();
    cfg.save(&root.join("config.toml"))
        .map_err(|e| e.to_string())?;
    notify_reload().await;
    Ok(())
}

#[tauri::command]
fn get_devices() -> Vec<String> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        sys::list_input_devices()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Vec::new()
    }
}

#[tauri::command]
fn get_history() -> Result<Vec<DictationRecord>, String> {
    let root = config_root();
    let cfg = load_cfg(&root)?;
    let store = HistoryStore::open(&root, cfg.general.history_limit, cfg.general.audio_ring_buffer)
        .map_err(|e| e.to_string())?;
    Ok(store.records().to_vec())
}

#[tauri::command]
async fn clear_history() -> Result<(), String> {
    let root = config_root();
    let cfg = load_cfg(&root)?;
    let mut store =
        HistoryStore::open(&root, cfg.general.history_limit, cfg.general.audio_ring_buffer)
            .map_err(|e| e.to_string())?;
    store.clear().map_err(|e| e.to_string())?;
    notify_reload().await;
    Ok(())
}

#[tauri::command]
async fn delete_dictation(id: String) -> Result<(), String> {
    let root = config_root();
    let cfg = load_cfg(&root)?;
    let mut store =
        HistoryStore::open(&root, cfg.general.history_limit, cfg.general.audio_ring_buffer)
            .map_err(|e| e.to_string())?;
    store.remove(&id).map_err(|e| e.to_string())?;
    notify_reload().await;
    Ok(())
}

#[tauri::command]
fn get_dictionary() -> Result<DictionaryConfig, String> {
    let root = config_root();
    Ok(DictionaryConfig::load(&root.join("dictionary.toml")).unwrap_or_default())
}

#[tauri::command]
async fn save_dictionary(dict: DictionaryConfig) -> Result<(), String> {
    let root = config_root();
    dict.save(&root.join("dictionary.toml"))
        .map_err(|e| e.to_string())?;
    notify_reload().await;
    Ok(())
}

#[derive(Serialize)]
struct ModeWithDefault {
    #[serde(flatten)]
    mode: ModeProfile,
    default_prompt: Option<String>,
}

#[tauri::command]
fn get_modes() -> Result<Vec<ModeWithDefault>, String> {
    let root = config_root();
    let modes = load_modes(&root.join("modes")).map_err(|e| e.to_string())?;
    Ok(modes
        .into_iter()
        .map(|mode| {
            let default_prompt = vaak_core::config::default_mode_prompt(&mode.id);
            ModeWithDefault {
                mode,
                default_prompt,
            }
        })
        .collect())
}

#[tauri::command]
async fn reset_settings() -> Result<(), String> {
    let root = config_root();
    let mut cfg = load_cfg(&root)?;
    let defaults = VaakConfig::from_embedded_defaults().map_err(|e| e.to_string())?;
    cfg.hotkeys = defaults.hotkeys;
    cfg.audio.device = defaults.audio.device;
    cfg.audio.lazy_open = defaults.audio.lazy_open;
    cfg.general.default_mode = defaults.general.default_mode;
    cfg.general.sounds = defaults.general.sounds;
    cfg.general.dictate_and_send = defaults.general.dictate_and_send;
    cfg.hud = defaults.hud;
    cfg.save(&root.join("config.toml"))
        .map_err(|e| e.to_string())?;
    vaak_core::config::reset_default_modes_and_dictionary(&root).map_err(|e| e.to_string())?;
    notify_reload().await;
    Ok(())
}

/// Returns up to `max_lines` trailing diagnostic lines from `logs/daemon.log`.
/// Uses a strict prefix allowlist so multiline dictation/LLM continuation lines can never leak
/// into a diagnostic report ("Never your dictations or audio").
#[tauri::command]
fn get_log_tail(max_lines: Option<usize>) -> Vec<String> {
    const SAFE_PREFIXES: &[&str] = &[
        "[GPU]",
        "[Config]",
        "[Dict]",
        "[Modes]",
        "[Plugin]",
        "[PLUG]",
        "[REC]",
        "[DONE]",
        "[LLM]",
        "[EDIT]",
        "[IPC]",
        "[TRAY]",
        "[CFG]",
        "[IDLE]",
        "[VAD]",
        "[SKIP]",
        "[WARN]",
        "[ERR]",
        "Booting ",
        "vaak is LIVE",
        "vaak daemon ",
        "vaak is already",
    ];
    let limit = max_lines.unwrap_or(200).clamp(1, 500);
    let log_path = config_root().join("logs").join("daemon.log");
    let Ok(raw) = std::fs::read_to_string(&log_path) else {
        return Vec::new();
    };
    let filtered: Vec<String> = raw
        .lines()
        .filter_map(|line| {
            // Continuation lines of multiline transcripts/outputs never start with a daemon tag
            // or ISO tracing timestamp, so requiring an explicit prefix drops them by construction.
            if let Some(rest) = line.strip_prefix("[RAW]") {
                if let Some(close) = rest.find(')') {
                    return Some(format!("[RAW]{} [redacted]", &rest[..=close]));
                }
                return Some("[RAW] [redacted]".to_string());
            }
            let is_tracing_ts = line.len() >= 20
                && line.as_bytes()[0].is_ascii_digit()
                && line.as_bytes()[4] == b'-'
                && line.as_bytes()[7] == b'-'
                && line.as_bytes()[10] == b'T';
            if !is_tracing_ts && !SAFE_PREFIXES.iter().any(|p| line.starts_with(p)) {
                return None;
            }
            let sanitized = if let Some(idx) = line.find(" -> ") {
                format!("{} -> [redacted]", &line[..idx])
            } else if let Some(idx) = line.find("payload=") {
                format!("{}payload=[redacted]", &line[..idx])
            } else {
                line.to_string()
            };
            Some(sanitized)
        })
        .collect();
    let start = filtered.len().saturating_sub(limit);
    filtered[start..].to_vec()
}

#[tauri::command]
async fn save_modes(modes: Vec<ModeProfile>, default_mode: String) -> Result<(), String> {
    let root = config_root();
    let modes_dir = root.join("modes");
    let keep_ids: std::collections::HashSet<String> =
        modes.iter().map(|m| m.id.clone()).collect();
    if let Ok(entries) = std::fs::read_dir(&modes_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("toml") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if !keep_ids.contains(stem) {
                        let _ = std::fs::remove_file(&path);
                    }
                }
            }
        }
    }
    for m in &modes {
        // Enforce safety invariant: shell-translate never auto-executes.
        let mut m = m.clone();
        if m.id == "shell-translate" {
            m.never_auto_execute = true;
        }
        save_mode(&modes_dir, &m).map_err(|e| e.to_string())?;
    }
    let mut cfg = load_cfg(&root)?;
    cfg.general.default_mode = default_mode;
    cfg.save(&root.join("config.toml"))
        .map_err(|e| e.to_string())?;
    notify_reload().await;
    Ok(())
}

#[derive(Serialize)]
struct ProviderSummary {
    id: String,
    preset: ProviderPreset,
    label: String,
    enabled: bool,
    base_url: String,
    model: String,
    models: Vec<String>,
    stt_models: Vec<String>,
    supports_stt: bool,
    supports_llm: bool,
    account_id: Option<String>,
    gateway_id: Option<String>,
    leaves_pc: bool,
    key_saved: bool,
    key_end: Option<String>,
    key_masked: Option<String>,
    gateway_token_saved: bool,
}

fn mask_tail(secret: &str) -> String {
    secret
        .chars()
        .rev()
        .take(4)
        .collect::<String>()
        .chars()
        .rev()
        .collect()
}

/// Non-secret visual fingerprint of a saved API key (prefix + masked middle + last 4 chars),
/// e.g. `sk-or-••••••••b7ea` or `gsk_••••••••91f2`. The full key is never returned to the UI.
fn mask_secret(secret: &str) -> String {
    let chars: Vec<char> = secret.trim().chars().collect();
    let len = chars.len();
    if len <= 4 {
        return "••••••••".to_string();
    }
    if len < 10 {
        let head: String = chars.iter().take(2).collect();
        let tail: String = chars.iter().skip(len - 2).collect();
        return format!("{head}••••{tail}");
    }
    let prefix_len = if secret.trim().starts_with("sk-or-") || secret.trim().starts_with("sk-ant-") {
        6
    } else {
        4
    };
    let head: String = chars.iter().take(prefix_len).collect();
    let tail: String = chars.iter().skip(len - 4).collect();
    format!("{head}••••••••{tail}")
}

fn summarize_provider(id: String, p: ProviderConfig) -> ProviderSummary {
    let key = get_provider_api_key(&id).ok().flatten();
    let gw_tok = get_provider_gateway_token(&id).ok().flatten();
    let leaves_pc = p.leaves_pc();
    let base_url = p.effective_base_url();
    let model = p.effective_model();
    let models = p.effective_models();
    let stt_models = p.effective_stt_models();
    let supports_stt = p.preset.supports_stt();
    let supports_llm = p.preset.supports_llm();
    ProviderSummary {
        id,
        preset: p.preset,
        label: p.label,
        enabled: p.enabled,
        base_url,
        model,
        models,
        stt_models,
        supports_stt,
        supports_llm,
        account_id: p.account_id,
        gateway_id: p.gateway_id,
        leaves_pc,
        key_saved: key.is_some(),
        key_end: key.as_deref().map(mask_tail),
        key_masked: key.as_deref().map(mask_secret),
        gateway_token_saved: gw_tok.is_some(),
    }
}

#[tauri::command]
fn list_providers() -> Result<Vec<ProviderSummary>, String> {
    let cfg = load_cfg(&config_root())?;
    let mut out: Vec<ProviderSummary> = cfg
        .providers
        .iter()
        .map(|(id, p)| summarize_provider(id.clone(), p.clone()))
        .collect();
    if cfg.byok.groq.enabled && !cfg.providers.contains_key("groq") {
        if let Some(p) = cfg.effective_provider("groq") {
            out.push(summarize_provider("groq".to_string(), p));
        }
    }
    Ok(out)
}

#[tauri::command]
async fn save_provider(
    id: String,
    mut provider: ProviderConfig,
    api_key: Option<String>,
    gateway_token: Option<String>,
    skip_check: Option<bool>,
) -> Result<ProviderCheckResult, String> {
    let id = id.trim().to_ascii_lowercase();
    if id.is_empty() || id == "none" || id == "local" {
        return Err("Invalid provider ID.".to_string());
    }
    let root = config_root();
    let mut cfg = load_cfg(&root)?;

    let new_key = api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let new_gw_tok = gateway_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let effective_key = match &new_key {
        Some(k) => Some(k.clone()),
        None => get_provider_api_key(&id).ok().flatten(),
    };
    let effective_gw_tok = match &new_gw_tok {
        Some(t) => Some(t.clone()),
        None => get_provider_gateway_token(&id).ok().flatten(),
    };

    let check = if skip_check.unwrap_or(false) {
        ProviderCheckResult {
            ok: true,
            models: Vec::new(),
            error: None,
        }
    } else {
        check_provider(&provider, effective_key.as_deref(), effective_gw_tok.as_deref()).await
    };

    if !check.ok {
        return Ok(check);
    }

    if let Some(k) = new_key {
        set_provider_api_key(&id, &k).map_err(|e| e.to_string())?;
    }
    if let Some(t) = new_gw_tok {
        set_provider_gateway_token(&id, &t).map_err(|e| e.to_string())?;
    }
    if provider.model.trim().is_empty() {
        if let Some(first) = provider
            .models
            .iter()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            .map(String::from)
            .or_else(|| check.models.first().cloned())
        {
            provider.model = first;
        }
    }
    // Keep `models` list normalized & deduplicated and ensure `model` is included if non-empty.
    let mut norm_models: Vec<String> = Vec::new();
    for m in &provider.models {
        let t = m.trim();
        if !t.is_empty() && !norm_models.iter().any(|x| x == t) {
            norm_models.push(t.to_string());
        }
    }
    let primary = provider.model.trim();
    if !primary.is_empty() && !norm_models.iter().any(|x| x == primary) {
        norm_models.insert(0, primary.to_string());
    }
    provider.models = norm_models;

    // Normalize STT models list (and seed default STT model when adding an STT-capable provider).
    let mut norm_stt: Vec<String> = Vec::new();
    for m in &provider.stt_models {
        let t = m.trim();
        if !t.is_empty() && !norm_stt.iter().any(|x| x == t) {
            norm_stt.push(t.to_string());
        }
    }
    if norm_stt.is_empty() && provider.preset.supports_stt() {
        let def = provider.preset.default_stt_model();
        if !def.is_empty() {
            norm_stt.push(def.to_string());
        }
    }
    provider.stt_models = norm_stt;

    let is_groq = id == "groq";
    if is_groq {
        cfg.byok.groq.enabled = provider.enabled;
        if !provider.model.trim().is_empty() {
            cfg.byok.groq.llm_model = provider.model.clone();
        }
        if let Some(first_stt) = provider.stt_models.first() {
            cfg.byok.groq.stt_model = first_stt.clone();
        }
    }
    if cfg.stt.provider == id {
        if let Some(active_stt) = cfg.stt.model.as_deref() {
            if !provider.stt_models.is_empty() && !provider.stt_models.iter().any(|x| x == active_stt) {
                cfg.stt.model = provider.stt_models.first().cloned();
            }
        }
    }
    // If this provider is currently active and its selected `llm.model` was deleted, update to effective_model.
    if cfg.llm.provider == id {
        if let Some(active_m) = cfg.llm.model.as_deref() {
            if !provider.models.is_empty() && !provider.models.iter().any(|x| x == active_m) {
                cfg.llm.model = provider.models.first().cloned();
            }
        }
    }
    cfg.providers.insert(id, provider);
    cfg.save(&root.join("config.toml"))
        .map_err(|e| e.to_string())?;
    notify_reload().await;
    Ok(check)
}

#[tauri::command]
async fn test_provider(id: String) -> Result<ProviderCheckResult, String> {
    let cfg = load_cfg(&config_root())?;
    let provider = cfg
        .effective_provider(&id)
        .ok_or_else(|| format!("Provider '{id}' not found"))?;
    let api_key = get_provider_api_key(&id).ok().flatten();
    let gw_tok = get_provider_gateway_token(&id).ok().flatten();
    Ok(check_provider(&provider, api_key.as_deref(), gw_tok.as_deref()).await)
}

#[tauri::command]
async fn remove_provider(id: String) -> Result<(), String> {
    let _ = delete_provider_api_key(&id);
    let _ = delete_provider_gateway_token(&id);
    let root = config_root();
    if let Ok(mut cfg) = load_cfg(&root) {
        cfg.providers.remove(&id);
        if id == "groq" {
            cfg.byok.groq.enabled = false;
            if cfg.stt.provider == "groq" {
                cfg.stt.provider = "local".to_string();
            }
        }
        if cfg.stt.provider == id {
            cfg.stt.provider = "local".to_string();
            cfg.stt.model = None;
        }
        if cfg.llm.provider == id {
            cfg.llm.provider = "none".to_string();
            cfg.llm.model = None;
        }
        let _ = cfg.save(&root.join("config.toml"));
        notify_reload().await;
    }
    Ok(())
}

#[derive(Serialize)]
struct GroqKeyInfo {
    key_saved: bool,
    key_end: Option<String>,
}

#[tauri::command]
fn get_groq_key_info() -> GroqKeyInfo {
    match get_groq_api_key() {
        Ok(Some(k)) => {
            let tail: String = k
                .chars()
                .rev()
                .take(4)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            GroqKeyInfo {
                key_saved: true,
                key_end: Some(tail),
            }
        }
        _ => GroqKeyInfo {
            key_saved: false,
            key_end: None,
        },
    }
}

#[tauri::command]
async fn save_groq_key(key: String) -> Result<String, String> {
    let root = config_root();
    let cfg = load_cfg(&root)?;
    if !verify_groq_key(&key, &cfg.byok.groq.base_url).await {
        return Ok("rejected".to_string());
    }
    set_groq_api_key(&key).map_err(|e| e.to_string())?;
    let mut cfg = cfg;
    cfg.byok.groq.enabled = true;
    cfg.save(&root.join("config.toml"))
        .map_err(|e| e.to_string())?;
    notify_reload().await;
    Ok("ok".to_string())
}

#[tauri::command]
async fn forget_groq_key() -> Result<(), String> {
    delete_groq_api_key().map_err(|e| e.to_string())?;
    let root = config_root();
    if let Ok(mut cfg) = load_cfg(&root) {
        cfg.byok.groq.enabled = false;
        if cfg.stt.provider == "groq" {
            cfg.stt.provider = "local".to_string();
        }
        if cfg.llm.provider == "groq" {
            cfg.llm.provider = "none".to_string();
        }
        let _ = cfg.save(&root.join("config.toml"));
        notify_reload().await;
    }
    Ok(())
}

#[tauri::command]
async fn start_vaak() -> Result<(), String> {
    // Guard against duplicate launches: if vaak already holds its instance lock (even while
    // sidecars are still warming up) or responds over IPC, do NOT spawn a second instance.
    if sys::is_daemon_mutex_held() || ipc_call(IpcRequest::GetStatus).await.is_ok() {
        return Ok(());
    }

    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let daemon = exe
        .parent()
        .map(|d| d.join(sys::DAEMON_BIN))
        .unwrap_or_else(|| PathBuf::from(sys::DAEMON_BIN));

    let log_dir = config_root().join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let log_path = log_dir.join("daemon.log");

    let mut cmd = Command::new(&daemon);
    cmd.arg("run");
    if let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    {
        if let Ok(err_file) = file.try_clone() {
            cmd.stdout(std::process::Stdio::from(file));
            cmd.stderr(std::process::Stdio::from(err_file));
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW (0x08000000): run daemon silently in the background with no console popup.
        cmd.creation_flags(0x0800_0000);
    }

    cmd.spawn()
        .map_err(|e| format!("failed to launch {}: {e}", daemon.display()))?;
    Ok(())
}

#[tauri::command]
async fn stop_vaak() -> Result<(), String> {
    let _ = ipc_call(IpcRequest::Quit).await;
    Ok(())
}

#[tauri::command]
async fn replay_dictation(id: String) -> Result<(), String> {
    // A replay transcribes the audio again and may run the mode's clean-up LLM. With the models
    // unloaded, the daemon waits up to 30 s for the speech engine (llama-server starts then too)
    // and up to 45 s more for llama-server, so 90 s covers both waits plus a normal transcription
    // and clean-up. If it still runs out, the daemon finishes anyway and its pill says so.
    match ipc_call_with_timeout(
        IpcRequest::Replay { id },
        std::time::Duration::from_secs(90),
    )
    .await?
    {
        IpcMessage::Ok => Ok(()),
        IpcMessage::Error { message } => Err(message),
        _ => Ok(()),
    }
}

#[tauri::command]
async fn paste_again(id: String) -> Result<(), String> {
    match ipc_call(IpcRequest::PasteAgain { id }).await? {
        IpcMessage::Ok => Ok(()),
        IpcMessage::Error { message } => Err(message),
        _ => Ok(()),
    }
}

#[derive(Serialize)]
struct SpeechModelEntry {
    id: String,
    name: String,
    engine: String,
    file: String,
    size_mb: u64,
    ready: bool,
    note: String,
    catalog: bool,
}

fn models_dir_for(root: &Path, cfg: &VaakConfig) -> PathBuf {
    let configured = root.join(&cfg.stt.local_model);
    configured
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.join("models"))
}

/// Curated local STT models (Whisper + ONNX) plus any drop-in Whisper/IndicWhisper files in models/.
#[tauri::command]
fn list_speech_models() -> Vec<SpeechModelEntry> {
    let root = config_root();
    let Ok(cfg) = load_cfg(&root) else {
        return Vec::new();
    };
    let dir = models_dir_for(&root, &cfg);
    let mut out: Vec<SpeechModelEntry> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    // 1. Curated catalog (Whisper + NVIDIA Parakeet v3 + AI4Bharat IndicConformer 600M + SenseVoice Small)
    for entry in LOCAL_STT_CATALOG {
        let target_path = dir.join(entry.target);
        let ready = is_local_stt_model_ready(&target_path, entry.engine);
        let actual_mb = if ready {
            path_size_mb(&target_path).max(1)
        } else {
            entry.size_mb
        };
        seen.insert(entry.target.to_ascii_lowercase());
        out.push(SpeechModelEntry {
            id: entry.id.to_string(),
            name: entry.name.to_string(),
            engine: entry.engine.as_str().to_string(),
            file: entry.target.to_string(),
            size_mb: actual_mb,
            ready,
            note: entry.note.to_string(),
            catalog: true,
        });
    }

    // 2. User-dropped Whisper / IndicWhisper (.bin / .gguf) files not in the catalog
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut custom: Vec<SpeechModelEntry> = entries
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let file = e.file_name().to_string_lossy().into_owned();
                let lower = file.to_ascii_lowercase();
                if seen.contains(&lower) {
                    return None;
                }
                let whisper = (lower.starts_with("ggml-")
                    && lower.ends_with(".bin")
                    && !lower.contains("silero"))
                    || (lower.contains("whisper")
                        && (lower.ends_with(".bin") || lower.ends_with(".gguf")));
                if !whisper {
                    return None;
                }
                let size_mb = e.metadata().ok()?.len() / 1_000_000;
                Some(SpeechModelEntry {
                    id: file.clone(),
                    name: String::new(),
                    engine: LocalSttEngine::Whisper.as_str().to_string(),
                    file,
                    size_mb,
                    ready: size_mb > 0,
                    note: String::new(),
                    catalog: false,
                })
            })
            .collect();
        custom.sort_by(|a, b| b.size_mb.cmp(&a.size_mb));
        out.extend(custom);
    }

    out
}

#[tauri::command]
fn onnx_runtime_available() -> bool {
    let root = config_root();
    let cfg = load_cfg(&root).ok();
    let onnx_bin = cfg
        .map(|c| c.stt.onnx_bin)
        .unwrap_or_else(|| PathBuf::from(sys::ONNX_DEFAULT_REL));
    resolve_onnx_bin(&root, &onnx_bin).is_some()
}

#[derive(Clone, Serialize)]
struct ModelDownloadEvent {
    id: String,
    state: String,
    pct: u8,
    done_mb: u64,
    total_mb: u64,
    stage: Option<String>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct GhRelease {
    #[serde(default)]
    assets: Vec<GhAsset>,
}

fn parse_cuda_tuple(raw: &str) -> Option<(u32, u32)> {
    let mut parts = raw.split('.');
    let maj: u32 = parts.next()?.parse().ok()?;
    let min: u32 = parts.next().unwrap_or("0").parse().ok()?;
    Some((maj, min))
}

fn extract_cuda_between<'a>(name: &'a str, prefix: &str, suffix: &str) -> Option<(u32, u32, &'a str)> {
    let start = name.find(prefix)? + prefix.len();
    let rest = &name[start..];
    let end = rest.find(suffix)?;
    let raw = &rest[..end];
    if raw.is_empty() || !raw.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let (maj, min) = parse_cuda_tuple(raw)?;
    Some((maj, min, raw))
}

async fn download_and_extract_zip(
    client: &reqwest::Client,
    url: &str,
    dest_dir: &Path,
) -> Result<(), String> {
    tokio::fs::create_dir_all(dest_dir)
        .await
        .map_err(|e| format!("failed creating {}: {e}", dest_dir.display()))?;
    let tmp_zip = env::temp_dir().join(format!(
        "vaak-sidecar-{}.zip",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));

    let mut resp = client
        .get(url)
        .header("User-Agent", "vaak-setup")
        .send()
        .await
        .map_err(|e| format!("network error fetching sidecar: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("sidecar download failed ({})", resp.status()));
    }
    let mut out = tokio::fs::File::create(&tmp_zip)
        .await
        .map_err(|e| format!("failed creating temp zip: {e}"))?;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("sidecar stream error: {e}"))?
    {
        out.write_all(&chunk)
            .await
            .map_err(|e| format!("sidecar disk write error: {e}"))?;
    }
    out.flush().await.map_err(|e| e.to_string())?;
    drop(out);

    let dest_owned = dest_dir.to_path_buf();
    let zip_owned = tmp_zip.clone();
    let extract_res = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let f = std::fs::File::open(&zip_owned)
            .map_err(|e| format!("failed opening sidecar zip: {e}"))?;
        let mut archive = zip::ZipArchive::new(f)
            .map_err(|e| format!("invalid sidecar zip archive: {e}"))?;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
            let Some(rel) = entry.enclosed_name() else {
                continue;
            };
            let out_path = dest_owned.join(rel);
            if entry.is_dir() {
                std::fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
            } else {
                if let Some(parent) = out_path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let mut outfile = std::fs::File::create(&out_path)
                    .map_err(|e| format!("failed writing {}: {e}", out_path.display()))?;
                std::io::copy(&mut entry, &mut outfile)
                    .map_err(|e| format!("failed extracting {}: {e}", out_path.display()))?;
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("extract worker failed: {e}"))?;
    let _ = tokio::fs::remove_file(&tmp_zip).await;
    extract_res
}

async fn ensure_whisper_server(
    app: &AppHandle,
    id: &str,
    total_mb: u64,
    root: &Path,
    cfg: &mut VaakConfig,
    client: &reqwest::Client,
) -> Result<(), String> {
    if resolve_whisper_bin(root, &cfg.stt.local_bin).is_some() {
        return Ok(());
    }
    let _ = app.emit(
        "vaak:model-download",
        ModelDownloadEvent {
            id: id.to_string(),
            state: "downloading".to_string(),
            pct: 0,
            done_mb: 0,
            total_mb,
            stage: Some("Downloading Whisper engine…".to_string()),
            error: None,
        },
    );
    let max_cuda = detect_nvidia_cuda_version();
    let rels: Vec<GhRelease> = client
        .get("https://api.github.com/repos/ggml-org/whisper.cpp/releases?per_page=10")
        .header("User-Agent", "vaak-setup")
        .send()
        .await
        .map_err(|e| format!("could not check whisper.cpp releases: {e}"))?
        .json()
        .await
        .map_err(|e| format!("invalid whisper.cpp release metadata: {e}"))?;

    let mut chosen_url: Option<String> = None;
    for rel in &rels {
        if rel.assets.is_empty() {
            continue;
        }
        if let Some(max_c) = max_cuda {
            let best_cuda = rel
                .assets
                .iter()
                .filter_map(|a| {
                    let (maj, min, _) =
                        extract_cuda_between(&a.name, "whisper-bin-win-cuda-", "-x64.zip")?;
                    ((maj, min) <= max_c).then_some(((maj, min), a))
                })
                .max_by_key(|(v, _)| *v);
            if let Some((_, asset)) = best_cuda {
                chosen_url = Some(asset.browser_download_url.clone());
                break;
            }
        }
        if let Some(cpu) = rel.assets.iter().find(|a| a.name == "whisper-bin-x64.zip") {
            chosen_url = Some(cpu.browser_download_url.clone());
            break;
        }
    }
    let url = chosen_url
        .ok_or_else(|| "No compatible whisper.cpp Windows x64 release found.".to_string())?;
    let whisper_dir = root.join("bin/whisper");
    download_and_extract_zip(client, &url, &whisper_dir).await?;
    if let Some(found) = resolve_whisper_bin(root, &cfg.stt.local_bin) {
        if let Ok(rel_path) = found.strip_prefix(root) {
            let rel = rel_path.to_path_buf();
            cfg.stt.local_bin = rel.clone();
            let mut fresh = load_cfg(root).unwrap_or_else(|_| cfg.clone());
            fresh.stt.local_bin = rel;
            let _ = fresh.save(&root.join("config.toml"));
        }
    }
    Ok(())
}

fn llama_runtime_complete(bin_path: &Path, llama_dir: &Path) -> bool {
    if !bin_path.starts_with(llama_dir) {
        return true;
    }
    if llama_dir.join(".install-in-progress").exists() {
        return false;
    }
    if llama_dir.join(".install-complete").is_file() {
        return true;
    }
    let Some(dir) = bin_path.parent() else {
        return false;
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut has_ggml_cuda = false;
    let mut has_cudart = false;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name == "ggml-cuda.dll" {
            has_ggml_cuda = true;
        } else if name.starts_with("cudart64_") && name.ends_with(".dll") {
            has_cudart = true;
        }
    }
    !has_ggml_cuda || has_cudart
}

async fn ensure_llama_server(
    app: &AppHandle,
    root: &Path,
    cfg: &mut VaakConfig,
    client: &reqwest::Client,
) -> Result<(), String> {
    let llama_dir = root.join("bin/llama");
    if let Some(bin) = resolve_llama_bin(root, &cfg.llm.local_bin) {
        if llama_runtime_complete(&bin, &llama_dir) {
            return Ok(());
        }
    }
    let _ = app.emit(
        "vaak:model-download",
        ModelDownloadEvent {
            id: "qwen3-1.7b".to_string(),
            state: "downloading".to_string(),
            pct: 0,
            done_mb: 0,
            total_mb: LOCAL_LLM_MODEL_SIZE_MB,
            stage: Some("Downloading AI engine…".to_string()),
            error: None,
        },
    );
    let max_cuda = detect_nvidia_cuda_version();
    let rels: Vec<GhRelease> = client
        .get("https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=10")
        .header("User-Agent", "vaak-setup")
        .send()
        .await
        .map_err(|e| format!("could not check llama.cpp releases: {e}"))?
        .json()
        .await
        .map_err(|e| format!("invalid llama.cpp release metadata: {e}"))?;

    let mut urls: Vec<String> = Vec::new();
    #[cfg(windows)]
    for rel in &rels {
        if rel.assets.is_empty() {
            continue;
        }
        if let Some(max_c) = max_cuda {
            let best_cuda = rel
                .assets
                .iter()
                .filter(|a| a.name.starts_with("llama-") && a.name.ends_with("-x64.zip"))
                .filter_map(|a| {
                    let (maj, min, raw) =
                        extract_cuda_between(&a.name, "-bin-win-cuda-", "-x64.zip")?;
                    ((maj, min) <= max_c).then_some(((maj, min), raw, a))
                })
                .max_by_key(|(v, _, _)| *v);
            if let Some((_, raw_ver, asset)) = best_cuda {
                urls.push(asset.browser_download_url.clone());
                let cudart_name = format!("cudart-llama-bin-win-cuda-{raw_ver}-x64.zip");
                if let Some(rt) = rel.assets.iter().find(|a| a.name == cudart_name) {
                    urls.push(rt.browser_download_url.clone());
                }
                break;
            }
        }
        if let Some(vulkan) = rel
            .assets
            .iter()
            .find(|a| a.name.starts_with("llama-") && a.name.ends_with("-bin-win-vulkan-x64.zip"))
        {
            urls.push(vulkan.browser_download_url.clone());
            break;
        }
        if let Some(cpu) = rel
            .assets
            .iter()
            .find(|a| a.name.starts_with("llama-") && a.name.ends_with("-bin-win-cpu-x64.zip"))
        {
            urls.push(cpu.browser_download_url.clone());
            break;
        }
    }
    #[cfg(target_os = "linux")]
    {
        let _ = max_cuda;
        for rel in &rels {
            if rel.assets.is_empty() {
                continue;
            }
            if let Some(vulkan) = rel.assets.iter().find(|a| {
                a.name.starts_with("llama-")
                    && (a.name.ends_with("-bin-ubuntu-vulkan-x64.tar.gz")
                        || a.name.ends_with("-bin-ubuntu-vulkan-x64.zip"))
            }) {
                urls.push(vulkan.browser_download_url.clone());
                break;
            }
            if let Some(cpu) = rel.assets.iter().find(|a| {
                a.name.starts_with("llama-")
                    && (a.name.ends_with("-bin-ubuntu-x64.tar.gz")
                        || a.name.ends_with("-bin-ubuntu-x64.zip"))
            }) {
                urls.push(cpu.browser_download_url.clone());
                break;
            }
        }
    }
    if urls.is_empty() {
        return Err("No compatible llama.cpp release found for this platform.".to_string());
    }
    std::fs::create_dir_all(&llama_dir)
        .map_err(|e| format!("failed creating AI engine folder: {e}"))?;
    let marker = llama_dir.join(".install-complete");
    let in_progress = llama_dir.join(".install-in-progress");
    let _ = std::fs::remove_file(&marker);
    let _ = std::fs::write(&in_progress, b"1\n");
    for url in &urls {
        #[cfg(target_os = "linux")]
        if url.ends_with(".tar.gz") || url.ends_with(".tgz") {
            download_and_extract_tar_gz(client, url, &llama_dir).await?;
            continue;
        }
        download_and_extract_zip(client, url, &llama_dir).await?;
    }
    let _ = std::fs::remove_file(&in_progress);
    let _ = std::fs::write(&marker, b"ok\n");
    if let Some(found) = resolve_llama_bin(root, &cfg.llm.local_bin) {
        if let Ok(rel_path) = found.strip_prefix(root) {
            let rel = rel_path.to_path_buf();
            cfg.llm.local_bin = rel.clone();
            let mut fresh = load_cfg(root).unwrap_or_else(|_| cfg.clone());
            fresh.llm.local_bin = rel;
            let _ = fresh.save(&root.join("config.toml"));
        }
    }
    Ok(())
}

#[tauri::command]
async fn download_speech_model(app: AppHandle, id: String) -> Result<(), String> {
    let entry = find_local_stt_catalog(&id)
        .ok_or_else(|| format!("Unknown speech model '{id}'"))?;
    let root = config_root();
    let mut cfg = load_cfg(&root)?;
    let dir = models_dir_for(&root, &cfg);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("failed creating models folder: {e}"))?;

    let target_dir = if entry.engine.is_onnx() {
        let d = dir.join(entry.target);
        tokio::fs::create_dir_all(&d)
            .await
            .map_err(|e| format!("failed creating model folder: {e}"))?;
        d
    } else {
        dir.clone()
    };

    let estimated_total_bytes = entry.size_mb.max(1) * 1_000_000;
    let _ = app.emit(
        "vaak:model-download",
        ModelDownloadEvent {
            id: id.clone(),
            state: "downloading".to_string(),
            pct: 0,
            done_mb: 0,
            total_mb: entry.size_mb,
            stage: None,
            error: None,
        },
    );

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60 * 30))
        .build()
        .map_err(|e| e.to_string())?;

    if entry.engine == LocalSttEngine::Whisper {
        if let Err(msg) =
            ensure_whisper_server(&app, &id, entry.size_mb, &root, &mut cfg, &client).await
        {
            let _ = app.emit(
                "vaak:model-download",
                ModelDownloadEvent {
                    id: id.clone(),
                    state: "error".to_string(),
                    pct: 0,
                    done_mb: 0,
                    total_mb: entry.size_mb,
                    stage: None,
                    error: Some(msg.clone()),
                },
            );
            return Err(msg);
        }
    }

    let mut total_done: u64 = 0;
    let mut last_emit = std::time::Instant::now();

    for spec in entry.files {
        let dest = target_dir.join(spec.filename);
        if dest.is_file() {
            if let Ok(meta) = std::fs::metadata(&dest) {
                if meta.len() > 0 {
                    total_done = total_done.saturating_add(meta.len());
                    continue;
                }
            }
        }

        let part = target_dir.join(format!("{}.part", spec.filename));
        let resp = match client.get(spec.url).send().await {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                let msg = format!("Download failed ({}) for {}", r.status(), spec.filename);
                let _ = app.emit(
                    "vaak:model-download",
                    ModelDownloadEvent {
                        id: id.clone(),
                        state: "error".to_string(),
                        pct: 0,
                        done_mb: total_done / 1_000_000,
                        total_mb: entry.size_mb,
                        stage: None,
                        error: Some(msg.clone()),
                    },
                );
                return Err(msg);
            }
            Err(e) => {
                let msg = format!("Network error downloading {}: {e}", spec.filename);
                let _ = app.emit(
                    "vaak:model-download",
                    ModelDownloadEvent {
                        id: id.clone(),
                        state: "error".to_string(),
                        pct: 0,
                        done_mb: total_done / 1_000_000,
                        total_mb: entry.size_mb,
                        stage: None,
                        error: Some(msg.clone()),
                    },
                );
                return Err(msg);
            }
        };

        let mut resp = resp;
        let mut file = tokio::fs::File::create(&part)
            .await
            .map_err(|e| format!("failed creating {}: {e}", part.display()))?;

        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("stream error on {}: {e}", spec.filename))?
        {
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("disk write error on {}: {e}", spec.filename))?;
            total_done = total_done.saturating_add(chunk.len() as u64);

            if last_emit.elapsed() >= std::time::Duration::from_millis(160) {
                last_emit = std::time::Instant::now();
                let pct = ((total_done.saturating_mul(100)) / estimated_total_bytes).min(99) as u8;
                let _ = app.emit(
                    "vaak:model-download",
                    ModelDownloadEvent {
                        id: id.clone(),
                        state: "downloading".to_string(),
                        pct,
                        done_mb: total_done / 1_000_000,
                        total_mb: entry.size_mb,
                        stage: None,
                        error: None,
                    },
                );
            }
        }
        file.flush().await.map_err(|e| e.to_string())?;
        drop(file);
        tokio::fs::rename(&part, &dest)
            .await
            .map_err(|e| format!("failed finalizing {}: {e}", dest.display()))?;
    }

    let _ = app.emit(
        "vaak:model-download",
        ModelDownloadEvent {
            id: id.clone(),
            state: "ready".to_string(),
            pct: 100,
            done_mb: entry.size_mb,
            total_mb: entry.size_mb,
            stage: None,
            error: None,
        },
    );
    notify_reload().await;
    Ok(())
}

#[tauri::command]
async fn download_cleanup_model(app: AppHandle) -> Result<(), String> {
    let id = "qwen3-1.7b".to_string();
    let root = config_root();
    let mut cfg = load_cfg(&root)?;
    let models_dir = root.join("models");
    tokio::fs::create_dir_all(&models_dir)
        .await
        .map_err(|e| format!("failed creating models folder: {e}"))?;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60 * 30))
        .build()
        .map_err(|e| e.to_string())?;

    if let Err(msg) = ensure_llama_server(&app, &root, &mut cfg, &client).await {
        let _ = app.emit(
            "vaak:model-download",
            ModelDownloadEvent {
                id: id.clone(),
                state: "error".to_string(),
                pct: 0,
                done_mb: 0,
                total_mb: LOCAL_LLM_MODEL_SIZE_MB,
                stage: None,
                error: Some(msg.clone()),
            },
        );
        return Err(msg);
    }

    let dest = root.join(&cfg.llm.local_model);
    let dest = if dest
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::is_empty)
        .unwrap_or(true)
    {
        models_dir.join(LOCAL_LLM_MODEL_FILE)
    } else {
        dest
    };
    if let Some(parent) = dest.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }

    if !dest.is_file() {
        let part = dest.with_extension("gguf.part");
        let estimated = LOCAL_LLM_MODEL_SIZE_MB * 1_000_000;
        let _ = app.emit(
            "vaak:model-download",
            ModelDownloadEvent {
                id: id.clone(),
                state: "downloading".to_string(),
                pct: 0,
                done_mb: 0,
                total_mb: LOCAL_LLM_MODEL_SIZE_MB,
                stage: None,
                error: None,
            },
        );

        let mut resp = match client.get(LOCAL_LLM_MODEL_URL).send().await {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                let msg = format!("Download failed ({}) for Qwen3 1.7B", r.status());
                let _ = app.emit(
                    "vaak:model-download",
                    ModelDownloadEvent {
                        id: id.clone(),
                        state: "error".to_string(),
                        pct: 0,
                        done_mb: 0,
                        total_mb: LOCAL_LLM_MODEL_SIZE_MB,
                        stage: None,
                        error: Some(msg.clone()),
                    },
                );
                return Err(msg);
            }
            Err(e) => {
                let msg = format!("Network error downloading Qwen3 1.7B: {e}");
                let _ = app.emit(
                    "vaak:model-download",
                    ModelDownloadEvent {
                        id: id.clone(),
                        state: "error".to_string(),
                        pct: 0,
                        done_mb: 0,
                        total_mb: LOCAL_LLM_MODEL_SIZE_MB,
                        stage: None,
                        error: Some(msg.clone()),
                    },
                );
                return Err(msg);
            }
        };

        let mut file = tokio::fs::File::create(&part)
            .await
            .map_err(|e| format!("failed creating {}: {e}", part.display()))?;
        let mut done: u64 = 0;
        let mut last_emit = std::time::Instant::now();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("stream error on Qwen3 1.7B: {e}"))?
        {
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("disk write error on Qwen3 1.7B: {e}"))?;
            done = done.saturating_add(chunk.len() as u64);
            if last_emit.elapsed() >= std::time::Duration::from_millis(160) {
                last_emit = std::time::Instant::now();
                let pct = ((done.saturating_mul(100)) / estimated).min(99) as u8;
                let _ = app.emit(
                    "vaak:model-download",
                    ModelDownloadEvent {
                        id: id.clone(),
                        state: "downloading".to_string(),
                        pct,
                        done_mb: done / 1_000_000,
                        total_mb: LOCAL_LLM_MODEL_SIZE_MB,
                        stage: None,
                        error: None,
                    },
                );
            }
        }
        file.flush().await.map_err(|e| e.to_string())?;
        drop(file);
        tokio::fs::rename(&part, &dest)
            .await
            .map_err(|e| format!("failed finalizing {}: {e}", dest.display()))?;
    }

    let _ = app.emit(
        "vaak:model-download",
        ModelDownloadEvent {
            id,
            state: "ready".to_string(),
            pct: 100,
            done_mb: LOCAL_LLM_MODEL_SIZE_MB,
            total_mb: LOCAL_LLM_MODEL_SIZE_MB,
            stage: None,
            error: None,
        },
    );
    Ok(())
}

#[tauri::command]
async fn delete_cleanup_model() -> Result<(), String> {
    let root = config_root();
    let mut cfg = load_cfg(&root)?;
    let target = root.join(&cfg.llm.local_model);
    if cfg.llm.provider == "local" {
        let _ = ipc_call(IpcRequest::StopLlm).await;
        cfg.llm.provider = "none".to_string();
        let _ = cfg.save(&root.join("config.toml"));
    }
    let mut last_err: Option<String> = None;
    for attempt in 0..5 {
        let res = if target.is_file() {
            tokio::fs::remove_file(&target).await
        } else {
            Ok(())
        };
        match res {
            Ok(()) => {
                last_err = None;
                break;
            }
            Err(e) => {
                last_err = Some(format!("failed deleting {}: {e}", target.display()));
                if attempt < 4 {
                    tokio::time::sleep(std::time::Duration::from_millis(180)).await;
                }
            }
        }
    }
    if let Some(err) = last_err {
        return Err(err);
    }
    notify_reload().await;
    Ok(())
}

#[cfg(target_os = "linux")]
fn linux_autostart_file() -> PathBuf {
    let base = env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var("HOME").ok().map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("autostart").join("vaak.desktop")
}

#[cfg(target_os = "linux")]
async fn download_and_extract_tar_gz(
    client: &reqwest::Client,
    url: &str,
    dest_dir: &Path,
) -> Result<(), String> {
    let resp = client
        .get(url)
        .header("User-Agent", "vaak-setup")
        .send()
        .await
        .map_err(|e| format!("download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("download returned HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| format!("read failed: {e}"))?;
    let dest = dest_dir.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        use flate2::read::GzDecoder;
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        let gz = GzDecoder::new(std::io::Cursor::new(bytes));
        let mut archive = tar::Archive::new(gz);
        for entry in archive.entries().map_err(|e| format!("invalid tar.gz: {e}"))? {
            let mut entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path().map_err(|e| e.to_string())?.into_owned();
            if path.is_absolute()
                || path
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                continue;
            }
            let out_path = dest.join(&path);
            if entry.header().entry_type().is_dir() {
                std::fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
                continue;
            }
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            entry.unpack(&out_path).map_err(|e| e.to_string())?;
            if let Ok(mode) = entry.header().mode() {
                let _ = std::fs::set_permissions(&out_path, std::fs::Permissions::from_mode(mode));
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(())
}

#[tauri::command]
fn get_autostart() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = Command::new("reg")
            .creation_flags(0x0800_0000)
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "vaak",
            ])
            .output();
        matches!(out, Ok(o) if o.status.success())
    }
    #[cfg(target_os = "linux")]
    {
        linux_autostart_file().is_file()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        false
    }
}

#[tauri::command]
fn set_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if enabled {
            let exe = env::current_exe().map_err(|e| e.to_string())?;
            let daemon = exe
                .parent()
                .map(|d| d.join("vaak.exe"))
                .unwrap_or_else(|| PathBuf::from("vaak.exe"));
            let val = format!("\"{}\" run", daemon.display());
            let out = Command::new("reg")
                .creation_flags(0x0800_0000)
                .args([
                    "add",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "vaak",
                    "/t",
                    "REG_SZ",
                    "/d",
                    &val,
                    "/f",
                ])
                .output()
                .map_err(|e| format!("failed setting Windows startup entry: {e}"))?;
            if !out.status.success() {
                return Err("Could not enable Windows startup entry.".to_string());
            }
        } else {
            let _ = Command::new("reg")
                .creation_flags(0x0800_0000)
                .args([
                    "delete",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "vaak",
                    "/f",
                ])
                .output();
        }
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        let desktop = linux_autostart_file();
        if enabled {
            if let Some(parent) = desktop.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("failed creating autostart dir: {e}"))?;
            }
            let exe = env::current_exe().map_err(|e| e.to_string())?;
            let daemon = exe
                .parent()
                .map(|d| d.join("vaak"))
                .unwrap_or_else(|| PathBuf::from("vaak"));
            let content = format!(
                "[Desktop Entry]\nType=Application\nName=vaak\nComment=Private, offline voice dictation\nExec=\"{}\" run\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
                daemon.display()
            );
            std::fs::write(&desktop, content)
                .map_err(|e| format!("failed writing autostart entry: {e}"))?;
        } else if desktop.exists() {
            let _ = std::fs::remove_file(&desktop);
        }
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = enabled;
        Ok(())
    }
}

#[tauri::command]
async fn delete_speech_model(id: String) -> Result<(), String> {
    if id.is_empty() || id.contains("..") || id.contains('/') || id.contains('\\') {
        return Err("Invalid model identifier".to_string());
    }
    let root = config_root();
    let mut cfg = load_cfg(&root)?;
    let dir = models_dir_for(&root, &cfg);
    let target_name = find_local_stt_catalog(&id)
        .map(|e| e.target)
        .unwrap_or(id.as_str());
    let target = dir.join(target_name);

    let active_name = cfg
        .stt
        .local_model
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let deleting_active = active_name.eq_ignore_ascii_case(target_name);

    // If the running speech sidecar may hold open file handles to this model, stop it first.
    if deleting_active && cfg.stt.provider == "local" {
        let _ = ipc_call(IpcRequest::StopSpeech).await;
    }

    let mut last_err: Option<String> = None;
    for attempt in 0..5 {
        let res = if target.is_dir() {
            tokio::fs::remove_dir_all(&target).await
        } else if target.is_file() {
            tokio::fs::remove_file(&target).await
        } else {
            Ok(())
        };
        match res {
            Ok(()) => {
                last_err = None;
                break;
            }
            Err(e) => {
                last_err = Some(format!("failed deleting {}: {e}", target.display()));
                if attempt < 4 {
                    tokio::time::sleep(std::time::Duration::from_millis(180)).await;
                }
            }
        }
    }
    if let Some(err) = last_err {
        return Err(err);
    }

    if deleting_active && cfg.stt.provider == "local" {
        // Fall back to another downloaded local model if one is available.
        let mut fallback: Option<(String, LocalSttEngine)> = None;
        for entry in LOCAL_STT_CATALOG {
            if entry.target.eq_ignore_ascii_case(target_name) {
                continue;
            }
            if is_local_stt_model_ready(&dir.join(entry.target), entry.engine) {
                fallback = Some((entry.target.to_string(), entry.engine));
                break;
            }
        }
        if let Some((next_target, next_engine)) = fallback {
            let parent = cfg
                .stt
                .local_model
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("models"));
            cfg.stt.local_model = parent.join(next_target);
            cfg.stt.local_engine = next_engine;
            let _ = cfg.save(&root.join("config.toml"));
        }
        notify_reload().await;
    }
    Ok(())
}

#[tauri::command]
async fn restart_speech() -> Result<(), String> {
    // The daemon waits up to 45 s for the speech engine to come up; the default 3 s reported
    // a failure for a restart that then succeeded (OI-03).
    match ipc_call_with_timeout(IpcRequest::RestartSpeech, std::time::Duration::from_secs(60))
        .await?
    {
        IpcMessage::Ok => Ok(()),
        IpcMessage::Error { message } => Err(message),
        _ => Ok(()),
    }
}

/// How long Settings waits for a Dictionary voice sample or test sentence. With the models
/// unloaded the daemon can need about 65 s: up to 6 s of recording, 30 s for the speech engine
/// to start and 30 s of transcription (OI-22).
const SAMPLE_IPC_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(75);

#[tauri::command]
async fn record_pronunciation_sample(duration_ms: u64) -> Result<String, String> {
    match ipc_call_with_timeout(
        IpcRequest::RecordSample { duration_ms },
        SAMPLE_IPC_TIMEOUT,
    )
    .await?
    {
        IpcMessage::SampleHeard { heard } => Ok(heard),
        IpcMessage::Error { message } => Err(message),
        _ => Err("unexpected daemon response".into()),
    }
}

#[derive(Serialize)]
struct DictionaryTestResult {
    raw: String,
    corrected: String,
}

#[tauri::command]
async fn test_dictionary_sentence(duration_ms: u64) -> Result<DictionaryTestResult, String> {
    match ipc_call_with_timeout(
        IpcRequest::TestDictionary { duration_ms },
        SAMPLE_IPC_TIMEOUT,
    )
    .await?
    {
        IpcMessage::DictionaryTest { raw, corrected } => Ok(DictionaryTestResult { raw, corrected }),
        IpcMessage::Error { message } => Err(message),
        _ => Err("unexpected daemon response".into()),
    }
}

#[derive(Serialize)]
struct AboutInfo {
    version: String,
    build: String,
    config_dir: String,
    log_dir: String,
}

#[tauri::command]
fn get_about() -> AboutInfo {
    let root = config_root();
    AboutInfo {
        version: updater::current_app_version(),
        build: "alpha".to_string(),
        config_dir: root.display().to_string(),
        log_dir: root.join("logs").display().to_string(),
    }
}

#[tauri::command]
fn open_folder(path: String) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Folder path is empty.".to_string());
    }
    let root = config_root();
    let target = PathBuf::from(trimmed);

    // Ensure vaak's own config/logs directory exists before opening so Explorer lands inside it.
    if target == root || target == root.join("logs") || target.starts_with(&root) {
        let _ = std::fs::create_dir_all(&target);
    }
    if !target.exists() {
        return Err(format!("Folder does not exist: {}", target.display()));
    }

    #[cfg(windows)]
    {
        Command::new("explorer.exe")
            .arg(&target)
            .spawn()
            .map_err(|e| format!("Failed opening Explorer: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(&target)
            .spawn()
            .map_err(|e| format!("Failed opening file manager: {e}"))?;
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = target;
        Ok(())
    }
}

/// Opens one file of the packs folder in the app this PC uses for it. Takes the file's name,
/// as the pack report gives it, never a path: the folder is always vaak's own.
#[tauri::command]
fn open_pack_file(file: String) -> Result<(), String> {
    let target = pack_file_path(&config_root().join("plugins"), &file)?;
    #[cfg(windows)]
    {
        Command::new("explorer.exe")
            .arg(&target)
            .spawn()
            .map_err(|e| format!("Failed opening the file: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(&target)
            .spawn()
            .map_err(|e| format!("Failed opening the file: {e}"))?;
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = target;
        Ok(())
    }
}

/// The path of the pack file called `file` in `dir`. Only a bare `.toml` file name that is a
/// file there now is accepted, so nothing outside the folder is opened and nothing is made.
fn pack_file_path(dir: &Path, file: &str) -> Result<PathBuf, String> {
    let bare = Path::new(file).file_name().and_then(|n| n.to_str()) == Some(file)
        && !file.contains(['/', '\\', ':']);
    let is_toml = Path::new(file)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("toml"));
    if !bare || !is_toml {
        return Err(format!("Not the name of a pack file: {file}"));
    }
    let target = dir.join(file);
    if !target.is_file() {
        return Err(format!("{file} is no longer in the packs folder."));
    }
    Ok(target)
}

#[tauri::command]
fn play_sound_preview() {
    #[cfg(any(windows, target_os = "linux"))]
    sys::play_sound(sys::SoundCue::Start);
}

#[derive(Serialize)]
struct CheckRow {
    id: String,
    label: String,
    state: String,
    detail: String,
}

#[tauri::command]
async fn get_checks() -> Vec<CheckRow> {
    let root = config_root();
    let mut rows = Vec::new();

    match load_cfg(&root) {
        Ok(cfg) => {
            rows.push(CheckRow {
                id: "config".into(),
                label: "Configuration".into(),
                state: "pass".into(),
                detail: format!("Loaded {}", root.join("config.toml").display()),
            });
            let engine = cfg.stt.effective_local_engine();
            let bin_ok = if engine.is_onnx() {
                resolve_onnx_bin(&root, &cfg.stt.onnx_bin).is_some()
            } else {
                resolve_whisper_bin(&root, &cfg.stt.local_bin).is_some()
            };
            rows.push(CheckRow {
                id: "sidecars".into(),
                label: "Speech engine binary".into(),
                state: if bin_ok { "pass" } else { "fail" }.into(),
                detail: if bin_ok {
                    if engine.is_onnx() {
                        "ONNX speech runtime ready".into()
                    } else {
                        "whisper-server ready".into()
                    }
                } else {
                    "Speech runtime missing (download a speech model in Models)".into()
                },
            });
            let stt_ok = is_local_stt_model_ready(&root.join(&cfg.stt.local_model), engine);
            rows.push(CheckRow {
                id: "models".into(),
                label: "Speech model".into(),
                state: if stt_ok { "pass" } else { "fail" }.into(),
                detail: if stt_ok {
                    format!("{} ready", cfg.stt.local_model.display())
                } else {
                    "Missing speech model (download one in Models)".into()
                },
            });
        }
        Err(e) => {
            rows.push(CheckRow {
                id: "config".into(),
                label: "Configuration".into(),
                state: "fail".into(),
                detail: e,
            });
        }
    }

    let status = get_status().await.ok();
    rows.push(CheckRow {
        id: "speech".into(),
        label: "vaak daemon".into(),
        state: if status.as_ref().is_some_and(|s| s.running) {
            "pass"
        } else {
            "warn"
        }
        .into(),
        detail: if status.as_ref().is_some_and(|s| s.running) {
            #[cfg(windows)]
            {
                "Connected over named pipe".into()
            }
            #[cfg(not(windows))]
            {
                "Connected over Unix socket".into()
            }
        } else {
            "Not running — start vaak to dictate".into()
        },
    });

    rows.push(CheckRow {
        id: "wsl".into(),
        #[cfg(windows)]
        label: "WSL2 bridge".into(),
        #[cfg(not(windows))]
        label: "Terminal bridge".into(),
        state: if status.as_ref().is_some_and(|s| s.wsl == "connected") {
            "pass"
        } else {
            "warn"
        }
        .into(),
        detail: if status.as_ref().is_some_and(|s| s.wsl == "connected") {
            #[cfg(windows)]
            {
                "Connected to tmux / Neovim in WSL2".into()
            }
            #[cfg(not(windows))]
            {
                "Ready for tmux / Zellij / Neovim".into()
            }
        } else {
            #[cfg(windows)]
            {
                "Not connected (install /usr/local/bin/vaak-bridge in WSL2)".into()
            }
            #[cfg(not(windows))]
            {
                "Daemon not running".into()
            }
        },
    });

    rows
}

#[tauri::command]
async fn start_level_stream(app: AppHandle, state: State<'_, Arc<StreamState>>) -> Result<(), String> {
    let _ = stop_level_stream(state.clone()).await;
    #[cfg(windows)]
    {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::windows::named_pipe::ClientOptions;
        use vaak_core::ipc::PIPE_NAME;

        let handle = tokio::spawn(async move {
            loop {
                let pipe = match ClientOptions::new().open(PIPE_NAME) {
                    Ok(p) => p,
                    Err(_) => {
                        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                        continue;
                    }
                };
                let (read_half, mut write_half) = tokio::io::split(pipe);
                let Ok(mut req) = serde_json::to_string(&IpcRequest::SubscribeLevels) else {
                    return;
                };
                req.push('\n');
                if write_half.write_all(req.as_bytes()).await.is_err() {
                    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                    continue;
                }
                let _ = write_half.flush().await;
                let mut reader = BufReader::new(read_half);
                let mut line = String::new();
                while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
                    if let Ok(IpcMessage::Level { rms }) = serde_json::from_str(line.trim()) {
                        let _ = app.emit("vaak:level", (rms * 5.5).clamp(0.0, 1.0));
                    }
                    line.clear();
                }
                // Daemon exited or restarted; wait briefly and reconnect while subscribed.
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        });
        *state.level_abort.lock().await = Some(handle.abort_handle());
    }
    #[cfg(target_os = "linux")]
    {
        use tokio::io::{AsyncBufReadExt, BufReader};
        use tokio::net::UnixStream;
        use vaak_core::ipc::unix_socket_path;

        let handle = tokio::spawn(async move {
            let path = unix_socket_path();
            loop {
                let stream = match UnixStream::connect(&path).await {
                    Ok(s) => s,
                    Err(_) => {
                        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                        continue;
                    }
                };
                let (read_half, mut write_half) = tokio::io::split(stream);
                let Ok(mut req) = serde_json::to_string(&IpcRequest::SubscribeLevels) else {
                    return;
                };
                req.push('\n');
                if write_half.write_all(req.as_bytes()).await.is_err() {
                    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                    continue;
                }
                let _ = write_half.flush().await;
                let mut reader = BufReader::new(read_half);
                let mut line = String::new();
                while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
                    if let Ok(IpcMessage::Level { rms }) = serde_json::from_str(line.trim()) {
                        let _ = app.emit("vaak:level", (rms * 5.5).clamp(0.0, 1.0));
                    }
                    line.clear();
                }
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        });
        *state.level_abort.lock().await = Some(handle.abort_handle());
    }
    Ok(())
}

#[tauri::command]
async fn stop_level_stream(state: State<'_, Arc<StreamState>>) -> Result<(), String> {
    if let Some(h) = state.level_abort.lock().await.take() {
        h.abort();
    }
    Ok(())
}

#[tauri::command]
async fn start_key_stream(app: AppHandle, state: State<'_, Arc<StreamState>>) -> Result<(), String> {
    let _ = stop_key_stream(state.clone()).await;
    #[cfg(windows)]
    {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::windows::named_pipe::ClientOptions;
        use vaak_core::ipc::PIPE_NAME;

        let handle = tokio::spawn(async move {
            let Ok(pipe) = ClientOptions::new().open(PIPE_NAME) else {
                return;
            };
            let (read_half, mut write_half) = tokio::io::split(pipe);
            let Ok(mut req) = serde_json::to_string(&IpcRequest::SubscribeKeys) else {
                return;
            };
            req.push('\n');
            if write_half.write_all(req.as_bytes()).await.is_err() {
                return;
            }
            let _ = write_half.flush().await;
            let mut reader = BufReader::new(read_half);
            let mut line = String::new();
            while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
                if let Ok(IpcMessage::Key(k)) = serde_json::from_str(line.trim()) {
                    let _ = app.emit("vaak:key", k);
                }
                line.clear();
            }
        });
        *state.key_abort.lock().await = Some(handle.abort_handle());
    }
    #[cfg(target_os = "linux")]
    {
        use tokio::io::{AsyncBufReadExt, BufReader};
        use tokio::net::UnixStream;
        use vaak_core::ipc::unix_socket_path;

        let handle = tokio::spawn(async move {
            let Ok(stream) = UnixStream::connect(unix_socket_path()).await else {
                return;
            };
            let (read_half, mut write_half) = tokio::io::split(stream);
            let Ok(mut req) = serde_json::to_string(&IpcRequest::SubscribeKeys) else {
                return;
            };
            req.push('\n');
            if write_half.write_all(req.as_bytes()).await.is_err() {
                return;
            }
            let _ = write_half.flush().await;
            let mut reader = BufReader::new(read_half);
            let mut line = String::new();
            while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
                if let Ok(IpcMessage::Key(k)) = serde_json::from_str(line.trim()) {
                    let _ = app.emit("vaak:key", k);
                }
                line.clear();
            }
        });
        *state.key_abort.lock().await = Some(handle.abort_handle());
    }
    Ok(())
}

#[tauri::command]
async fn stop_key_stream(state: State<'_, Arc<StreamState>>) -> Result<(), String> {
    if let Some(h) = state.key_abort.lock().await.take() {
        h.abort();
    }
    Ok(())
}

#[tauri::command]
fn get_plugins() -> Result<Vec<PluginSpec>, String> {
    let root = config_root();
    ensure_default_plugins(&root);
    let reg = PluginRegistry::load_dir(&root.join("plugins")).map_err(|e| e.to_string())?;
    // Broken pack files are skipped so the rest still show; note them for `tauri dev`.
    for e in reg.load_errors() {
        eprintln!("[Plugin] skipped: {e}");
    }
    Ok(reg.plugins().to_vec())
}

/// The packs with, for each action, the way to say it that runs and what is left out; and
/// the files in the packs folder that could not be read as packs.
#[tauri::command]
fn get_pack_report() -> Result<PackReportNow, String> {
    let root = config_root();
    ensure_default_plugins(&root);
    let dir = root.join("plugins");
    // Before the read, so a file saved during it shows as a change next time.
    let revision = vaak_core::plugins::packs_fingerprint(&dir)
        .into_iter()
        .map(|(name, size, modified)| {
            let at = modified
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            format!("{name}:{size}:{at}")
        })
        .collect::<Vec<_>>()
        .join("|");
    let reg = PluginRegistry::load_dir(&dir).map_err(|e| e.to_string())?;
    Ok(PackReportNow {
        report: reg.report(),
        revision,
    })
}

/// The pack report, with a mark of the files it was read from. The report says how each
/// action is said and what is left out, not what its steps are; `revision` changes whenever a
/// pack file is saved, so the page knows to try its words again after an edit to a step.
#[derive(serde::Serialize)]
struct PackReportNow {
    #[serde(flatten)]
    report: vaak_core::plugins::PacksReport,
    revision: String,
}

fn try_voice_command_in(
    root: &Path,
    words: &str,
    window: &vaak_core::plugins::TryWindow,
) -> Result<vaak_core::plugins::TryOutcome, String> {
    let cfg = load_cfg(root)?;
    ensure_default_plugins(root);
    let reg = PluginRegistry::load_dir(&root.join("plugins")).map_err(|e| e.to_string())?;
    let dict_path = root.join("dictionary.toml");
    let dict = match DictionaryConfig::load(&dict_path) {
        Ok(d) => d,
        Err(e)
            if e.root_cause()
                .downcast_ref::<std::io::Error>()
                .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound) =>
        {
            DictionaryConfig::default()
        }
        Err(e) => return Err(e.to_string()),
    };
    let modes = load_modes(&root.join("modes")).unwrap_or_default();
    Ok(reg.try_words_with_tier0(words, window, &cfg, &dict, &modes))
}

/// What `words` would do in the described window on each key. A dry run: the packs, config,
/// dictionary and modes are read from disk as they are now, Tier 0 clean-up runs first
/// (deterministic only, no model), and nothing is sent to any window.
#[tauri::command]
fn try_voice_command(
    words: String,
    window: vaak_core::plugins::TryWindow,
) -> Result<vaak_core::plugins::TryOutcome, String> {
    try_voice_command_in(&config_root(), &words, &window)
}

#[tauri::command]
async fn set_plugin_enabled(id: String, enabled: bool) -> Result<(), String> {
    let root = config_root();
    ensure_default_plugins(&root);
    let plugins_dir = root.join("plugins");
    let reg = PluginRegistry::load_dir(&plugins_dir).map_err(|e| e.to_string())?;
    let mut spec = reg
        .plugins()
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .ok_or_else(|| {
            // The pack may be in a file that failed to load; say why.
            let mut msg = format!("plugin '{id}' not found");
            for e in reg.load_errors() {
                msg.push_str(&format!("\n{e}"));
            }
            msg
        })?;
    spec.enabled = enabled;
    save_plugin(&plugins_dir, &spec).map_err(|e| e.to_string())?;
    notify_reload().await;
    Ok(())
}

#[derive(Deserialize)]
struct ModeTierUnused(#[allow(dead_code)] ModelTier);

fn main() {
    let answer_mode = env::args().any(|a| a == "--answer");
    let mut builder = tauri::Builder::default();
    // One settings window: the tray's "Open Settings…" starts vaak-settings.exe each time, so a second copy hands over
    // to the running one, which comes to the front (restored if minimised) and the second copy exits. The plugin must be
    // registered first. The Explain popup (`--answer`) is its own window that may open beside settings, so it stays out.
    if !answer_mode {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
            }
        }));
    }
    builder
        .manage(Arc::new(StreamState::default()))
        .setup(move |app| {
            if answer_mode {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.hide();
                    let _ = win.set_title("vaak");
                    let _ = win.set_min_size(None::<tauri::LogicalSize<f64>>);
                    let _ = win.set_decorations(false);
                    let _ = win.set_resizable(false);
                    let _ = win.set_shadow(true);
                    let _ = win.set_always_on_top(true);
                    let _ = win.set_size(tauri::LogicalSize::new(500.0, 290.0));
                    let _ = win.center();
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            show_window,
            close_window,
            get_answer_popup,
            get_status,
            get_config,
            save_config,
            get_devices,
            get_history,
            clear_history,
            delete_dictation,
            get_dictionary,
            save_dictionary,
            get_modes,
            save_modes,
            reset_settings,
            get_log_tail,
            get_plugins,
            get_pack_report,
            try_voice_command,
            set_plugin_enabled,
            get_groq_key_info,
            save_groq_key,
            forget_groq_key,
            list_providers,
            save_provider,
            test_provider,
            remove_provider,
            start_vaak,
            stop_vaak,
            replay_dictation,
            paste_again,
            restart_speech,
            list_speech_models,
            onnx_runtime_available,
            download_speech_model,
            delete_speech_model,
            download_cleanup_model,
            delete_cleanup_model,
            get_autostart,
            set_autostart,
            set_window_border,
            cleanup_model_present,
            record_pronunciation_sample,
            test_dictionary_sentence,
            get_about,
            open_folder,
            open_pack_file,
            play_sound_preview,
            updater::check_updates,
            updater::download_update,
            updater::apply_staged_update,
            updater::open_external_url,
            get_checks,
            start_level_stream,
            stop_level_stream,
            start_key_stream,
            stop_key_stream,
        ])
        .run(tauri::generate_context!())
        .expect("error while running vaak settings");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_file_is_opened_by_name_and_only_from_the_packs_folder() {
        let dir = std::env::temp_dir().join(format!("vaak-pack-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("inner")).unwrap();
        std::fs::write(dir.join("mine.toml"), "id = \"mine\"").unwrap();
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        std::fs::write(dir.join("inner").join("deep.toml"), "x").unwrap();

        assert_eq!(pack_file_path(&dir, "mine.toml"), Ok(dir.join("mine.toml")));
        for name in [
            "../mine.toml",
            "inner/deep.toml",
            "inner\\deep.toml",
            "C:mine.toml",
            "notes.txt",
            "..",
            "",
            "inner",
        ] {
            assert!(pack_file_path(&dir, name).is_err(), "{name:?} was accepted");
        }
        // A file that has gone is refused, and nothing is made in its place.
        assert!(pack_file_path(&dir, "gone.toml").is_err());
        assert!(!dir.join("gone.toml").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn try_voice_command_applies_tier0_and_dictionary_from_disk() {
        let dir = std::env::temp_dir().join(format!("vaak-try-tier0-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let youtube = vaak_core::plugins::TryWindow {
            process: "chrome.exe".into(),
            title: "Rust Async - YouTube - Google Chrome".into(),
            text_field: false,
            terminal: false,
        };

        let filler = try_voice_command_in(&dir, "um pause video", &youtube).unwrap();
        assert_eq!(filler.matched_words, "pause video");
        assert_eq!(
            filler.command_key.plan.as_ref().map(|p| p.action_label.as_str()),
            Some("Play / Pause")
        );
        assert_eq!(filler.dictation_key.plan, filler.command_key.plan);

        let mut dict = DictionaryConfig::load(&dir.join("dictionary.toml")).unwrap_or_default();
        dict.phonetic_map.insert("paws".into(), "pause".into());
        dict.save(&dir.join("dictionary.toml")).unwrap();

        let corrected = try_voice_command_in(&dir, "paws video", &youtube).unwrap();
        assert_eq!(corrected.matched_words, "pause video");
        assert_eq!(
            corrected.command_key.plan.as_ref().map(|p| p.action_label.as_str()),
            Some("Play / Pause")
        );

        // A missing dictionary falls back to an empty one, while invalid TOML surfaces an error.
        std::fs::remove_file(dir.join("dictionary.toml")).unwrap();
        let no_dict = try_voice_command_in(&dir, "um pause video", &youtube).unwrap();
        assert_eq!(no_dict.matched_words, "pause video");

        std::fs::write(dir.join("dictionary.toml"), "[phonetic_map\nnot valid toml").unwrap();
        assert!(try_voice_command_in(&dir, "paws video", &youtube).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
