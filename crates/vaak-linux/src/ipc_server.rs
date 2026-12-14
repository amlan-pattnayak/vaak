use std::path::Path;
use std::sync::Arc;

pub use vaak_core::ipc::{IpcCommand, IpcServerHandles};

#[cfg(unix)]
use tokio::net::UnixListener;
#[cfg(unix)]
use vaak_core::ipc::{handle_ipc_stream, unix_socket_path};

/// Runs the Unix domain socket IPC server at `vaak_core::ipc::unix_socket_path()`.
#[cfg(unix)]
pub async fn run_ipc_server(handles: Arc<IpcServerHandles>) {
    let path = unix_socket_path();
    run_ipc_server_at(&path, handles).await;
}

#[cfg(unix)]
pub async fn run_ipc_server_at(path: &Path, handles: Arc<IpcServerHandles>) {
    use std::os::unix::fs::PermissionsExt;

    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::remove_file(path);

    let listener = match UnixListener::bind(path) {
        Ok(l) => l,
        Err(e) => {
            tracing::error!("failed to bind Unix IPC socket {}: {e}", path.display());
            return;
        }
    };
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));

    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let h = Arc::clone(&handles);
                tokio::spawn(async move {
                    handle_ipc_stream(stream, h).await;
                });
            }
            Err(e) => {
                tracing::warn!("Unix IPC accept error: {e}");
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::UnixStream;
    use tokio::sync::{broadcast, mpsc};
    use vaak_core::ipc::{IpcMessage, IpcRequest};

    #[tokio::test]
    async fn unix_socket_ipc_roundtrip_handles_reload_command() {
        let sock = std::env::temp_dir().join(format!(
            "vaak-ipc-test-{}.sock",
            std::process::id()
        ));
        let (cmd_tx, mut cmd_rx) = mpsc::channel::<IpcCommand>(4);
        let (lvl_tx, _) = broadcast::channel::<f32>(4);
        let (key_tx, _) = broadcast::channel(4);

        let handles = Arc::new(IpcServerHandles {
            cmd_tx,
            level_rx_factory: Arc::new(move || lvl_tx.subscribe()),
            key_rx_factory: Arc::new(move || key_tx.subscribe()),
            set_key_capture: Arc::new(|_| {}),
            status_when_busy: Arc::new(|| None),
        });

        let sock_srv = sock.clone();
        let srv = tokio::spawn(async move {
            run_ipc_server_at(&sock_srv, handles).await;
        });

        // Wait briefly for listener bind
        for _ in 0..20 {
            if sock.exists() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }

        let responder = tokio::spawn(async move {
            if let Some(cmd) = cmd_rx.recv().await {
                assert!(matches!(cmd.req, IpcRequest::ReloadConfig));
                let _ = cmd.reply.send(IpcMessage::Ok);
            }
        });

        let stream = UnixStream::connect(&sock).await.expect("connect unix ipc");
        let (r, mut w) = tokio::io::split(stream);
        let mut payload = serde_json::to_string(&IpcRequest::ReloadConfig).unwrap();
        payload.push('\n');
        w.write_all(payload.as_bytes()).await.unwrap();
        w.flush().await.unwrap();

        let mut line = String::new();
        BufReader::new(r).read_line(&mut line).await.unwrap();
        let resp: IpcMessage = serde_json::from_str(line.trim()).unwrap();
        assert!(matches!(resp, IpcMessage::Ok));

        let _ = responder.await;
        srv.abort();
        let _ = std::fs::remove_file(&sock);
    }
}
