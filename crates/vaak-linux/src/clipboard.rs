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

/// Text written to the clipboard before the probe `Ctrl+C`, to tell "nothing was copied" from
/// "the same text was copied again". Only ever written over plain text, which can be put back.
const PROBE_SENTINEL: &str = "__vaak_sel_probe__";

/// Clipboard type names that say nothing about the contents.
const META_TYPES: &[&str] = &["TARGETS", "TIMESTAMP", "MULTIPLE", "SAVE_TARGETS"];

/// True for the names plain text goes by (`text/plain…` on Wayland, the ICCCM atoms on X11).
fn is_plain_text_type(t: &str) -> bool {
    let lower = t.trim().to_ascii_lowercase();
    lower.starts_with("text/plain")
        || matches!(lower.as_str(), "string" | "utf8_string" | "text" | "compound_text")
}

/// The types the clipboard offers, one per line of `wl-paste --list-types` / `xclip -t TARGETS`
/// output, with the meta entries dropped.
fn parse_clipboard_types(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !META_TYPES.contains(l))
        .map(str::to_string)
        .collect()
}

/// What the clipboard holds, by type name. `Some(vec![])` is an empty clipboard: a tool ran
/// and reported nothing to list. `None` means no tool could be run, so nothing is known.
fn clipboard_types() -> Option<Vec<String>> {
    let candidates: &[(&str, &[&str])] = if is_wayland_session() {
        &[
            ("wl-paste", &["--list-types"]),
            ("xclip", &["-o", "-selection", "clipboard", "-t", "TARGETS"]),
        ]
    } else {
        &[
            ("xclip", &["-o", "-selection", "clipboard", "-t", "TARGETS"]),
            ("wl-paste", &["--list-types"]),
        ]
    };
    for (bin, args) in candidates {
        if let Ok(out) = Command::new(bin).args(*args).output() {
            return Some(if out.status.success() {
                parse_clipboard_types(&String::from_utf8_lossy(&out.stdout))
            } else {
                // Both tools exit non-zero when nothing is copied.
                Vec::new()
            });
        }
    }
    None
}

/// Empties the clipboard. Used to put back "nothing" after a probe that started from an empty
/// clipboard.
fn clear_clipboard() {
    let candidates: &[(&str, &[&str])] = if is_wayland_session() {
        &[("wl-copy", &["--clear"]), ("xsel", &["--clipboard", "--clear"])]
    } else {
        &[("xsel", &["--clipboard", "--clear"]), ("wl-copy", &["--clear"])]
    };
    for (bin, args) in candidates {
        if has_bin(bin)
            && Command::new(bin)
                .args(*args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        {
            return;
        }
    }
    // `xclip` has no clear; an empty string is the closest it can do.
    let _ = write_clipboard_only("");
}

/// How the probe tells a real copy from no copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProbeMode {
    /// Write [`PROBE_SENTINEL`] first; anything else afterwards is the selection.
    Sentinel,
    /// Write nothing; text that differs from what was there before is the selection.
    Compare,
}

/// What to do to the clipboard once the probe is over.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ProbeRestore {
    /// The clipboard was never changed, or holds something that cannot be put back.
    Leave,
    Text(String),
    Clear,
}

/// The sentinel is used only when it can be undone exactly: the clipboard is known to hold
/// plain text and nothing else. Over an image, a file list, or text that also carries HTML,
/// writing it would destroy formats these tools cannot restore (each can offer one type at a
/// time), so those are probed without writing. `previous` is the clipboard text, if any.
fn probe_mode(previous: Option<&str>, types: Option<&[String]>) -> ProbeMode {
    let has_text = previous.is_some_and(|t| !t.is_empty());
    let text_only = types.is_some_and(|ts| !ts.is_empty() && ts.iter().all(|t| is_plain_text_type(t)));
    if has_text && text_only {
        ProbeMode::Sentinel
    } else {
        ProbeMode::Compare
    }
}

/// The selection, given the clipboard text read after `Ctrl+C` (`copied`).
///
/// Without a sentinel on the clipboard, a selection identical to the text already there cannot
/// be told from no selection, and is reported as none. An empty clipboard beforehand is not
/// proof of no selection: any text afterwards was copied by the probe.
fn probe_selection(
    sentinel_written: bool,
    previous: Option<&str>,
    copied: Option<&str>,
) -> Option<String> {
    let copied = copied.filter(|t| !t.trim().is_empty())?;
    let unchanged = if sentinel_written {
        copied == PROBE_SENTINEL
    } else {
        previous.is_some_and(|p| p == copied)
    };
    (!unchanged).then(|| copied.to_string())
}

/// What to put back. `captured` is whether the probe copied a selection (so the app replaced
/// the clipboard); `types` is what the clipboard held beforehand.
fn probe_restore(
    sentinel_written: bool,
    captured: bool,
    previous: Option<&str>,
    types: Option<&[String]>,
) -> ProbeRestore {
    if !sentinel_written && !captured {
        return ProbeRestore::Leave;
    }
    match previous.filter(|t| !t.is_empty()) {
        Some(prev) => ProbeRestore::Text(prev.to_string()),
        // Known to have been empty: empty it again.
        None if types.is_some_and(|ts| ts.is_empty()) => ProbeRestore::Clear,
        // An image or other non-text content, now replaced by the app's own copy. It cannot
        // be put back with these tools, so the copied selection stays.
        None => ProbeRestore::Leave,
    }
}

/// Captures highlighted text using Linux PRIMARY selection first, falling back to Ctrl+C.
///
/// The fallback has to go through the clipboard. It leaves the clipboard as it found it when
/// nothing is selected, whatever it held. When a selection is copied, plain text is put back
/// and an empty clipboard is emptied again; an image or other non-text content is replaced by
/// the copied selection, because the app's own copy overwrites it and it cannot be restored.
pub fn capture_selection_text(expected_hwnd: isize) -> SelectionCapture {
    if !foreground_unchanged(expected_hwnd) {
        return SelectionCapture::WindowChanged;
    }
    if let Some(primary) = read_primary_selection() {
        return SelectionCapture::Text(primary);
    }

    let types = clipboard_types();
    // Some tools print nothing and exit 0 for an empty clipboard; that is not text.
    let previous = read_clipboard_text().filter(|t| !t.is_empty());
    let sentinel_written = probe_mode(previous.as_deref(), types.as_deref()) == ProbeMode::Sentinel
        && write_clipboard_only(PROBE_SENTINEL).is_ok();

    let copied = if send_ctrl_c() {
        thread::sleep(Duration::from_millis(120));
        read_clipboard_text()
    } else {
        None
    };
    let selection = probe_selection(sentinel_written, previous.as_deref(), copied.as_deref());

    match probe_restore(
        sentinel_written,
        selection.is_some(),
        previous.as_deref(),
        types.as_deref(),
    ) {
        ProbeRestore::Leave => {}
        ProbeRestore::Text(prev) => {
            let _ = write_clipboard_only(&prev);
        }
        ProbeRestore::Clear => clear_clipboard(),
    }

    match selection {
        Some(text) => SelectionCapture::Text(text),
        None => SelectionCapture::NothingSelected,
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

    fn types(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn clipboard_type_lists_drop_meta_entries() {
        // As printed by `xclip -o -selection clipboard -t TARGETS` for copied plain text.
        assert_eq!(
            parse_clipboard_types("TIMESTAMP\nTARGETS\nUTF8_STRING\nTEXT\n"),
            types(&["UTF8_STRING", "TEXT"])
        );
        // As printed by `wl-paste --list-types`.
        assert_eq!(
            parse_clipboard_types("text/plain;charset=utf-8\nSTRING\n"),
            types(&["text/plain;charset=utf-8", "STRING"])
        );
        assert!(parse_clipboard_types("TARGETS\n\n").is_empty());
    }

    #[test]
    fn the_sentinel_is_written_only_over_plain_text() {
        let empty: Vec<String> = Vec::new();
        let text = types(&["text/plain;charset=utf-8", "STRING", "UTF8_STRING"]);
        assert_eq!(probe_mode(Some("old"), Some(text.as_slice())), ProbeMode::Sentinel);

        // Empty clipboard, whether the text read says None or "".
        assert_eq!(probe_mode(None, Some(empty.as_slice())), ProbeMode::Compare);
        assert_eq!(probe_mode(Some(""), Some(empty.as_slice())), ProbeMode::Compare);
        // An image.
        assert_eq!(probe_mode(None, Some(types(&["image/png"]).as_slice())), ProbeMode::Compare);
        // Text that also carries formats that could not be put back.
        let rich = types(&["text/html", "text/plain"]);
        assert_eq!(probe_mode(Some("old"), Some(rich.as_slice())), ProbeMode::Compare);
        let files = types(&["text/uri-list", "x-special/gnome-copied-files", "text/plain"]);
        assert_eq!(probe_mode(Some("/a/b"), Some(files.as_slice())), ProbeMode::Compare);
        // Nothing known about the contents: do not write over them.
        assert_eq!(probe_mode(Some("old"), None), ProbeMode::Compare);
    }

    #[test]
    fn the_probe_tells_a_copy_from_no_copy() {
        // Sentinel on the clipboard.
        assert_eq!(probe_selection(true, Some("old"), Some("picked")), Some("picked".to_string()));
        assert_eq!(probe_selection(true, Some("old"), Some("old")), Some("old".to_string()));
        assert_eq!(probe_selection(true, Some("old"), Some(PROBE_SENTINEL)), None);

        // Nothing written. An empty clipboard beforehand does not mean nothing is selected.
        assert_eq!(probe_selection(false, None, Some("picked")), Some("picked".to_string()));
        assert_eq!(probe_selection(false, None, None), None);
        assert_eq!(probe_selection(false, None, Some("  \n")), None);
        // The text that was already there is not a selection (this is also the case where the
        // sentinel could not be written).
        assert_eq!(probe_selection(false, Some("old"), Some("old")), None);
        assert_eq!(probe_selection(false, Some("old"), Some("picked")), Some("picked".to_string()));
        // `Ctrl+C` could not be sent, so nothing was read.
        assert_eq!(probe_selection(true, Some("old"), None), None);
    }

    #[test]
    fn the_probe_puts_back_what_it_can_and_touches_nothing_otherwise() {
        let empty: Vec<String> = Vec::new();
        let text = types(&["UTF8_STRING"]);
        let image = types(&["image/png"]);
        let rich = types(&["text/html", "text/plain"]);

        // Sentinel written: the old text goes back whether or not anything was copied.
        assert_eq!(
            probe_restore(true, false, Some("old"), Some(text.as_slice())),
            ProbeRestore::Text("old".to_string())
        );
        assert_eq!(
            probe_restore(true, true, Some("old"), Some(text.as_slice())),
            ProbeRestore::Text("old".to_string())
        );

        // Nothing written and nothing copied: the clipboard was never changed. This is the
        // case that used to leave the sentinel behind, or destroy an image.
        assert_eq!(probe_restore(false, false, None, Some(empty.as_slice())), ProbeRestore::Leave);
        assert_eq!(probe_restore(false, false, None, Some(image.as_slice())), ProbeRestore::Leave);
        assert_eq!(probe_restore(false, false, Some("old"), Some(rich.as_slice())), ProbeRestore::Leave);

        // A selection was copied by the app.
        assert_eq!(probe_restore(false, true, None, Some(empty.as_slice())), ProbeRestore::Clear);
        assert_eq!(
            probe_restore(false, true, Some("old"), Some(rich.as_slice())),
            ProbeRestore::Text("old".to_string())
        );
        // An image cannot be put back; nor can contents nothing is known about.
        assert_eq!(probe_restore(false, true, None, Some(image.as_slice())), ProbeRestore::Leave);
        assert_eq!(probe_restore(false, true, None, None), ProbeRestore::Leave);
    }
}
