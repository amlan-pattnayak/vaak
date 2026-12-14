//! Direct in-process Linux terminal/multiplexer bridge reusing `vaak-bridge` (no `wsl.exe` hop).

use anyhow::Result;
use vaak_bridge_proto::{InjectParams, NvimNormalPolicy, WslContext};

/// Native Linux bridge client exposing the same API as `vaak_win32::wsl_bridge::WslBridgeClient`.
pub struct WslBridgeClient;

impl WslBridgeClient {
    pub fn new(_distro: impl Into<String>) -> Self {
        Self
    }

    pub fn is_connected(&self) -> bool {
        true
    }

    pub fn get_context(&self) -> Option<WslContext> {
        let ctx = vaak_bridge::get_context().ok()?;
        if ctx.leaf_command.is_none()
            && ctx.multiplexer.is_none()
            && ctx.cwd.is_none()
            && ctx.nvim_socket.is_none()
        {
            None
        } else {
            Some(ctx)
        }
    }

    pub fn get_context_for_pid(&self, terminal_pid: u32) -> Option<WslContext> {
        let ctx = vaak_bridge::get_context_for_pid(terminal_pid).ok()?;
        if ctx.leaf_command.is_none()
            && ctx.multiplexer.is_none()
            && ctx.cwd.is_none()
            && ctx.nvim_socket.is_none()
        {
            None
        } else {
            Some(ctx)
        }
    }

    pub fn inject_text(
        &self,
        pane_id: Option<String>,
        text: &str,
        auto_send: bool,
    ) -> Result<String> {
        vaak_bridge::inject_text(&InjectParams {
            pane_id,
            text: text.to_string(),
            auto_send,
            nvim_normal_policy: NvimNormalPolicy::RegisterAndPaste,
        })
    }
}
