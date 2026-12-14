use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{broadcast, mpsc, oneshot};

use crate::ports::CapturedKey;

/// Windows named pipe path used for IPC between the `vaak` daemon and `vaak-settings.exe`.
pub const PIPE_NAME: &str = r"\\.\pipe\vaak-ipc";

/// Unix domain socket path used for IPC between the `vaak` daemon and `vaak-settings` on Linux/Unix.
pub fn unix_socket_path() -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("vaak-ipc.sock");
        }
    }
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .unwrap_or_else(|_| "user".to_string());
    let safe: String = user
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    std::env::temp_dir().join(format!(
        "vaak-ipc-{}.sock",
        if safe.is_empty() { "user" } else { &safe }
    ))
}

/// Human-readable IPC endpoint string for logs and diagnostics.
pub fn ipc_endpoint_display() -> String {
    #[cfg(windows)]
    {
        PIPE_NAME.to_string()
    }
    #[cfg(not(windows))]
    {
        unix_socket_path().display().to_string()
    }
}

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

/// Control command sent from the IPC server to the daemon loop.
pub struct IpcCommand {
    pub req: IpcRequest,
    pub reply: oneshot::Sender<IpcMessage>,
}

/// Callbacks and broadcast channels shared with the platform IPC listener.
pub struct IpcServerHandles {
    pub cmd_tx: mpsc::Sender<IpcCommand>,
    pub level_rx_factory: Arc<dyn Fn() -> broadcast::Receiver<f32> + Send + Sync>,
    pub key_rx_factory: Arc<dyn Fn() -> broadcast::Receiver<CapturedKey> + Send + Sync>,
    pub set_key_capture: Arc<dyn Fn(bool) + Send + Sync>,
    /// The answer to a status request when the daemon loop is busy (loading models, transcribing) and doesn't reply
    /// within [`STATUS_WAIT`]: the last status it sent, marked "loading" while models load. `None` answers with an error.
    pub status_when_busy: Arc<dyn Fn() -> Option<IpcMessage> + Send + Sync>,
}

const STATUS_WAIT: std::time::Duration = std::time::Duration::from_millis(600);

struct CaptureGuard(Arc<dyn Fn(bool) + Send + Sync>);

impl Drop for CaptureGuard {
    fn drop(&mut self) {
        (self.0)(false);
    }
}

/// Handles a single accepted IPC stream (Windows named pipe or Unix domain socket).
pub async fn handle_ipc_stream<S>(stream: S, handles: Arc<IpcServerHandles>)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (read_half, mut write_half) = tokio::io::split(stream);
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();

    if reader.read_line(&mut line).await.unwrap_or(0) == 0 {
        return;
    }

    let req: IpcRequest = match serde_json::from_str(line.trim()) {
        Ok(r) => r,
        Err(e) => {
            let msg = IpcMessage::Error {
                message: format!("invalid IPC request: {e}"),
            };
            let _ = write_json_line(&mut write_half, &msg).await;
            return;
        }
    };

    match req {
        IpcRequest::SubscribeLevels => {
            let mut rx = (handles.level_rx_factory)();
            let mut last_sent = tokio::time::Instant::now();
            while let Ok(rms) = rx.recv().await {
                if last_sent.elapsed() < std::time::Duration::from_millis(33) {
                    continue;
                }
                last_sent = tokio::time::Instant::now();
                if write_json_line(&mut write_half, &IpcMessage::Level { rms })
                    .await
                    .is_err()
                {
                    break;
                }
            }
        }
        IpcRequest::SubscribeKeys => {
            (handles.set_key_capture)(true);
            let _guard = CaptureGuard(Arc::clone(&handles.set_key_capture));
            let mut rx = (handles.key_rx_factory)();
            while let Ok(key) = rx.recv().await {
                if write_json_line(&mut write_half, &IpcMessage::Key(key))
                    .await
                    .is_err()
                {
                    break;
                }
            }
        }
        other => {
            let is_status = matches!(other, IpcRequest::GetStatus);
            let (tx, rx) = oneshot::channel();
            let cmd_tx = handles.cmd_tx.clone();
            let ask = async move {
                cmd_tx
                    .send(IpcCommand {
                        req: other,
                        reply: tx,
                    })
                    .await
                    .map_err(|_| ())?;
                rx.await.map_err(|_| ())
            };
            let answer = if is_status {
                match tokio::time::timeout(STATUS_WAIT, ask).await {
                    Ok(r) => r,
                    Err(_) => (handles.status_when_busy)().ok_or(()),
                }
            } else {
                ask.await
            };
            let msg = answer.unwrap_or_else(|()| IpcMessage::Error {
                message: "daemon shutting down".into(),
            });
            let _ = write_json_line(&mut write_half, &msg).await;
        }
    }
}

pub async fn write_json_line<W: AsyncWriteExt + Unpin>(
    writer: &mut W,
    msg: &IpcMessage,
) -> std::io::Result<()> {
    let mut s = serde_json::to_string(msg)
        .unwrap_or_else(|_| r#"{"type":"error","message":"serialize"}"#.into());
    s.push('\n');
    writer.write_all(s.as_bytes()).await?;
    writer.flush().await
}
