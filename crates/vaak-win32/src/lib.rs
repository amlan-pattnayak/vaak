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

#[cfg(windows)]
pub mod win_impl {
    use anyhow::Result;
    use vaak_core::ports::{ContextDetector, InjectOutcome, TargetContext, TargetKind, TextInjector};

    use super::classify_process;

    pub struct Win32ContextDetector;

    impl ContextDetector for Win32ContextDetector {
        fn detect(&self) -> Result<TargetContext> {
            // Phase 1 Step 4: Wire GetForegroundWindow -> QueryFullProcessImageNameW + GetWindowTextW.
            let process_name = String::new();
            let window_title = String::new();
            Ok(TargetContext {
                kind: classify_process(&process_name),
                process_name,
                window_title,
                wsl: None,
            })
        }
    }

    pub struct Win32ClipboardInjector;

    impl TextInjector for Win32ClipboardInjector {
        fn inject(&self, _text: &str, ctx: &TargetContext, _auto_send: bool) -> Result<InjectOutcome> {
            let method = match ctx.kind {
                TargetKind::TerminalWsl => "win32_clipboard_ctrl_shift_v",
                _ => "win32_clipboard_ctrl_v",
            };
            // Phase 1 Step 4:
            // 1. Snapshot CF_UNICODETEXT (skip if > 5 MB)
            // 2. Write UTF-16 + CF_EXCLUDE_MONITOR / CF_CAN_INCLUDE_HISTORY=0 / CF_CAN_UPLOAD_CLOUD=0
            // 3. seq = GetClipboardSequenceNumber()
            // 4. SendInput Ctrl+Shift+V (TerminalWsl) or Ctrl+V (WindowsNative)
            // 5. After 300ms, restore only if GetClipboardSequenceNumber() == seq
            Ok(InjectOutcome::Injected { method })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_wezterm_as_terminal_wsl() {
        assert_eq!(classify_process("wezterm-gui.exe"), TargetKind::TerminalWsl);
        assert_eq!(classify_process("WindowsTerminal.exe"), TargetKind::TerminalWsl);
        assert_eq!(classify_process("chrome.exe"), TargetKind::WindowsNative);
    }
}
