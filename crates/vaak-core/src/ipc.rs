use serde::{Deserialize, Serialize};

use crate::ports::CapturedKey;

/// Windows named pipe path used for IPC between the `vaak` daemon and `vaak-settings.exe`.
pub const PIPE_NAME: &str = r"\\.\pipe\vaak-ipc";

/// Requests sent from `vaak-settings.exe` to the `vaak` daemon (newline-delimited JSON).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcRequest {
    GetStatus,
    ReloadConfig,
    Replay { id: String },
    PasteAgain { id: String },
    RestartSpeech,
    /// Stops the local speech sidecar (e.g. before deleting the active model file on Windows).
    StopSpeech,
    /// Stops the local LLM sidecar (e.g. before deleting Qwen3 1.7B on Windows).
    StopLlm,
    SetPaused { paused: bool },
    /// Gracefully stops the `vaak` daemon and its local sidecars.
    Quit,
    /// Records a short voice sample and transcribes it unprimed so Dictionary can auto-map mishearings.
    RecordSample { duration_ms: u64 },
    /// Records a short test sentence and runs Whisper (primed) + Tier-0 dictionary so the user can verify rules live.
    TestDictionary { duration_ms: u64 },
    /// Keeps the pipe open and streams `IpcMessage::Level` at ~30 Hz until closed.
    SubscribeLevels,
    /// Keeps the pipe open and streams raw `IpcMessage::Key` events from `WH_KEYBOARD_LL` until closed.
    SubscribeKeys,
}

/// Responses and streaming events sent from the `vaak` daemon to `vaak-settings.exe`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcMessage {
    Status(DaemonStatus),
    Ok,
    Error { message: String },
    Level { rms: f32 },
    Key(CapturedKey),
    SampleHeard { heard: String },
    DictionaryTest { raw: String, corrected: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonStatus {
    pub running: bool,
    pub paused: bool,
    pub speech: SpeechStatus,
    pub cleanup: CleanupStatus,
    pub cloud: bool,
    pub wsl: String, // "connected" | "not-set-up"
    pub gpu: Option<GpuStatus>,
    pub mic: MicStatus,
    /// This PC's memory (RAM): in use by every program, the part vaak and its model servers use, and installed.
    /// Absent from older daemons.
    #[serde(default)]
    pub memory: Option<MemoryStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryStatus {
    pub in_use_mb: u64,
    pub vaak_mb: u64,
    pub total_mb: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeechStatus {
    pub model: String,
    pub size_mb: u64,
    pub device: String, // "GPU" | "CPU" | "Cloud"
    pub state: String,  // "ready" | "sleeping" | "loading" | "missing" | "downloading" | "stopped"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub typical_ms: Option<[u64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_label: Option<String>,
    #[serde(default)]
    pub leaves_pc: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupStatus {
    pub provider: String, // "none" | "local" | "<provider_id>"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_label: Option<String>,
    #[serde(default)]
    pub leaves_pc: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuStatus {
    pub name: String,
    pub total_mb: u64,
    pub parts: Vec<GpuPart>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuPart {
    pub label: String,
    pub mb: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MicStatus {
    pub chosen: String,
    pub connected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub using_instead: Option<String>,
}
