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
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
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
    VK_CONTROL, VK_SHIFT, VK_V,
};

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

#[cfg(windows)]
unsafe fn write_global_bytes(bytes: &[u8]) -> Result<HANDLE> {
    let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
    let dst = GlobalLock(hmem) as *mut u8;
    if dst.is_null() {
        return Err(anyhow!("GlobalLock returned null"));
    }
    ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
    let _ = GlobalUnlock(hmem);
    Ok(HANDLE(hmem.0))
}

#[cfg(windows)]
unsafe fn write_clipboard_with_exclusions(text: &str, exclude_history: bool) -> Result<()> {
    EmptyClipboard()?;
    let wide = to_wide_null(text);
    let byte_slice = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
    let h_text = write_global_bytes(byte_slice)?;
    SetClipboardData(CF_UNICODETEXT, h_text)?;

    if exclude_history {
        let zero_dword = 0u32.to_le_bytes();
        for name in [CF_EXCLUDE_MONITOR, CF_CAN_INCLUDE_HISTORY, CF_CAN_UPLOAD_CLOUD] {
            let wname = to_wide_null(name);
            let fmt = RegisterClipboardFormatW(PCWSTR(wname.as_ptr()));
            if fmt != 0 {
                if let Ok(h_flag) = write_global_bytes(&zero_dword) {
                    let _ = SetClipboardData(fmt, h_flag);
                }
            }
        }
    }
    Ok(())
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

/// Safely captures the currently highlighted text in the foreground window by snapshotting
/// the clipboard, sending `Ctrl+C` (waiting up to 250ms for the clipboard sequence number to advance),
/// reading the copied text, and immediately restoring the user's original clipboard with `Win+V` exclusions.
#[cfg(windows)]
pub fn capture_selection_text() -> Option<String> {
    let (prev_text, seq_before) = unsafe {
        if open_clipboard_retry().is_err() {
            return None;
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
        return None;
    }

    let selected = read_clipboard_text();

    // Restore user's original clipboard with Win+V / Cloud Clipboard exclusions.
    if let Some(prev) = prev_text {
        let _ = write_clipboard_only(&prev);
    }

    selected.filter(|s| !s.trim().is_empty())
}

/// Writes UTF-16 text to the clipboard with `Win+V` & Cloud Clipboard exclusions (no paste keystroke).
#[cfg(windows)]
pub fn write_clipboard_only(text: &str) -> Result<()> {
    unsafe {
        open_clipboard_retry()?;
        let res = write_clipboard_with_exclusions(text, true);
        let _ = CloseClipboard();
        res
    }
}

#[cfg(windows)]
pub struct Win32ClipboardInjector;

#[cfg(windows)]
impl TextInjector for Win32ClipboardInjector {
    fn inject(&self, text: &str, ctx: &TargetContext, _auto_send: bool) -> Result<InjectOutcome> {
        let is_terminal = ctx.kind == TargetKind::TerminalWsl;
        let (prev_text, seq) = unsafe {
            open_clipboard_retry()?;
            let prev = snapshot_clipboard_text();
            let write_res = write_clipboard_with_exclusions(text, true);
            let _ = CloseClipboard();
            write_res?;
            (prev, GetClipboardSequenceNumber())
        };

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

        let method = if is_terminal {
            "win32_clipboard_ctrl_shift_v".to_string()
        } else {
            "win32_clipboard_ctrl_v".to_string()
        };
        Ok(InjectOutcome::Injected { method })
    }
}
