pub mod action;
pub mod audio;
pub mod clipboard;
pub mod context;
pub mod focus;
pub mod hotkey;
pub mod ipc_server;
pub mod memory;
pub mod sound;
pub mod wsl_bridge;

use std::path::PathBuf;
use vaak_core::ports::TargetKind;

/// Known native Linux terminal emulators where Ctrl+Shift+V or multiplexer injection applies.
pub const TERMINAL_PROCESSES: &[&str] = &[
    "wezterm-gui",
    "wezterm",
    "ghostty",
    "alacritty",
    "kitty",
    "foot",
    "footclient",
    "rio",
    "warp-terminal",
    "tabby",
    "hyper",
    "gnome-terminal-server",
    "gnome-terminal",
    "kgx",
    "ptyxis",
    "konsole",
    "xfce4-terminal",
    "mate-terminal",
    "lxterminal",
    "tilix",
    "terminator",
    "sakura",
    "st",
    "urxvt",
    "rxvt",
    "xterm",
    "contour",
    "zutty",
    "rex",
];

pub fn classify_process(process_name: &str) -> TargetKind {
    let lower = process_name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return TargetKind::Unknown;
    }
    if TERMINAL_PROCESSES.iter().any(|p| *p == lower) {
        TargetKind::TerminalWsl
    } else {
        TargetKind::WindowsNative
    }
}

pub fn is_wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY")
        .map(|v| !v.is_empty())
        .unwrap_or(false)
        || std::env::var("XDG_SESSION_TYPE")
            .map(|v| v.eq_ignore_ascii_case("wayland"))
            .unwrap_or(false)
}

pub fn session_display_label() -> &'static str {
    if is_wayland_session() {
        "Wayland"
    } else if std::env::var_os("DISPLAY").map(|v| !v.is_empty()).unwrap_or(false) {
        "X11"
    } else {
        "Headless"
    }
}

pub fn lock_file_path() -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("vaak.lock");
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
        "vaak-{}.lock",
        if safe.is_empty() { "user" } else { &safe }
    ))
}

/// Process-lifetime single-instance guard backed by an advisory `flock(LOCK_EX | LOCK_NB)`.
pub struct SingleInstanceGuard {
    #[cfg(target_os = "linux")]
    _file: std::fs::File,
}

impl SingleInstanceGuard {
    #[cfg(target_os = "linux")]
    pub fn acquire() -> Option<Self> {
        use std::os::unix::io::AsRawFd;
        let path = lock_file_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let file = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .ok()?;
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc != 0 {
            return None;
        }
        Some(Self { _file: file })
    }

    #[cfg(not(target_os = "linux"))]
    pub fn acquire() -> Option<Self> {
        Some(Self {})
    }
}

/// Non-destructively checks whether a `vaak` daemon currently holds the single-instance lock.
pub fn is_daemon_mutex_held() -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::io::AsRawFd;
        let path = lock_file_path();
        let Ok(file) = std::fs::OpenOptions::new().read(true).write(true).open(&path) else {
            return false;
        };
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc != 0 {
            return true;
        }
        unsafe {
            libc::flock(file.as_raw_fd(), libc::LOCK_UN);
        }
        false
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_linux_terminals_and_desktop_apps() {
        assert_eq!(classify_process("ghostty"), TargetKind::TerminalWsl);
        assert_eq!(classify_process("Alacritty"), TargetKind::TerminalWsl);
        assert_eq!(classify_process("gnome-terminal-server"), TargetKind::TerminalWsl);
        assert_eq!(classify_process("firefox"), TargetKind::WindowsNative);
        assert_eq!(classify_process(""), TargetKind::Unknown);
    }
}
