#[cfg(windows)]
use std::sync::Arc;

#[cfg(windows)]
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
#[cfg(windows)]
use tokio::net::windows::named_pipe::ServerOptions;
#[cfg(windows)]
use tokio::sync::{broadcast, mpsc, oneshot};
#[cfg(windows)]
use vaak_core::ipc::{IpcMessage, IpcRequest, PIPE_NAME};
#[cfg(windows)]
use vaak_core::ports::CapturedKey;

/// Control command sent from the named-pipe IPC server to the daemon loop.
#[cfg(windows)]
pub struct IpcCommand {
    pub req: IpcRequest,
    pub reply: oneshot::Sender<IpcMessage>,
}

/// Callbacks and broadcast channels shared with the named-pipe server.
#[cfg(windows)]
pub struct IpcServerHandles {
    pub cmd_tx: mpsc::Sender<IpcCommand>,
    pub level_rx_factory: Arc<dyn Fn() -> broadcast::Receiver<f32> + Send + Sync>,
    pub key_rx_factory: Arc<dyn Fn() -> broadcast::Receiver<CapturedKey> + Send + Sync>,
    pub set_key_capture: Arc<dyn Fn(bool) + Send + Sync>,
    /// The answer to a status request when the daemon loop is busy (loading models, transcribing) and doesn't reply
    /// within [`STATUS_WAIT`]: the last status it sent, marked "loading" while models load. `None` answers with an error.
    pub status_when_busy: Arc<dyn Fn() -> Option<IpcMessage> + Send + Sync>,
}

/// How long a status request waits for the daemon loop before `status_when_busy` answers it.
#[cfg(windows)]
const STATUS_WAIT: std::time::Duration = std::time::Duration::from_millis(600);

#[cfg(windows)]
struct CaptureGuard(Arc<dyn Fn(bool) + Send + Sync>);

#[cfg(windows)]
impl Drop for CaptureGuard {
    fn drop(&mut self) {
        (self.0)(false);
    }
}

/// Runs the Windows named-pipe IPC server on `\\.\pipe\vaak-ipc` until the task is cancelled.
#[cfg(windows)]
pub async fn run_ipc_server(handles: Arc<IpcServerHandles>) {
    let mut server = match ServerOptions::new()
        .first_pipe_instance(true)
        .create(PIPE_NAME)
    {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("failed to create named pipe {PIPE_NAME}: {e}");
            return;
        }
    };

    loop {
        if let Err(e) = server.connect().await {
            tracing::warn!("named pipe accept error: {e}");
            continue;
        }
        let connected = server;
        server = match ServerOptions::new().create(PIPE_NAME) {
            Ok(s) => s,
            Err(e) => {
                tracing::error!("failed to create next pipe instance: {e}");
                return;
            }
        };

        let h = Arc::clone(&handles);
        tokio::spawn(async move {
            handle_client(connected, h).await;
        });
    }
}

#[cfg(windows)]
async fn handle_client(
    pipe: tokio::net::windows::named_pipe::NamedPipeServer,
    handles: Arc<IpcServerHandles>,
) {
    let (read_half, mut write_half) = tokio::io::split(pipe);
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
            // Err(()): the daemon loop is gone (shutting down)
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
                    // The loop is busy: answer for it. Its own reply to this request, if it comes, is dropped.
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

#[cfg(windows)]
async fn write_json_line<W: AsyncWriteExt + Unpin>(writer: &mut W, msg: &IpcMessage) -> std::io::Result<()> {
    let mut s = serde_json::to_string(msg).unwrap_or_else(|_| r#"{"type":"error","message":"serialize"}"#.into());
    s.push('\n');
    writer.write_all(s.as_bytes()).await?;
    writer.flush().await
}
