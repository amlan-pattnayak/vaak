#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;
use vaak_core::config::{
    find_local_stt_catalog, is_local_stt_model_ready, load_modes, path_size_mb, resolve_onnx_bin,
    save_mode, DictionaryConfig, LocalSttEngine, ModeProfile, ModelTier, ProviderConfig,
    ProviderPreset, ResolvedLlm, ResolvedStt, VaakConfig, LOCAL_STT_CATALOG,
};
use vaak_core::history::{DictationRecord, HistoryStore};
use vaak_core::ipc::{
    CleanupStatus, DaemonStatus, GpuStatus, IpcMessage, IpcRequest, MicStatus, SpeechStatus,
};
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
    if let Ok(appdata) = env::var("APPDATA") {
        return PathBuf::from(appdata).join("vaak");
    }
    if let Ok(home) = env::var("HOME") {
        return PathBuf::from(home).join(".config").join("vaak");
    }
    PathBuf::from(".vaak")
}

fn load_cfg(root: &Path) -> Result<VaakConfig, String> {
    VaakConfig::load(&root.join("config.toml")).map_err(|e| e.to_string())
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

#[cfg(not(windows))]
async fn ipc_call_with_timeout(
    _req: IpcRequest,
    _read_timeout: std::time::Duration,
) -> Result<IpcMessage, String> {
    Err("named pipe IPC is Windows-only".into())
}

#[cfg(not(windows))]
async fn ipc_call(_req: IpcRequest) -> Result<IpcMessage, String> {
    Err("named pipe IPC is Windows-only".into())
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
    #[cfg(windows)]
    let mic_name = vaak_win32::audio::default_input_device_name();
    #[cfg(not(windows))]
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
        gpu: None::<GpuStatus>,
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
    #[cfg(windows)]
    {
        vaak_win32::audio::list_input_devices()
    }
    #[cfg(not(windows))]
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

#[tauri::command]
fn get_modes() -> Result<Vec<ModeProfile>, String> {
    let root = config_root();
    load_modes(&root.join("modes")).map_err(|e| e.to_string())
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
    // Guard against duplicate launches: if vaak.exe already holds its kernel mutex (even while
    // sidecars are still warming up) or responds on the IPC pipe, do NOT spawn a second instance.
    if vaak_win32::is_daemon_mutex_held() || ipc_call(IpcRequest::GetStatus).await.is_ok() {
        return Ok(());
    }

    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let daemon = exe
        .parent()
        .map(|d| d.join("vaak.exe"))
        .unwrap_or_else(|| PathBuf::from("vaak.exe"));

    let log_dir = config_root().join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let log_path = log_dir.join("daemon.log");

    let mut cmd = Command::new(daemon);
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
        .map_err(|e| format!("failed to launch vaak.exe: {e}"))?;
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
        .unwrap_or_else(|| PathBuf::from("bin/vaak-stt-onnx.exe"));
    resolve_onnx_bin(&root, &onnx_bin).is_some()
}

#[derive(Clone, Serialize)]
struct ModelDownloadEvent {
    id: String,
    state: String,
    pct: u8,
    done_mb: u64,
    total_mb: u64,
    error: Option<String>,
}

#[tauri::command]
async fn download_speech_model(app: AppHandle, id: String) -> Result<(), String> {
    let entry = find_local_stt_catalog(&id)
        .ok_or_else(|| format!("Unknown speech model '{id}'"))?;
    let root = config_root();
    let cfg = load_cfg(&root)?;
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
            error: None,
        },
    );

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60 * 30))
        .build()
        .map_err(|e| e.to_string())?;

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
            error: None,
        },
    );
    Ok(())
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
    match ipc_call(IpcRequest::RestartSpeech).await? {
        IpcMessage::Ok => Ok(()),
        IpcMessage::Error { message } => Err(message),
        _ => Ok(()),
    }
}

#[tauri::command]
async fn record_pronunciation_sample(duration_ms: u64) -> Result<String, String> {
    match ipc_call_with_timeout(
        IpcRequest::RecordSample { duration_ms },
        std::time::Duration::from_secs(20),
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
        std::time::Duration::from_secs(20),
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
        version: env!("CARGO_PKG_VERSION").to_string(),
        build: "alpha-alpha".to_string(),
        config_dir: root.display().to_string(),
        log_dir: root.join("logs").display().to_string(),
    }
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
            let w_bin = root.join(&cfg.stt.local_bin).exists();
            rows.push(CheckRow {
                id: "sidecars".into(),
                label: "Speech engine binary".into(),
                state: if w_bin { "pass" } else { "fail" }.into(),
                detail: if w_bin {
                    "whisper-server.exe present".into()
                } else {
                    "Missing whisper-server.exe (run scripts/fetch-sidecars.ps1)".into()
                },
            });
            let stt_ok = root.join(&cfg.stt.local_model).exists();
            rows.push(CheckRow {
                id: "models".into(),
                label: "Speech model".into(),
                state: if stt_ok { "pass" } else { "fail" }.into(),
                detail: if stt_ok {
                    format!("{} ready", cfg.stt.local_model.display())
                } else {
                    "Missing speech model (run scripts/fetch-models.ps1)".into()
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
            "Connected over named pipe".into()
        } else {
            "Not running — start vaak to dictate".into()
        },
    });

    rows.push(CheckRow {
        id: "wsl".into(),
        label: "WSL2 bridge".into(),
        state: if status.as_ref().is_some_and(|s| s.wsl == "connected") {
            "pass"
        } else {
            "warn"
        }
        .into(),
        detail: if status.as_ref().is_some_and(|s| s.wsl == "connected") {
            "Connected to tmux / Neovim in WSL2".into()
        } else {
            "Not connected (install /usr/local/bin/vaak-bridge in WSL2)".into()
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
            let Ok(pipe) = ClientOptions::new().open(PIPE_NAME) else {
                return;
            };
            let (read_half, mut write_half) = tokio::io::split(pipe);
            let Ok(mut req) = serde_json::to_string(&IpcRequest::SubscribeLevels) else {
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
                if let Ok(IpcMessage::Level { rms }) = serde_json::from_str(line.trim()) {
                    let _ = app.emit("vaak:level", (rms * 5.5).clamp(0.0, 1.0));
                }
                line.clear();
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
            get_plugins,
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
            set_window_border,
            cleanup_model_present,
            record_pronunciation_sample,
            test_dictionary_sentence,
            get_about,
            get_checks,
            start_level_stream,
            stop_level_stream,
            start_key_stream,
            stop_key_stream,
        ])
        .run(tauri::generate_context!())
        .expect("error while running vaak settings");
}
