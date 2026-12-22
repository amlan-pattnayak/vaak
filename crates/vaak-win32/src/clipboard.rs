#[cfg(windows)]
use std::ffi::OsStr;
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
#[cfg(windows)]
use std::ptr;
#[cfg(windows)]
use std::thread;
#[cfg(windows)]
use std::time::Duration;

#[cfg(windows)]
use anyhow::{anyhow, Result};
#[cfg(windows)]
use vaak_core::ports::{InjectOutcome, TargetContext, TargetKind, TextInjector};
#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
#[cfg(windows)]
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
#[cfg(windows)]
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_C,
    VK_CONTROL, VK_RETURN, VK_SHIFT, VK_V,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

#[cfg(windows)]
use crate::{CF_CAN_INCLUDE_HISTORY, CF_CAN_UPLOAD_CLOUD, CF_EXCLUDE_MONITOR};

#[cfg(windows)]
const CF_UNICODETEXT: u32 = 13;
#[cfg(windows)]
const MAX_SNAPSHOT_BYTES: usize = 5 * 1024 * 1024;

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
unsafe fn open_clipboard_retry() -> Result<()> {
    for _ in 0..10 {
        if OpenClipboard(HWND(ptr::null_mut())).is_ok() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(10));
    }
    Err(anyhow!("failed to open Windows clipboard after retries"))
}

#[cfg(windows)]
unsafe fn snapshot_clipboard_text() -> Option<String> {
    let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
    let hglobal = HGLOBAL(handle.0);
    let size = GlobalSize(hglobal);
    if size == 0 || size > MAX_SNAPSHOT_BYTES {
        return None;
    }
    let ptr = GlobalLock(hglobal) as *const u16;
    if ptr.is_null() {
        return None;
    }
    let max_u16 = size / 2;
    let slice = std::slice::from_raw_parts(ptr, max_u16);
    let len = slice.iter().position(|&c| c == 0).unwrap_or(max_u16);
    let text = String::from_utf16_lossy(&slice[..len]);
    let _ = GlobalUnlock(hglobal);
    Some(text)
}

/// Copies `bytes` into a new moveable global memory block. The caller owns the block until
/// `set_clipboard_global` hands it to the clipboard. If it can't be filled, it is freed here.
#[cfg(windows)]
unsafe fn write_global_bytes(bytes: &[u8]) -> Result<HGLOBAL> {
    let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
    let dst = GlobalLock(hmem) as *mut u8;
    if dst.is_null() {
        let _ = GlobalFree(hmem);
        return Err(anyhow!("GlobalLock returned null"));
    }
    ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
    let _ = GlobalUnlock(hmem);
    Ok(hmem)
}

/// Hands `hmem` to the clipboard as `format`. Windows owns the block only if this succeeds,
/// so it is freed here on failure (and must never be freed by the caller after success).
#[cfg(windows)]
unsafe fn set_clipboard_global(format: u32, hmem: HGLOBAL) -> Result<()> {
    if let Err(e) = SetClipboardData(format, HANDLE(hmem.0)) {
        let _ = GlobalFree(hmem);
        return Err(e.into());
    }
    Ok(())
}

/// Replaces the clipboard's contents with `text`. The clipboard must already be open.
/// The text block is allocated before `EmptyClipboard`, so an allocation failure leaves the
/// clipboard untouched; only a failed `SetClipboardData` can leave it empty (see `write_or_restore`).
#[cfg(windows)]
unsafe fn write_clipboard_with_exclusions(text: &str, exclude_history: bool) -> Result<()> {
    let wide = to_wide_null(text);
    let byte_slice = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
    let h_text = write_global_bytes(byte_slice)?;
    if let Err(e) = EmptyClipboard() {
        let _ = GlobalFree(h_text);
        return Err(e.into());
    }
    set_clipboard_global(CF_UNICODETEXT, h_text)?;

    if exclude_history {
        let zero_dword = 0u32.to_le_bytes();
        for name in [CF_EXCLUDE_MONITOR, CF_CAN_INCLUDE_HISTORY, CF_CAN_UPLOAD_CLOUD] {
            let wname = to_wide_null(name);
            let fmt = RegisterClipboardFormatW(PCWSTR(wname.as_ptr()));
            if fmt != 0 {
                if let Ok(h_flag) = write_global_bytes(&zero_dword) {
                    let _ = set_clipboard_global(fmt, h_flag);
                }
            }
        }
    }
    Ok(())
}

/// Writes `text` like `write_clipboard_with_exclusions`. If the write fails *and* left the
/// clipboard without text (it was emptied, then `SetClipboardData` failed), puts `previous` back
/// so a failed paste never wipes what the user had copied. The clipboard must already be open,
/// which keeps other apps out between the failure and the restore. An untouched clipboard is not
/// rewritten, so its other formats (HTML, RTF, images) survive. The restore uses
/// `exclude_history = false`, the same as the delayed restore in `inject`.
#[cfg(windows)]
unsafe fn write_or_restore(text: &str, exclude_history: bool, previous: Option<&str>) -> Result<()> {
    let res = write_clipboard_with_exclusions(text, exclude_history);
    if res.is_err() {
        if let Some(prev) = previous {
            if snapshot_clipboard_text().is_none() {
                let _ = write_clipboard_with_exclusions(prev, false);
            }
        }
    }
    res
}

#[cfg(windows)]
fn key_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if key_up {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

#[cfg(windows)]
fn send_single(vk: VIRTUAL_KEY, key_up: bool) -> u32 {
    let input = [key_input(vk, key_up)];
    unsafe { SendInput(&input, std::mem::size_of::<INPUT>() as i32) }
}

#[cfg(windows)]
fn send_paste_chord(terminal_wsl: bool) -> u32 {
    // Small settle delay after CloseClipboard so WinUI3 Notepad / WezTerm sees the new clipboard.
    thread::sleep(Duration::from_millis(25));
    let mut total = send_single(VK_CONTROL, false);
    if terminal_wsl {
        total += send_single(VK_SHIFT, false);
    }
    thread::sleep(Duration::from_millis(15));
    total += send_single(VK_V, false);
    thread::sleep(Duration::from_millis(15));
    total += send_single(VK_V, true);
    thread::sleep(Duration::from_millis(15));
    if terminal_wsl {
        total += send_single(VK_SHIFT, true);
    }
    total += send_single(VK_CONTROL, true);
    total
}

/// Presses Enter after a paste, for "Press Enter after pasting" (`general.dictate_and_send`).
/// Only called once the paste chord went out (Ctrl/Shift already released). `paste_hwnd` is the
/// window that was in front when the chord was sent; if another window is in front by now, no
/// Enter is pressed, so it never submits something in an app the text didn't go to.
/// Returns true if Enter was sent.
#[cfg(windows)]
fn send_enter_after_paste(terminal_wsl: bool, paste_hwnd: isize) -> bool {
    // SendInput only queues Ctrl+V; the target still has to read the clipboard and insert the
    // text before Enter arrives. Native edit controls insert while handling the keystroke, and
    // Chromium/Electron apps do it a few ms later in the renderer, so 60 ms is plenty there.
    // Terminals read the clipboard asynchronously and then write it to the PTY as a bracketed
    // paste (ConPTY, then WSL); if Enter overtakes that, the program submits the line without
    // the text or the Enter lands inside the paste. 120 ms covers that round trip while still
    // feeling immediate.
    let settle_ms = if terminal_wsl { 120 } else { 60 };
    thread::sleep(Duration::from_millis(settle_ms));
    if !foreground_unchanged(paste_hwnd) {
        return false;
    }
    if send_single(VK_RETURN, false) == 0 {
        return false;
    }
    thread::sleep(Duration::from_millis(15));
    let _ = send_single(VK_RETURN, true);
    true
}

/// Reads the current Unicode text from the Windows clipboard, if any.
#[cfg(windows)]
pub fn read_clipboard_text() -> Option<String> {
    unsafe {
        if open_clipboard_retry().is_err() {
            return None;
        }
        let text = snapshot_clipboard_text();
        let _ = CloseClipboard();
        text
    }
}

/// Result of [`capture_selection_text`].
pub use vaak_core::ports::SelectionCapture;

/// Safely captures the currently highlighted text in the foreground window by snapshotting
/// the clipboard, sending `Ctrl+C` (waiting up to 250ms for the clipboard sequence number to advance),
/// reading the copied text, and immediately restoring the user's original clipboard with `Win+V` exclusions.
///
/// `expected_hwnd` is the window focused when dictation started (0 = don't check). If another
/// window is in front now, nothing is sent and `WindowChanged` is returned: Ctrl+C must only
/// reach the app whose selection was meant (it interrupts the program in a terminal).
#[cfg(windows)]
pub fn capture_selection_text(expected_hwnd: isize) -> SelectionCapture {
    if !foreground_unchanged(expected_hwnd) {
        return SelectionCapture::WindowChanged;
    }

    let (prev_text, seq_before) = unsafe {
        if open_clipboard_retry().is_err() {
            return SelectionCapture::NothingSelected;
        }
        let prev = snapshot_clipboard_text();
        let _ = CloseClipboard();
        let seq = GetClipboardSequenceNumber();
        (prev, seq)
    };

    // Send Ctrl+C
    let _ = send_single(VK_CONTROL, false);
    thread::sleep(Duration::from_millis(12));
    let _ = send_single(VK_C, false);
    thread::sleep(Duration::from_millis(12));
    let _ = send_single(VK_C, true);
    thread::sleep(Duration::from_millis(12));
    let _ = send_single(VK_CONTROL, true);

    // Poll until the target app updates the clipboard (fast apps finish in ~25ms; Chrome/Electron in ~80-150ms).
    let mut changed = false;
    for _ in 0..10 {
        thread::sleep(Duration::from_millis(25));
        let seq_now = unsafe { GetClipboardSequenceNumber() };
        if seq_now != seq_before {
            changed = true;
            break;
        }
    }

    if !changed {
        return SelectionCapture::NothingSelected;
    }

    let selected = read_clipboard_text();

    // Restore user's original clipboard with Win+V / Cloud Clipboard exclusions.
    if let Some(prev) = prev_text {
        let _ = write_clipboard_only(&prev);
    }

    match selected.filter(|s| !s.trim().is_empty()) {
        Some(text) => SelectionCapture::Text(text),
        None => SelectionCapture::NothingSelected,
    }
}

/// Writes UTF-16 text to the clipboard with `Win+V` & Cloud Clipboard exclusions (no paste keystroke).
#[cfg(windows)]
pub fn write_clipboard_only(text: &str) -> Result<()> {
    unsafe {
        open_clipboard_retry()?;
        let prev = snapshot_clipboard_text();
        let res = write_or_restore(text, true, prev.as_deref());
        let _ = CloseClipboard();
        res
    }
}

/// True if `expected_hwnd` (the window in front when dictation started) is still in front.
/// 0 means the window wasn't known, which always passes.
#[cfg(windows)]
pub fn foreground_unchanged(expected_hwnd: isize) -> bool {
    expected_hwnd == 0 || unsafe { GetForegroundWindow().0 as isize } == expected_hwnd
}

/// True if the app a command was aimed at (`ctx`) is still in front: the same window, or
/// another window of the same process (see [`vaak_core::ports::same_target_app`]). An unknown
/// start window (`ctx.hwnd == 0`) always passes.
///
/// Windows reports no foreground window for a moment while one is being activated, which is
/// exactly when a command's own keys have just opened a dialog. So "none" is asked again for
/// a short while before it counts as "not this app".
#[cfg(windows)]
pub fn target_app_in_front(ctx: &TargetContext) -> bool {
    app_in_front(ctx.hwnd, ctx.pid)
}

/// [`target_app_in_front`] for any window: true if `hwnd`, or another window of process
/// `pid`, is in front. A `hwnd` of 0 (not known) always passes.
#[cfg(windows)]
pub fn app_in_front(hwnd: isize, target_pid: u32) -> bool {
    if hwnd == 0 {
        return true;
    }
    for attempt in 0..8 {
        let front = unsafe { GetForegroundWindow() };
        if !front.0.is_null() {
            let mut pid: u32 = 0;
            unsafe { GetWindowThreadProcessId(front, Some(&mut pid)) };
            return vaak_core::ports::same_target_app(hwnd, target_pid, front.0 as isize, pid);
        }
        if attempt < 7 {
            thread::sleep(Duration::from_millis(20));
        }
    }
    false
}

#[cfg(windows)]
pub struct Win32ClipboardInjector;

#[cfg(windows)]
impl Win32ClipboardInjector {
    /// `inject`, but only into the window that was in front when dictation started (`ctx.hwnd`).
    /// If a different window is in front at paste time (the user switched while speaking or
    /// while Whisper/the LLM ran), the text is copied to the clipboard instead of pasted. The
    /// check runs just before the paste keystroke; a switch inside the same window (a browser
    /// or terminal tab, a herdr pane) is not detected.
    ///
    /// Plugin steps use plain `inject` instead. `Win32ActionExecutor` does its own check before
    /// each step, against the app and not the window ([`target_app_in_front`]), because a
    /// pack may open a window itself (e.g. `Ctrl+N`, then paste).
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

#[cfg(windows)]
impl TextInjector for Win32ClipboardInjector {
    /// Pastes `text` into the window in front. With `auto_send`, also presses Enter once the
    /// paste went out (callers pass the mode-checked value from `effective_auto_send`, so Shell
    /// mode never gets Enter; plugin steps always pass false). Enter is not pressed when the
    /// paste was blocked (UIPI) or the clipboard couldn't be written.
    fn inject(&self, text: &str, ctx: &TargetContext, auto_send: bool) -> Result<InjectOutcome> {
        let is_terminal = ctx.kind == TargetKind::TerminalWsl;
        let (prev_text, seq) = unsafe {
            open_clipboard_retry()?;
            let prev = snapshot_clipboard_text();
            let write_res = write_or_restore(text, true, prev.as_deref());
            let _ = CloseClipboard();
            write_res?;
            (prev, GetClipboardSequenceNumber())
        };

        // The window the paste goes to, so Enter (below) can't land in a different one.
        let paste_hwnd = unsafe { GetForegroundWindow().0 as isize };
        let sent = send_paste_chord(is_terminal);
        if sent == 0 {
            return Ok(InjectOutcome::BlockedByUipiFallbackClipboard);
        }

        if let Some(original) = prev_text {
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(320));
                unsafe {
                    if GetClipboardSequenceNumber() != seq {
                        return;
                    }
                    if open_clipboard_retry().is_ok() {
                        if GetClipboardSequenceNumber() == seq {
                            let _ = write_clipboard_with_exclusions(&original, false);
                        }
                        let _ = CloseClipboard();
                    }
                }
            });
        }

        let entered = auto_send && send_enter_after_paste(is_terminal, paste_hwnd);

        let mut method = if is_terminal {
            "win32_clipboard_ctrl_shift_v".to_string()
        } else {
            "win32_clipboard_ctrl_v".to_string()
        };
        if entered {
            method.push_str("+enter");
        }
        Ok(InjectOutcome::Injected { method })
    }
}
