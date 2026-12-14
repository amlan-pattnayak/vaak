//! Linux clipboard read/write, selection capture, and paste injection (Wayland + X11).

use std::io::Write;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use anyhow::{anyhow, Result};
use vaak_core::ports::{InjectOutcome, TargetContext, TargetKind, TextInjector};

pub use vaak_core::ports::SelectionCapture;

use crate::context::active_window_handle;
use crate::is_wayland_session;

fn has_bin(name: &str) -> bool {
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            if dir.join(name).is_file() {
                return true;
            }
        }
    }
    false
}

/// Reads plain UTF-8 text from the active Linux clipboard (`wl-paste` on Wayland, `xclip`/`xsel` on X11).
pub fn read_clipboard_text() -> Option<String> {
    let candidates: &[(&str, &[&str])] = if is_wayland_session() {
        &[
            ("wl-paste", &["--no-newline", "--type", "text/plain"]),
            ("xclip", &["-o", "-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--output"]),
        ]
    } else {
        &[
            ("xclip", &["-o", "-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--output"]),
            ("wl-paste", &["--no-newline", "--type", "text/plain"]),
        ]
    };
    for (bin, args) in candidates {
        if let Ok(out) = Command::new(bin).args(*args).output() {
            if out.status.success() {
                return Some(String::from_utf8_lossy(&out.stdout).to_string());
            }
        }
    }
    None
}

/// Reads the Linux PRIMARY selection (currently highlighted text) without touching the clipboard or sending Ctrl+C.
fn read_primary_selection() -> Option<String> {
    let candidates: &[(&str, &[&str])] = if is_wayland_session() {
        &[
            ("wl-paste", &["--primary", "--no-newline"]),
            ("xclip", &["-o", "-selection", "primary"]),
            ("xsel", &["--primary", "--output"]),
        ]
    } else {
        &[
            ("xclip", &["-o", "-selection", "primary"]),
            ("xsel", &["--primary", "--output"]),
            ("wl-paste", &["--primary", "--no-newline"]),
        ]
    };
    for (bin, args) in candidates {
        if let Ok(out) = Command::new(bin).args(*args).output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout).to_string();
                if !text.trim().is_empty() {
                    return Some(text);
                }
            }
        }
    }
    None
}

/// Writes UTF-8 text to the Linux clipboard (`wl-copy` on Wayland, `xclip`/`xsel` on X11).
pub fn write_clipboard_only(text: &str) -> Result<()> {
    let candidates: &[(&str, &[&str])] = if is_wayland_session() {
        &[
            ("wl-copy", &["--type", "text/plain;charset=utf-8"]),
            ("xclip", &["-i", "-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--input"]),
        ]
    } else {
        &[
            ("xclip", &["-i", "-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--input"]),
            ("wl-copy", &["--type", "text/plain;charset=utf-8"]),
        ]
    };

    write_clipboard_with_candidates(text, candidates)
}

fn write_clipboard_with_candidates(text: &str, candidates: &[(&str, &[&str])]) -> Result<()> {
    let mut last_err: Option<String> = None;

    for (bin, args) in candidates {
        if !has_bin(bin) {
            continue;
        }
        let mut child = match Command::new(bin)
            .args(*args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                last_err = Some(format!("{bin} failed to spawn: {e}"));
                continue;
            }
        };

        let write_ok = if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(text.as_bytes()).is_ok() && stdin.flush().is_ok()
        } else {
            false
        };
        if !write_ok {
            let _ = child.kill();
            let _ = child.wait();
            last_err = Some(format!("{bin} failed writing clipboard bytes to stdin"));
            continue;
        }

        match child.wait() {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => {
                last_err = Some(format!("{bin} exited with {status}"));
            }
            Err(e) => {
                last_err = Some(format!("failed waiting on {bin}: {e}"));
            }
        }
    }

    Err(anyhow!(
        "{}",
        last_err.unwrap_or_else(|| {
            "no Linux clipboard tool found (install `wl-clipboard` on Wayland or `xclip`/`xsel` on X11)"
                .to_string()
        })
    ))
}

/// Returns true if the foreground window still matches `expected_hwnd` (or if `expected_hwnd == 0`).
pub fn foreground_unchanged(expected_hwnd: isize) -> bool {
    if expected_hwnd == 0 {
        return true;
    }
    let current = active_window_handle();
    current == 0 || current == expected_hwnd
}

/// Captures highlighted text using Linux PRIMARY selection first, falling back to Ctrl+C.
pub fn capture_selection_text(expected_hwnd: isize) -> SelectionCapture {
    if !foreground_unchanged(expected_hwnd) {
        return SelectionCapture::WindowChanged;
    }
    if let Some(primary) = read_primary_selection() {
        return SelectionCapture::Text(primary);
    }

    let previous = read_clipboard_text();
    let sentinel = "__vaak_sel_probe__";
    let _ = write_clipboard_only(sentinel);
    if !send_ctrl_c() {
        if let Some(prev) = previous {
            let _ = write_clipboard_only(&prev);
        }
        return SelectionCapture::NothingSelected;
    }
    thread::sleep(Duration::from_millis(120));
    let copied = read_clipboard_text();
    if let Some(prev) = previous {
        let _ = write_clipboard_only(&prev);
    }
    match copied {
        Some(t) if !t.trim().is_empty() && t != sentinel => SelectionCapture::Text(t),
        _ => SelectionCapture::NothingSelected,
    }
}

fn send_ctrl_c() -> bool {
    if is_wayland_session() {
        if has_bin("wtype") {
            return Command::new("wtype")
                .args(["-M", "ctrl", "-k", "c", "-m", "ctrl"])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
        }
        if has_bin("ydotool") {
            return Command::new("ydotool")
                .args(["key", "29:1", "46:1", "46:0", "29:0"])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
        }
    }
    if has_bin("xdotool") {
        return Command::new("xdotool")
            .args(["key", "--clearmodifiers", "ctrl+c"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    }
    false
}

/// Triggers a synthetic paste keystroke (`Ctrl+V` or `Ctrl+Shift+V` for terminals).
/// Returns the method label on success, or `None` if no synthetic input tool is available.
pub(crate) fn send_paste_shortcut(is_terminal: bool) -> Option<&'static str> {
    if is_wayland_session() {
        if has_bin("wtype") {
            let args: &[&str] = if is_terminal {
                &["-M", "ctrl", "-M", "shift", "-k", "v", "-m", "shift", "-m", "ctrl"]
            } else {
                &["-M", "ctrl", "-k", "v", "-m", "ctrl"]
            };
            if Command::new("wtype").args(args).status().map(|s| s.success()).unwrap_or(false) {
                return Some("wayland_wtype_paste");
            }
        }
        if has_bin("ydotool") {
            // Linux input-event-codes: KEY_LEFTCTRL=29, KEY_LEFTSHIFT=42, KEY_V=47
            let args: &[&str] = if is_terminal {
                &["key", "29:1", "42:1", "47:1", "47:0", "42:0", "29:0"]
            } else {
                &["key", "29:1", "47:1", "47:0", "29:0"]
            };
            if Command::new("ydotool").args(args).status().map(|s| s.success()).unwrap_or(false) {
                return Some("wayland_ydotool_paste");
            }
        }
    }

    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").map(|v| !v.is_empty()).unwrap_or(false) {
        if send_x11_paste_xtest(is_terminal) {
            return Some("x11_xtest_paste");
        }
    }

    if has_bin("xdotool") {
        let combo = if is_terminal { "ctrl+shift+v" } else { "ctrl+v" };
        if Command::new("xdotool")
            .args(["key", "--clearmodifiers", combo])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return Some("x11_xdotool_paste");
        }
    }

    None
}

pub(crate) fn send_enter_key() -> bool {
    if is_wayland_session() {
        if has_bin("wtype") {
            return Command::new("wtype")
                .args(["-k", "Return"])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
        }
        if has_bin("ydotool") {
            // KEY_ENTER = 28
            return Command::new("ydotool")
                .args(["key", "28:1", "28:0"])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
        }
    }
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").map(|v| !v.is_empty()).unwrap_or(false) {
        if send_x11_key_xtest(&[36]) {
            return true;
        }
    }
    if has_bin("xdotool") {
        return Command::new("xdotool")
            .args(["key", "--clearmodifiers", "Return"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    }
    false
}

#[cfg(target_os = "linux")]
fn send_x11_paste_xtest(is_terminal: bool) -> bool {
    // Standard evdev+8 X11 keycodes: Control_L=37, Shift_L=50, v=55
    if is_terminal {
        send_x11_key_xtest(&[37, 50, 55])
    } else {
        send_x11_key_xtest(&[37, 55])
    }
}

#[cfg(target_os = "linux")]
fn send_x11_key_xtest(keycodes: &[u8]) -> bool {
    use x11rb::connection::{Connection, RequestConnection};
    use x11rb::protocol::xproto::{KEY_PRESS_EVENT, KEY_RELEASE_EVENT};
    use x11rb::protocol::xtest;

    let Ok((conn, screen_num)) = x11rb::connect(None) else {
        return false;
    };
    let root = conn.setup().roots[screen_num].root;
    if conn
        .extension_information(xtest::X11_EXTENSION_NAME)
        .ok()
        .flatten()
        .is_none()
    {
        return false;
    }

    for &kc in keycodes {
        if xtest::fake_input(&conn, KEY_PRESS_EVENT, kc, 0, root, 0, 0, 0).is_err() {
            return false;
        }
    }
    for &kc in keycodes.iter().rev() {
        if xtest::fake_input(&conn, KEY_RELEASE_EVENT, kc, 0, root, 0, 0, 0).is_err() {
            return false;
        }
    }
    conn.flush().is_ok()
}

/// Linux clipboard-backed text injector supporting X11 + Wayland.
pub struct LinuxClipboardInjector;

impl LinuxClipboardInjector {
    pub fn inject_into_start_window(
        &self,
        text: &str,
        ctx: &TargetContext,
        auto_send: bool,
    ) -> Result<InjectOutcome> {
        if !foreground_unchanged(ctx.hwnd) {
            write_clipboard_only(text)?;
            return Ok(InjectOutcome::ForegroundChangedFallbackClipboard);
        }
        self.inject(text, ctx, auto_send)
    }
}

impl TextInjector for LinuxClipboardInjector {
    fn inject(&self, text: &str, ctx: &TargetContext, auto_send: bool) -> Result<InjectOutcome> {
        let previous = read_clipboard_text();
        write_clipboard_only(text)?;
        thread::sleep(Duration::from_millis(35));

        let is_terminal = ctx.kind == TargetKind::TerminalWsl;
        let Some(method) = send_paste_shortcut(is_terminal) else {
            // Leave text on clipboard so the user can press Ctrl+V manually.
            return Ok(InjectOutcome::BlockedByUipiFallbackClipboard);
        };

        if auto_send {
            thread::sleep(Duration::from_millis(80));
            if foreground_unchanged(ctx.hwnd) {
                let _ = send_enter_key();
            }
        }

        // Restore previous clipboard after target app has consumed the paste.
        if let Some(prev) = previous {
            let expected = text.to_string();
            let _ = thread::Builder::new()
                .name("vaak-clip-restore".into())
                .spawn(move || {
                    thread::sleep(Duration::from_millis(450));
                    if read_clipboard_text().as_deref() == Some(expected.as_str()) {
                        let _ = write_clipboard_only(&prev);
                    }
                });
        }

        Ok(InjectOutcome::Injected {
            method: method.to_string(),
        })
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn clipboard_writer_falls_back_on_helper_failure_and_errors_when_all_fail() {
        // First candidate (`false`) exits non-zero; second (`cat`) consumes stdin and exits 0.
        assert!(write_clipboard_with_candidates("hello", &[("false", &[]), ("cat", &[])]).is_ok());

        // When every candidate fails, an error is returned rather than falsely reporting Ok(()).
        assert!(write_clipboard_with_candidates("hello", &[("false", &[])]).is_err());
    }
}
