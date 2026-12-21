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

/// True if a type-list tool's error output says the clipboard is empty, as opposed to the
/// query failing (no display, no compositor). Both cases exit non-zero.
fn reports_empty_clipboard(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    // `wl-paste`: "Nothing is copied". `xclip`: "Error: target TARGETS not available".
    lower.contains("nothing is copied") || lower.contains("target targets not available")
}

/// What the clipboard holds, by type name. `Some(vec![])` is a clipboard a tool reported as
/// empty. `None` means nothing is known: no tool ran, or every one failed for another reason.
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
            if out.status.success() {
                return Some(parse_clipboard_types(&String::from_utf8_lossy(&out.stdout)));
            }
            if reports_empty_clipboard(&String::from_utf8_lossy(&out.stderr)) {
                return Some(Vec::new());
            }
            // A failed query: try the next tool.
        }
    }
    None
}

/// A type list that contradicts the text read is not trusted: "empty" alongside text that
/// was just read means the list came from a tool looking at the wrong clipboard.
fn trusted_types(types: Option<Vec<String>>, previous: Option<&str>) -> Option<Vec<String>> {
    match types {
        Some(ts) if ts.is_empty() && previous.is_some() => None,
        other => other,
    }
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

/// What the probe found.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Probe {
    Selected(String),
    Nothing,
    /// There is text on the clipboard, but no evidence either way that `Ctrl+C` put it there.
    Unclear,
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
    let text_only =
        types.is_some_and(|ts| !ts.is_empty() && ts.iter().all(|t| is_plain_text_type(t)));
    if has_text && text_only {
        ProbeMode::Sentinel
    } else {
        ProbeMode::Compare
    }
}

/// What the probe found, given the clipboard text before (`previous`), the types it held
/// before, and the text read after `Ctrl+C` (`copied`).
///
/// Text counts as the selection only with evidence that the app just copied it:
/// - the sentinel was on the clipboard and is gone;
/// - or the text differs from the text that was there;
/// - or the clipboard is known to have held no text at all (empty, or only an image).
///
/// Anything else is [`Probe::Unclear`], never a selection: the same text as before may be a
/// fresh copy or no copy, and text appearing after a failed first read may have been there
/// all along. The caller must not treat that as "nothing selected" either.
fn probe_selection(
    sentinel_written: bool,
    previous: Option<&str>,
    types: Option<&[String]>,
    copied: Option<&str>,
) -> Probe {
    let Some(copied) = copied.filter(|t| !t.trim().is_empty()) else {
        return Probe::Nothing;
    };
    if sentinel_written {
        return if copied == PROBE_SENTINEL {
            Probe::Nothing
        } else {
            Probe::Selected(copied.to_string())
        };
    }
    match previous {
        Some(prev) if prev != copied => Probe::Selected(copied.to_string()),
        Some(_) => Probe::Unclear,
        None if types.is_some_and(|ts| !ts.iter().any(|t| is_plain_text_type(t))) => {
            Probe::Selected(copied.to_string())
        }
        None => Probe::Unclear,
    }
}

/// What to put back, from the same inputs. It depends on whether the clipboard text changed,
/// not on whether a usable selection was read: a copy of only whitespace is undone too.
fn probe_restore(
    sentinel_written: bool,
    previous: Option<&str>,
    types: Option<&[String]>,
    copied: Option<&str>,
) -> ProbeRestore {
    let changed = sentinel_written || copied.is_some_and(|c| Some(c) != previous);
    if !changed {
        return ProbeRestore::Leave;
    }
    match previous {
        Some(prev) => ProbeRestore::Text(prev.to_string()),
        // Known to have been empty: empty it again.
        None if types.is_some_and(|ts| ts.is_empty()) => ProbeRestore::Clear,
        // An image or other non-text content, now replaced by the app's own copy. It cannot
        // be put back with these tools, so the copied text stays. Likewise when nothing is
        // known about what was there.
        None => ProbeRestore::Leave,
    }
}

/// Captures highlighted text using Linux PRIMARY selection first, falling back to Ctrl+C.
///
/// The fallback has to go through the clipboard. It leaves the clipboard as it found it when
/// nothing is selected, whatever it held. When a selection is copied, plain text is put back
/// and an empty clipboard is emptied again; an image or other non-text content is replaced by
/// the copied selection, because the app's own copy overwrites it and it cannot be restored.
///
/// Returns [`SelectionCapture::Unclear`] when it cannot tell whether the text on the clipboard
/// was copied by the probe (see [`probe_selection`]).
pub fn capture_selection_text(expected_hwnd: isize) -> SelectionCapture {
    if !foreground_unchanged(expected_hwnd) {
        return SelectionCapture::WindowChanged;
    }
    if let Some(primary) = read_primary_selection() {
        return SelectionCapture::Text(primary);
    }

    // Some tools print nothing and exit 0 for an empty clipboard; that is not text.
    let previous = read_clipboard_text().filter(|t| !t.is_empty());
    let types = trusted_types(clipboard_types(), previous.as_deref());
    let sentinel_written = probe_mode(previous.as_deref(), types.as_deref()) == ProbeMode::Sentinel
        && write_clipboard_only(PROBE_SENTINEL).is_ok();

    // The clipboard text after the probe. If `Ctrl+C` could not be sent, it is whatever was
    // there before it: the sentinel, or the previous text.
    let sent = send_ctrl_c();
    let copied = if sent {
        thread::sleep(Duration::from_millis(120));
        read_clipboard_text()
    } else if sentinel_written {
        Some(PROBE_SENTINEL.to_string())
    } else {
        previous.clone()
    };
    let found = if sent {
        probe_selection(
            sentinel_written,
            previous.as_deref(),
            types.as_deref(),
            copied.as_deref(),
        )
    } else {
        // No keystroke went out, so nothing can have been copied.
        Probe::Nothing
    };

    let restore = probe_restore(
        sentinel_written,
        previous.as_deref(),
        types.as_deref(),
        copied.as_deref(),
    );
    // Undo only the probe's own state. If the clipboard no longer holds what was read after
    // `Ctrl+C`, another copy has landed since and it is left alone. This is a check just
    // before the write, not a lock; a copy in the instant between the two is still lost.
    if restore != ProbeRestore::Leave && read_clipboard_text() == copied {
        match restore {
            ProbeRestore::Leave => {}
            ProbeRestore::Text(prev) => {
                let _ = write_clipboard_only(&prev);
            }
            ProbeRestore::Clear => clear_clipboard(),
        }
    }

    match found {
        Probe::Selected(text) => SelectionCapture::Text(text),
        Probe::Nothing => SelectionCapture::NothingSelected,
        Probe::Unclear => SelectionCapture::Unclear,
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
    fn an_empty_clipboard_is_told_from_a_failed_query() {
        assert!(reports_empty_clipboard("Nothing is copied\n"));
        assert!(reports_empty_clipboard("Error: target TARGETS not available\n"));
        assert!(!reports_empty_clipboard("Failed to connect to a Wayland server\n"));
        assert!(!reports_empty_clipboard("Error: Can't open display: (null)\n"));
        assert!(!reports_empty_clipboard(""));

        // "Empty" next to text that was just read is not believed.
        assert_eq!(trusted_types(Some(Vec::new()), Some("old")), None);
        assert_eq!(trusted_types(Some(Vec::new()), None), Some(Vec::new()));
        let text = types(&["UTF8_STRING"]);
        assert_eq!(trusted_types(Some(text.clone()), Some("old")), Some(text));
        assert_eq!(trusted_types(None, None), None);
    }

    #[test]
    fn text_is_a_selection_only_with_evidence_it_was_just_copied() {
        let empty: Vec<String> = Vec::new();
        let text = types(&["UTF8_STRING"]);
        let image = types(&["image/png"]);
        let rich = types(&["text/html", "text/plain"]);
        let picked = Probe::Selected("picked".to_string());

        // Sentinel on the clipboard.
        assert_eq!(probe_selection(true, Some("old"), Some(text.as_slice()), Some("picked")), picked);
        assert_eq!(
            probe_selection(true, Some("old"), Some(text.as_slice()), Some("old")),
            Probe::Selected("old".to_string())
        );
        assert_eq!(
            probe_selection(true, Some("old"), Some(text.as_slice()), Some(PROBE_SENTINEL)),
            Probe::Nothing
        );
        assert_eq!(probe_selection(true, Some("old"), Some(text.as_slice()), None), Probe::Nothing);

        // No sentinel, text was there: different text is a copy; the same text proves nothing.
        assert_eq!(probe_selection(false, Some("old"), Some(rich.as_slice()), Some("picked")), picked);
        assert_eq!(
            probe_selection(false, Some("old"), Some(rich.as_slice()), Some("old")),
            Probe::Unclear
        );
        // (Also the case where the sentinel should have been written and could not be.)
        assert_eq!(
            probe_selection(false, Some("old"), Some(text.as_slice()), Some("old")),
            Probe::Unclear
        );

        // No text before, and known so: an empty clipboard is not proof of no selection.
        assert_eq!(probe_selection(false, None, Some(empty.as_slice()), Some("picked")), picked);
        assert_eq!(probe_selection(false, None, Some(image.as_slice()), Some("picked")), picked);
        assert_eq!(probe_selection(false, None, Some(image.as_slice()), None), Probe::Nothing);
        assert_eq!(
            probe_selection(false, None, Some(empty.as_slice()), Some("  \n")),
            Probe::Nothing
        );

        // No text was read before, but text may have been there (the read failed, or nothing
        // is known): what is read afterwards is not handed on as a selection.
        assert_eq!(
            probe_selection(false, None, Some(text.as_slice()), Some("already there")),
            Probe::Unclear
        );
        assert_eq!(probe_selection(false, None, None, Some("already there")), Probe::Unclear);
    }

    #[test]
    fn the_probe_puts_back_what_it_can_and_touches_nothing_otherwise() {
        let empty: Vec<String> = Vec::new();
        let text = types(&["UTF8_STRING"]);
        let image = types(&["image/png"]);
        let rich = types(&["text/html", "text/plain"]);
        let old = ProbeRestore::Text("old".to_string());

        // Sentinel written: the old text goes back whether or not anything was copied.
        assert_eq!(probe_restore(true, Some("old"), Some(text.as_slice()), Some(PROBE_SENTINEL)), old);
        assert_eq!(probe_restore(true, Some("old"), Some(text.as_slice()), Some("picked")), old);
        assert_eq!(probe_restore(true, Some("old"), Some(text.as_slice()), None), old);

        // Nothing written and the text did not change: the clipboard is left alone. This is
        // the case that used to leave the sentinel behind, or destroy an image.
        assert_eq!(probe_restore(false, None, Some(empty.as_slice()), None), ProbeRestore::Leave);
        assert_eq!(probe_restore(false, None, Some(image.as_slice()), None), ProbeRestore::Leave);
        assert_eq!(
            probe_restore(false, Some("old"), Some(rich.as_slice()), Some("old")),
            ProbeRestore::Leave
        );

        // The app copied something.
        assert_eq!(
            probe_restore(false, None, Some(empty.as_slice()), Some("picked")),
            ProbeRestore::Clear
        );
        assert_eq!(probe_restore(false, Some("old"), Some(rich.as_slice()), Some("picked")), old);
        // Also when what it copied is not a usable selection.
        assert_eq!(probe_restore(false, Some("old"), Some(rich.as_slice()), Some("  \n")), old);
        assert_eq!(
            probe_restore(false, None, Some(empty.as_slice()), Some(" ")),
            ProbeRestore::Clear
        );
        // An image cannot be put back; nor can contents nothing is known about.
        assert_eq!(
            probe_restore(false, None, Some(image.as_slice()), Some("picked")),
            ProbeRestore::Leave
        );
        assert_eq!(probe_restore(false, None, None, Some("picked")), ProbeRestore::Leave);
    }
}
