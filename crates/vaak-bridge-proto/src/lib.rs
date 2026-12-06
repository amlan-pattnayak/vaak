use serde::{Deserialize, Serialize};

/// Behavior when dictating while Neovim is in Normal mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NvimNormalPolicy {
    /// Atomic `nvim_put` at cursor (single `u` undo block, stays in Normal mode).
    #[default]
    Put,
    /// Auto-enter Insert mode before pasting.
    AutoInsert,
    /// Non-destructive yank to `+` register only.
    YankOnly,
}

/// Request sent from the Windows host daemon to WSL2 `vaak-bridge` over stdio JSON-RPC.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "snake_case")]
pub enum BridgeMethod {
    GetContext,
    InjectText(InjectParams),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeRequest {
    pub id: u64,
    #[serde(flatten)]
    pub call: BridgeMethod,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InjectParams {
    pub pane_id: Option<String>,
    pub text: String,
    pub nvim_normal_policy: NvimNormalPolicy,
    pub auto_send: bool,
}

/// Live WSL2 / Linux terminal / multiplexer / Neovim / git context discovered by `vaak-bridge`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WslContext {
    pub in_tmux: bool,
    /// Active multiplexer name (`"tmux"`, `"zellij"`, or `"direct"` for bare shell/terminal).
    #[serde(default)]
    pub multiplexer: Option<String>,
    pub pane_id: Option<String>,
    pub leaf_command: Option<String>,
    pub shell: Option<String>,
    pub cwd: Option<String>,
    pub git_branch: Option<String>,
    pub repo_terms: Vec<String>,
    pub nvim_socket: Option<String>,
    pub nvim_mode: Option<String>,
}

impl WslContext {
    /// Returns true if `vaak-bridge` can inject text directly (Neovim RPC, tmux, or Zellij)
    /// rather than falling back to host terminal bracketed paste (`Ctrl+Shift+V`).
    pub fn can_bridge_inject(&self) -> bool {
        self.nvim_socket.is_some()
            || self.in_tmux
            || self.multiplexer.as_deref() == Some("zellij")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BridgeResult {
    Context(WslContext),
    Injected { method: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeResponse {
    pub id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<BridgeResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}
