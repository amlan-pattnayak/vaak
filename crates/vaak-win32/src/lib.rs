pub mod action;
pub mod audio;
pub mod clipboard;
pub mod context;
pub mod focus;
pub mod hotkey;
pub mod hud;
pub mod ipc_server;
pub mod memory;
pub mod sound;
pub mod wsl_bridge;

use vaak_core::ports::TargetKind;

/// Terminal emulator executables on Windows that expect `Ctrl+Shift+V` (bracketed paste)
/// rather than `Ctrl+V` when hosting WSL2 / tmux / Zellij / Neovim / CLI agents.
pub const TERMINAL_PROCESSES: &[&str] = &[
    "rex.exe",
    "wezterm-gui.exe",
    "windowsterminal.exe",
    "wt.exe",
    "ghostty.exe",
    "alacritty.exe",
    "kitty.exe",
    "mintty.exe",
    "rio.exe",
    "warp.exe",
    "tabby.exe",
    "hyper.exe",
    "conemu64.exe",
    "cmder.exe",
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

/// Kernel-level single-instance guard for the `vaak` daemon.
/// Held for the entire lifetime of `vaak run` so a second instance can never spawn
/// competing sidecars, hotkey hooks, or named-pipe servers.
#[cfg(windows)]
pub struct SingleInstanceGuard {
    handle: windows::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
unsafe impl Send for SingleInstanceGuard {}
#[cfg(windows)]
unsafe impl Sync for SingleInstanceGuard {}

#[cfg(windows)]
impl SingleInstanceGuard {
    pub fn acquire() -> Option<Self> {
        use windows::core::w;
        use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
        use windows::Win32::System::Threading::CreateMutexW;

        unsafe {
            let handle = CreateMutexW(None, false, w!("Local\\vaak-daemon-singleton")).ok()?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                return None;
            }
            Some(Self { handle })
        }
    }
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        use windows::Win32::Foundation::CloseHandle;
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

/// Non-blocking check for whether the `vaak` daemon process currently holds its single-instance mutex
/// (even while sidecars/models are still booting before the IPC pipe is open).
#[cfg(windows)]
pub fn is_daemon_mutex_held() -> bool {
    use windows::core::w;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_ACCESS_RIGHTS};

    const SYNCHRONIZE: u32 = 0x0010_0000;
    unsafe {
        if let Ok(handle) = OpenMutexW(
            SYNCHRONIZATION_ACCESS_RIGHTS(SYNCHRONIZE),
            false,
            w!("Local\\vaak-daemon-singleton"),
        ) {
            let _ = CloseHandle(handle);
            true
        } else {
            false
        }
    }
}

#[cfg(not(windows))]
pub struct SingleInstanceGuard;

#[cfg(not(windows))]
impl SingleInstanceGuard {
    pub fn acquire() -> Option<Self> {
        Some(Self)
    }
}

#[cfg(not(windows))]
pub fn is_daemon_mutex_held() -> bool {
    false
}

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
