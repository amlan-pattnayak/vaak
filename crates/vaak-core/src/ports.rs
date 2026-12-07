use anyhow::Result;
use crossbeam_channel::Sender;
use serde::{Deserialize, Serialize};
use vaak_bridge_proto::WslContext;

/// Broad classification of the currently focused desktop window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    WindowsNative,
    TerminalWsl,
    Unknown,
}

/// Resolved target context gathered on PTT key-down (< 10 ms).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetContext {
    pub kind: TargetKind,
    pub process_name: String,
    pub window_title: String,
    pub wsl: Option<WslContext>,
    /// True when the OS accessibility focus is inside an editable text control (e.g. comment box).
    #[serde(default)]
    pub focus_editable: bool,
    /// Native foreground window handle (HWND on Windows) captured at key-down to prevent cross-window injection.
    #[serde(default)]
    pub hwnd: isize,
}

impl Default for TargetContext {
    fn default() -> Self {
        Self {
            kind: TargetKind::Unknown,
            process_name: String::new(),
            window_title: String::new(),
            wsl: None,
            focus_editable: false,
            hwnd: 0,
        }
    }
}

/// Semantic hotkey events emitted by the OS hotkey adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    StartRecording { structured_override: bool },
    StopRecording,
    Cancel,
}

/// Raw key event forwarded from the OS keyboard hook while the settings hotkey recorder is active.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapturedKey {
    pub code: String,
    pub label: String,
    pub down: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InjectOutcome {
    Injected { method: String },
    BlockedByUipiFallbackClipboard,
    /// A different window was in front at paste time than when dictation started; the text
    /// was copied to the clipboard instead of being pasted into the wrong app.
    ForegroundChangedFallbackClipboard,
}

/// Visual state rendered by the non-focus-stealing floating pill.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum HudState {
    Hidden,
    WarmingGpu,
    Listening {
        target_badge: String,
        mode_badge: String,
        cloud_active: bool,
        rms: f32,
    },
    Processing {
        target_badge: String,
        mode_badge: String,
        cloud_active: bool,
    },
    Done {
        preview: String,
    },
    Warning {
        message: String,
    },
}

pub trait AudioCapture: Send + Sync {
    fn start_recording(&self, on_rms: Box<dyn Fn(f32) + Send>) -> Result<()>;
    /// Stops capture and returns 16 kHz mono f32 PCM samples.
    fn stop_recording(&self) -> Result<Vec<f32>>;
}

pub trait HotkeyProvider: Send + Sync {
    fn start(&self, tx: Sender<HotkeyEvent>) -> Result<()>;
}

pub trait ContextDetector: Send + Sync {
    fn detect(&self) -> Result<TargetContext>;
}

pub trait TextInjector: Send + Sync {
    fn inject(&self, text: &str, ctx: &TargetContext, auto_send: bool) -> Result<InjectOutcome>;
}

pub trait HudOverlay: Send + Sync {
    fn set_state(&self, state: HudState);
}
