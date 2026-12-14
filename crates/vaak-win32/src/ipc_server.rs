#[cfg(windows)]
use std::sync::Arc;

#[cfg(windows)]
use tokio::net::windows::named_pipe::ServerOptions;
#[cfg(windows)]
use vaak_core::ipc::{handle_ipc_stream, PIPE_NAME};

pub use vaak_core::ipc::{IpcCommand, IpcServerHandles};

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
            handle_ipc_stream(connected, h).await;
        });
    }
}
