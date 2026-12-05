pub mod action;
pub mod audio;
pub mod clipboard;
pub mod context;
pub mod hotkey;
pub mod hud;
pub mod ipc_server;
pub mod wsl_bridge;

use vaak_core::ports::TargetKind;

/// Terminal emulator executables on Windows that expect `Ctrl+Shift+V` (bracketed paste)
/// rather than `Ctrl+V` when hosting WSL2 / tmux / Neovim.
pub const TERMINAL_PROCESSES: &[&str] = &[
    "wezterm-gui.exe",
    "windowsterminal.exe",
    "alacritty.exe",
    "kitty.exe",
    "mintty.exe",
];

pub fn classify_process(process_name: &str) -> TargetKind {
    let lower = process_name.to_ascii_lowercase();
    if TERMINAL_PROCESSES.iter().any(|p| *p == lower) {
        TargetKind::TerminalWsl
    } else if lower.is_empty() {
        TargetKind::Unknown
    } else {
        TargetKind::WindowsNative
    }
}

/// Windows clipboard exclusion format names (identical to 1Password/Bitwarden)
/// so dictated text never pollutes `Win+V` Clipboard History or Cloud Clipboard.
pub const CF_EXCLUDE_MONITOR: &str = "ExcludeClipboardContentFromMonitorProcessing";
pub const CF_CAN_INCLUDE_HISTORY: &str = "CanIncludeInClipboardHistory";
pub const CF_CAN_UPLOAD_CLOUD: &str = "CanUploadToCloudClipboard";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_wezterm_as_terminal_wsl() {
        assert_eq!(classify_process("wezterm-gui.exe"), TargetKind::TerminalWsl);
        assert_eq!(
            classify_process("WindowsTerminal.exe"),
            TargetKind::TerminalWsl
        );
        assert_eq!(classify_process("chrome.exe"), TargetKind::WindowsNative);
    }
}
