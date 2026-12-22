//! Finding another app's window and bringing it to the front, for the `focus_app`,
//! `wait_for_window` and `restore_focus` steps of a voice action.
//!
//! Nothing here decides which window a pack means: this lists what is open, and
//! `vaak_core::ports::pick_window` chooses.
#![cfg(windows)]

use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use vaak_core::ports::WindowCandidate;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, SetForegroundWindow, ShowWindow, SW_RESTORE,
};

fn hwnd(handle: isize) -> HWND {
    HWND(handle as *mut c_void)
}

fn process_name(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut path_buf = [0u16; 512];
        let mut size = path_buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(path_buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok {
            return String::new();
        }
        let full = String::from_utf16_lossy(&path_buf[..size as usize]);
        Path::new(&full)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string()
    }
}

fn describe(window: HWND) -> WindowCandidate {
    unsafe {
        let mut title_buf = [0u16; 256];
        let len = GetWindowTextW(window, &mut title_buf);
        let title = if len > 0 {
            String::from_utf16_lossy(&title_buf[..len as usize])
        } else {
            String::new()
        };
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        WindowCandidate {
            handle: window.0 as isize,
            pid,
            process_name: process_name(pid),
            title,
        }
    }
}

/// The window in front now, or `None` while Windows reports none (briefly, during a switch).
pub fn front_window() -> Option<WindowCandidate> {
    let front = unsafe { GetForegroundWindow() };
    (!front.0.is_null()).then(|| describe(front))
}

unsafe extern "system" fn collect(window: HWND, lparam: LPARAM) -> BOOL {
    let out = &mut *(lparam.0 as *mut Vec<isize>);
    out.push(window.0 as isize);
    BOOL(1)
}

/// A window hidden by the shell although it reports itself visible: one on another virtual
/// desktop, or a suspended Store app.
fn is_cloaked(window: HWND) -> bool {
    let mut cloaked: u32 = 0;
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
    }
}

/// Open top-level windows a user could switch to, front to back: visible, titled, not
/// cloaked, and not vaak's own (its pill is a visible top-level window).
pub fn list_windows() -> Vec<WindowCandidate> {
    let mut handles: Vec<isize> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut handles as *mut Vec<isize> as isize));
    }
    let own_pid = std::process::id();
    handles
        .into_iter()
        .map(hwnd)
        .filter(|w| unsafe { IsWindowVisible(*w).as_bool() } && !is_cloaked(*w))
        .map(describe)
        .filter(|c| !c.title.is_empty() && c.pid != own_pid)
        .collect()
}

/// True once `target` is in front, within `within`. Unless `exact`, another window of its
/// process counts too: bringing an app forward can raise its own dialog instead.
fn comes_to_front(target: &WindowCandidate, within: Duration, exact: bool) -> bool {
    let deadline = Instant::now() + within;
    loop {
        if let Some(front) = front_window() {
            let arrived = if exact {
                front.handle == target.handle
            } else {
                vaak_core::ports::same_target_app(
                    target.handle,
                    target.pid,
                    front.handle,
                    front.pid,
                )
            };
            if arrived {
                return true;
            }
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(15));
    }
}

/// One key event from this process, on a virtual key no keyboard has and no app binds.
/// Windows lets a process set the foreground window if it "received the last input event"
/// (SetForegroundWindow, Remarks); this makes vaak that process without typing anything.
fn nudge_input() {
    const UNASSIGNED_VK: u16 = 0xE8;
    for flags in [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP] {
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(UNASSIGNED_VK),
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        unsafe {
            SendInput(&[input], size_of::<INPUT>() as i32);
        }
    }
}

/// True if exactly this window is in front now. False while Windows reports none.
pub fn window_in_front(handle: isize) -> bool {
    front_window().is_some_and(|w| w.handle == handle)
}

/// Brings `target` to the front. True only if, afterwards, it really is in front (with
/// `exact`, that very window; otherwise it or another window of its process): Windows may refuse a background program, and
/// `SetForegroundWindow`'s own return value is not trusted.
///
/// A minimised window is restored first. If the plain request is refused, it is made once
/// more after [`nudge_input`].
pub fn focus_window(target: &WindowCandidate, exact: bool) -> bool {
    let window = hwnd(target.handle);
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
    }
    if comes_to_front(target, Duration::from_millis(150), exact) {
        return true;
    }
    nudge_input();
    unsafe {
        let _ = SetForegroundWindow(window);
    }
    comes_to_front(target, Duration::from_millis(400), exact)
}
