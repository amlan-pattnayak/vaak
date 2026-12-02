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
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
};

#[cfg(windows)]
use crate::classify_process;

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

            Ok(TargetContext {
                kind: classify_process(&process_name),
                process_name,
                window_title,
                wsl: None,
            })
        }
    }
}
