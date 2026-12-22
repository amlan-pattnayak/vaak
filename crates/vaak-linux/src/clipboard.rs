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

/// Counts vaak's own successful clipboard writes. A paste's delayed restore captures the count
/// after its write and gives up if it has moved: something vaak wrote later (a recovery copy
/// for the user, another paste) must not be replaced, even when its text is the same.
static CLIPBOARD_WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Held for each of vaak's clipboard writes, and by a paste's delayed restore across its
/// check and its write. Without it a write could land between the two: the restore would
/// see the old count, then replace what was just written.
static CLIPBOARD_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn clipboard_lock() -> std::sync::MutexGuard<'static, ()> {
    // The guard protects no data, so a panic in another holder leaves nothing to distrust.
    CLIPBOARD_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn clipboard_writes() -> u64 {
    CLIPBOARD_WRITES.load(std::sync::atomic::Ordering::SeqCst)
}

/// Whether a paste's delayed restore should still put the old clipboard back: only if vaak
/// has written nothing since that paste (`writes_then == writes_now`) and the clipboard still
/// holds the pasted text (so the user or an app has not copied something else).
fn restore_still_wanted(
    writes_then: u64,
    writes_now: u64,
    clipboard: Option<&str>,
    pasted: &str,
) -> bool {
    writes_then == writes_now && clipboard == Some(pasted)
}

/// Writes UTF-8 text to the Linux clipboard (`wl-copy` on Wayland, `xclip`/`xsel` on X11).
pub fn write_clipboard_only(text: &str) -> Result<()> {
    write_clipboard_counted(text).map(|_| ())
}

/// [`write_clipboard_only`], returning the write count this write produced, read while the
/// lock is still held so that it names this write and no later one.
fn write_clipboard_counted(text: &str) -> Result<u64> {
    let _guard = clipboard_lock();
    write_clipboard_unlocked(text)
}

/// The write itself. The caller holds [`clipboard_lock`].
fn write_clipboard_unlocked(text: &str) -> Result<u64> {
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

    write_clipboard_with_candidates(text, candidates)?;
    Ok(CLIPBOARD_WRITES.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1)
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

/// True if `wl-paste`'s error output says nothing is copied. On Wayland that means there is
/// no offer at all, so the clipboard is empty.
fn says_nothing_is_copied(stderr: &str) -> bool {
    stderr.to_ascii_lowercase().contains("nothing is copied")
}

/// True if `xclip`'s error output says the TARGETS query got no answer. That happens for an
/// empty clipboard, and also when the clipboard's owner refuses the query, so on its own it
/// proves nothing about the contents.
fn says_targets_unavailable(stderr: &str) -> bool {
    stderr.to_ascii_lowercase().contains("target targets not available")
}

/// Whether a failed type-list query shows the clipboard to be empty. `xclip`'s message counts
/// only when the X server also says the clipboard has no owner (`clipboard_unowned`), which
/// rules out an owner that refused the query. Anything else is a failed query: unknown.
fn confirms_empty_clipboard(stderr: &str, clipboard_unowned: impl FnOnce() -> Option<bool>) -> bool {
    says_nothing_is_copied(stderr)
        || (says_targets_unavailable(stderr) && clipboard_unowned() == Some(true))
}

/// Asks the X server whether the CLIPBOARD selection has no owner, i.e. is empty. `None` if
/// the server cannot be asked.
#[cfg(target_os = "linux")]
fn x11_clipboard_unowned() -> Option<bool> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::ConnectionExt;

    let (conn, _) = x11rb::connect(None).ok()?;
    let clipboard = conn.intern_atom(false, b"CLIPBOARD").ok()?.reply().ok()?.atom;
    let owner = conn.get_selection_owner(clipboard).ok()?.reply().ok()?.owner;
    Some(owner == x11rb::NONE)
}

#[cfg(not(target_os = "linux"))]
fn x11_clipboard_unowned() -> Option<bool> {
    None
}

/// What the clipboard offers, by type name. `Some(vec![])` means the clipboard is shown to be
/// empty (see [`confirms_empty_clipboard`]). `None` means nothing is known: no tool ran, or
/// every query failed or was refused.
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
            let stderr = String::from_utf8_lossy(&out.stderr);
            if confirms_empty_clipboard(&stderr, x11_clipboard_unowned) {
                return Some(Vec::new());
            }
            // A failed or refused query: try the next tool.
        }
    }
    None
}

/// A type list that contradicts the text read is not trusted: "empty" alongside non-empty
/// text that was just read means the list came from a tool looking elsewhere.
fn trusted_types(types: Option<Vec<String>>, previous: Option<&str>) -> Option<Vec<String>> {
    match types {
        Some(ts) if ts.is_empty() && previous.is_some_and(|t| !t.is_empty()) => None,
        other => other,
    }
}

/// True if a type list was obtained and offers no plain text.
fn known_to_hold_no_text(types: Option<&[String]>) -> bool {
    types.is_some_and(|ts| !ts.iter().any(|t| is_plain_text_type(t)))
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
    /// No evidence either way: there is text that `Ctrl+C` may or may not have put there, or
    /// the clipboard could not be read after it.
    Unclear,
}

/// The sentinel is used only when it can be undone exactly: the clipboard is known to hold
/// non-empty plain text and nothing else. Over an image, a file list, or text that also
/// carries HTML, writing it would destroy formats these tools cannot restore (each can offer
/// one type at a time), so those are probed without writing. `previous` is the clipboard
/// text, if a read succeeded.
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

/// What the probe found. `previous` and `types` describe the clipboard before `Ctrl+C`;
/// `copied` is the text read after it, and `types_after` the types offered after it (only
/// consulted when that read returned nothing).
///
/// Text counts as the selection only with evidence that the app just copied it:
/// - the sentinel was on the clipboard and is gone;
/// - or the text differs from the text read before (an empty string counts as read);
/// - or no text could be read before and the clipboard is known to have offered none.
///
/// "Nothing selected" likewise needs evidence: the sentinel is still there, the text read is
/// blank, or the clipboard verifiably offers no text. Everything else is [`Probe::Unclear`]:
/// the same text as before may be a fresh copy or no copy, text appearing after a failed
/// first read may have been there all along, and a failed read afterwards says nothing.
fn probe_selection(
    sentinel_written: bool,
    previous: Option<&str>,
    types: Option<&[String]>,
    copied: Option<&str>,
    types_after: Option<&[String]>,
) -> Probe {
    let Some(copied) = copied else {
        // No text could be read. That is "nothing copied" only if the clipboard is known to
        // offer no text now; otherwise the read failed.
        return if known_to_hold_no_text(types_after) {
            Probe::Nothing
        } else {
            Probe::Unclear
        };
    };
    if copied.trim().is_empty() {
        return Probe::Nothing;
    }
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
        None if known_to_hold_no_text(types) => Probe::Selected(copied.to_string()),
        None => Probe::Unclear,
    }
}

/// The text to put back, if any. It depends on whether the clipboard text changed, not on
/// whether a usable selection was read: a copy of only whitespace is undone too.
///
/// Only text that was read before can be put back. If none was (an empty clipboard, an image,
/// a failed read), whatever the app copied stays: nothing is cleared, because none of these
/// states can be confirmed well enough to justify deleting what is there now.
fn probe_restore(
    sentinel_written: bool,
    previous: Option<&str>,
    copied: Option<&str>,
) -> Option<String> {
    let changed = sentinel_written || copied.is_some_and(|c| Some(c) != previous);
    if changed {
        previous.map(str::to_string)
    } else {
        None
    }
}

/// Captures highlighted text using Linux PRIMARY selection first, falling back to Ctrl+C.
///
/// The fallback has to go through the clipboard. With nothing selected it leaves the
/// clipboard as it found it, whatever it held. When the app copies a selection, text that was
/// there is put back; an empty clipboard, or an image or other non-text content, ends up
/// holding the copied selection, because the app's own copy replaces it and there is nothing
/// these tools can put back.
///
/// Returns [`SelectionCapture::Unclear`] when it cannot tell whether text is selected (see
/// [`probe_selection`]).
pub fn capture_selection_text(expected_hwnd: isize) -> SelectionCapture {
    if !foreground_unchanged(expected_hwnd) {
        return SelectionCapture::WindowChanged;
    }
    if let Some(primary) = read_primary_selection() {
        return SelectionCapture::Text(primary);
    }

    // `Some("")` is kept: a successful read of empty text is knowledge that a failed read
    // (`None`) is not.
    let previous = read_clipboard_text();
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
        // Only needed to tell "no text there" from "could not read".
        let types_after = if copied.is_none() { clipboard_types() } else { None };
        probe_selection(
            sentinel_written,
            previous.as_deref(),
            types.as_deref(),
            copied.as_deref(),
            types_after.as_deref(),
        )
    } else {
        // No keystroke went out, so nothing can have been copied.
        Probe::Nothing
    };

    // Undo only the probe's own state. If the clipboard no longer holds what was read after
    // `Ctrl+C`, another copy has landed since and it is left alone. This is a check just
    // before the write, not a lock; a copy in the instant between the two is still lost.
    if let Some(prev) = probe_restore(sentinel_written, previous.as_deref(), copied.as_deref()) {
        if read_clipboard_text() == copied {
            let _ = write_clipboard_only(&prev);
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

/// True if the app a command was aimed at (`ctx`) is still in front: the same window, or
/// another window of the same process (see [`vaak_core::ports::same_target_app`]).
///
/// Passes when the start window was not known, and when the window in front cannot be
/// read now (a compositor that does not report it): with nothing to compare, the command
/// runs as it always has there.
pub fn target_app_in_front(ctx: &TargetContext) -> bool {
    app_in_front(ctx.hwnd, ctx.pid)
}

/// The lenient check behind [`target_app_in_front`]: passes if either side is not known.
/// Only for the app a command was spoken in; a window the command named itself is checked
/// with `context::known_app_in_front`, where "cannot tell" is a no.
fn app_in_front(hwnd: isize, pid: u32) -> bool {
    if hwnd == 0 {
        return true;
    }
    match crate::context::query_active_window() {
        Some(front) if front.handle != 0 => {
            vaak_core::ports::same_target_app(hwnd, pid, front.handle, front.pid)
        }
        _ => true,
    }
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
        let writes_then = write_clipboard_counted(text)?;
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
                    // One lock across the check and the write: a recovery copy either
                    // finishes first (and the count shows it) or waits until this is done.
                    let _guard = clipboard_lock();
                    if restore_still_wanted(
                        writes_then,
                        clipboard_writes(),
                        read_clipboard_text().as_deref(),
                        &expected,
                    ) {
                        let _ = write_clipboard_unlocked(&prev);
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
    fn a_paste_restore_gives_way_to_anything_vaak_wrote_after_it() {
        // Nothing written since, clipboard still holds the pasted text: restore.
        assert!(restore_still_wanted(4, 4, Some("P"), "P"));
        // A recovery copy of the same text was made after the paste: leave it.
        assert!(!restore_still_wanted(4, 5, Some("P"), "P"));
        // The user copied something else, or the clipboard cannot be read: leave it.
        assert!(!restore_still_wanted(4, 4, Some("other"), "P"));
        assert!(!restore_still_wanted(4, 4, None, "P"));
    }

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
    fn an_empty_clipboard_is_told_from_a_failed_or_refused_query() {
        let unasked = || -> Option<bool> { panic!("the X server is asked only for xclip's message") };
        // wl-paste: no offer at all.
        assert!(confirms_empty_clipboard("Nothing is copied\n", unasked));
        // Failed queries.
        assert!(!confirms_empty_clipboard("Failed to connect to a Wayland server\n", unasked));
        assert!(!confirms_empty_clipboard("Error: Can't open display: (null)\n", unasked));
        assert!(!confirms_empty_clipboard("", unasked));

        // xclip's message alone proves nothing: an owner may have refused the query. It
        // counts only when the X server says nobody owns the clipboard.
        let xclip = "Error: target TARGETS not available\n";
        assert!(confirms_empty_clipboard(xclip, || Some(true)));
        assert!(!confirms_empty_clipboard(xclip, || Some(false)));
        assert!(!confirms_empty_clipboard(xclip, || None));

        // "Empty" next to non-empty text that was just read is not believed.
        assert_eq!(trusted_types(Some(Vec::new()), Some("old")), None);
        assert_eq!(trusted_types(Some(Vec::new()), None), Some(Vec::new()));
        assert_eq!(trusted_types(Some(Vec::new()), Some("")), Some(Vec::new()));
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
        let sel = |sentinel, previous, types: &Vec<String>, copied| {
            probe_selection(sentinel, previous, Some(types.as_slice()), copied, None)
        };

        // Sentinel on the clipboard.
        assert_eq!(sel(true, Some("old"), &text, Some("picked")), picked);
        assert_eq!(sel(true, Some("old"), &text, Some("old")), Probe::Selected("old".to_string()));
        assert_eq!(sel(true, Some("old"), &text, Some(PROBE_SENTINEL)), Probe::Nothing);

        // No sentinel, text was there: different text is a copy; the same text proves nothing.
        assert_eq!(sel(false, Some("old"), &rich, Some("picked")), picked);
        assert_eq!(sel(false, Some("old"), &rich, Some("old")), Probe::Unclear);
        // (Also the case where the sentinel should have been written and could not be.)
        assert_eq!(sel(false, Some("old"), &text, Some("old")), Probe::Unclear);

        // An empty string that was read successfully is knowledge too.
        assert_eq!(sel(false, Some(""), &text, Some("picked")), picked);
        assert_eq!(sel(false, Some(""), &empty, Some("picked")), picked);

        // No text could be read before, and the clipboard offered none: a clipboard that
        // started empty is not proof of no selection.
        assert_eq!(sel(false, None, &empty, Some("picked")), picked);
        assert_eq!(sel(false, None, &image, Some("picked")), picked);
        assert_eq!(sel(false, None, &empty, Some("  \n")), Probe::Nothing);

        // No text was read before, but text may have been there (the read failed, or nothing
        // is known): what is read afterwards is not handed on as a selection.
        assert_eq!(sel(false, None, &text, Some("already there")), Probe::Unclear);
        assert_eq!(
            probe_selection(false, None, None, Some("already there"), None),
            Probe::Unclear
        );
    }

    #[test]
    fn a_failed_read_after_the_copy_is_not_nothing_selected() {
        let empty: Vec<String> = Vec::new();
        let text = types(&["UTF8_STRING"]);
        let image = types(&["image/png"]);
        let after = |previous, types: &Vec<String>, types_after: Option<&Vec<String>>| {
            probe_selection(
                false,
                previous,
                Some(types.as_slice()),
                None,
                types_after.map(|t| t.as_slice()),
            )
        };

        // Nothing readable, and the clipboard verifiably offers no text: nothing was copied.
        assert_eq!(after(None, &empty, Some(&empty)), Probe::Nothing);
        assert_eq!(after(None, &image, Some(&image)), Probe::Nothing);
        // Text is offered but could not be read, or nothing is known: the read failed, and
        // there may be a selection the words must not be typed over.
        assert_eq!(after(None, &empty, Some(&text)), Probe::Unclear);
        assert_eq!(after(Some("old"), &text, None), Probe::Unclear);
        assert_eq!(after(None, &empty, None), Probe::Unclear);
        // A refused TARGETS query is "unknown" before and after (`clipboard_types` returns
        // `None` for it), so a failed read is never taken for "nothing selected".
        assert_eq!(probe_selection(false, None, None, None, None), Probe::Unclear);
        // And text that then appears is not taken for a selection either.
        assert_eq!(probe_selection(false, None, None, Some("picked"), None), Probe::Unclear);
        // The same with the sentinel written.
        assert_eq!(
            probe_selection(true, Some("old"), Some(text.as_slice()), None, None),
            Probe::Unclear
        );
        assert_eq!(
            probe_selection(true, Some("old"), Some(text.as_slice()), None, Some(image.as_slice())),
            Probe::Nothing
        );
    }

    #[test]
    fn the_probe_puts_back_text_it_read_and_touches_nothing_otherwise() {
        let old = Some("old".to_string());

        // Sentinel written: the old text goes back whether or not anything was copied.
        assert_eq!(probe_restore(true, Some("old"), Some(PROBE_SENTINEL)), old);
        assert_eq!(probe_restore(true, Some("old"), Some("picked")), old);
        assert_eq!(probe_restore(true, Some("old"), None), old);

        // Nothing written and the text did not change: the clipboard is left alone. This is
        // the case that used to leave the sentinel behind, or destroy an image.
        assert_eq!(probe_restore(false, None, None), None);
        assert_eq!(probe_restore(false, Some("old"), Some("old")), None);
        assert_eq!(probe_restore(false, Some(""), Some("")), None);

        // The app copied something: text that was read before goes back.
        assert_eq!(probe_restore(false, Some("old"), Some("picked")), old);
        assert_eq!(probe_restore(false, Some(""), Some("picked")), Some(String::new()));
        // Also when what it copied is not a usable selection.
        assert_eq!(probe_restore(false, Some("old"), Some("  \n")), old);

        // No text was read before (empty, an image, a failed read): there is nothing to put
        // back, and nothing is cleared.
        assert_eq!(probe_restore(false, None, Some("picked")), None);
    }
}
