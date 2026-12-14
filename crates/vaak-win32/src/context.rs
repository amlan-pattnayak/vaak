#[cfg(windows)]
use std::path::Path;

#[cfg(windows)]
use anyhow::Result;
#[cfg(windows)]
use vaak_core::ports::{ContextDetector, TargetContext};
#[cfg(windows)]
use windows::core::PWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::CloseHandle;
#[cfg(windows)]
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationValuePattern, UIA_EditControlTypeId,
    UIA_ValuePatternId,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
};

#[cfg(windows)]
use crate::classify_process;

/// Queries Windows UI Automation to check whether keyboard focus is currently inside an editable
/// text control (e.g. a YouTube comment box or web form). Note: Chromium reports normal web pages
/// as `UIA_DocumentControlTypeId`, so only `UIA_EditControlTypeId` or a writable `ValuePattern`
/// counts as editable. Fails open to `false` on any error.
#[cfg(windows)]
fn is_focus_editable() -> bool {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(uia): Result<IUIAutomation, _> =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        else {
            return false;
        };
        let Ok(elem) = uia.GetFocusedElement() else {
            return false;
        };
        if let Ok(ctrl) = elem.CurrentControlType() {
            if ctrl == UIA_EditControlTypeId {
                return true;
            }
        }
        if let Ok(val_pat) = elem.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
        {
            if let Ok(is_ro) = val_pat.CurrentIsReadOnly() {
                if !is_ro.as_bool() {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(windows)]
pub struct Win32ContextDetector;

#[cfg(windows)]
impl ContextDetector for Win32ContextDetector {
    fn detect(&self) -> Result<TargetContext> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return Ok(TargetContext::default());
            }

            let mut title_buf = [0u16; 256];
            let title_len = GetWindowTextW(hwnd, &mut title_buf);
            let window_title = if title_len > 0 {
                String::from_utf16_lossy(&title_buf[..title_len as usize])
            } else {
                String::new()
            };

            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));

            let mut process_name = String::new();
            if pid != 0 {
                if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                    let mut path_buf = [0u16; 512];
                    let mut size = path_buf.len() as u32;
                    if QueryFullProcessImageNameW(
                        handle,
                        PROCESS_NAME_WIN32,
                        PWSTR(path_buf.as_mut_ptr()),
                        &mut size,
                    )
                    .is_ok()
                    {
                        let full = String::from_utf16_lossy(&path_buf[..size as usize]);
                        if let Some(name) = Path::new(&full).file_name().and_then(|s| s.to_str()) {
                            process_name = name.to_string();
                        }
                    }
                    let _ = CloseHandle(handle);
                }
            }

            let focus_editable = is_focus_editable();

            Ok(TargetContext {
                kind: classify_process(&process_name),
                process_name,
                window_title,
                wsl: None,
                focus_editable,
                hwnd: hwnd.0 as isize,
                pid,
            })
        }
    }
}
