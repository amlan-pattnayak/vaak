//! How much memory (RAM) vaak's own processes use, for Home's "Memory in use" row.

/// The working sets of these processes added up, in MB. A process that has exited or can't be opened counts as 0.
pub fn processes_mb(pids: &[u32]) -> u64 {
    pids.iter().map(|&pid| working_set_bytes(pid)).sum::<u64>() / (1024 * 1024)
}

/// This PC's physical memory in use by every program, and installed, in MB; `(0, 0)` if the system doesn't say.
#[cfg(windows)]
pub fn system_mb() -> (u64, u64) {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe {
        if GlobalMemoryStatusEx(&mut m).is_ok() {
            let mb = 1024 * 1024;
            ((m.ullTotalPhys.saturating_sub(m.ullAvailPhys)) / mb, m.ullTotalPhys / mb)
        } else {
            (0, 0)
        }
    }
}

#[cfg(not(windows))]
pub fn system_mb() -> (u64, u64) {
    (0, 0)
}

#[cfg(windows)]
fn working_set_bytes(pid: u32) -> u64 {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
    };
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, false, pid) else {
            return 0;
        };
        let mut counters = PROCESS_MEMORY_COUNTERS::default();
        let ok = K32GetProcessMemoryInfo(
            handle,
            &mut counters,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
        .as_bool();
        let _ = CloseHandle(handle);
        if ok {
            counters.WorkingSetSize as u64
        } else {
            0
        }
    }
}

#[cfg(not(windows))]
fn working_set_bytes(_pid: u32) -> u64 {
    0
}

/// Dedicated graphics memory each process holds, in bytes, by process id, summed over its graphics adapters: the
/// "GPU Process Memory" counters Task Manager reads, for any card (Windows 10 and later). An integrated adapter
/// holds next to no dedicated memory, so the sum is what the process holds on the discrete card.
/// Empty when the counters aren't there. (nvidia-smi can't say this on Windows: it reports per-process use as N/A.)
#[cfg(windows)]
pub fn gpu_bytes_by_process() -> std::collections::HashMap<u32, u64> {
    use std::collections::HashMap;
    use windows::core::{w, PCWSTR};
    use windows::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
        PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_LARGE,
    };
    let mut out: HashMap<u32, u64> = HashMap::new();
    unsafe {
        let mut query: isize = 0;
        if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
            return out;
        }
        let mut counter: isize = 0;
        if PdhAddEnglishCounterW(query, w!("\\GPU Process Memory(*)\\Dedicated Usage"), 0, &mut counter) == 0
            && PdhCollectQueryData(query) == 0
        {
            let (mut size, mut count) = (0u32, 0u32);
            let _ = PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut size, &mut count, None);
            let item = std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if size > 0 {
                // one buffer holds the items and the names they point to; sized in whole items so it stays aligned
                let n = (size as usize).div_ceil(item);
                let mut buf = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); n];
                let mut bytes = (n * item) as u32;
                if PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut bytes, &mut count, Some(buf.as_mut_ptr())) == 0 {
                    for it in buf.iter().take(count as usize) {
                        // instance names read "pid_1234_luid_0x00000000_0x000121DA_phys_0"
                        let Ok(name) = it.szName.to_string() else { continue };
                        let Some(rest) = name.strip_prefix("pid_") else { continue };
                        let Some((pid, _)) = rest.split_once("_luid_") else { continue };
                        let Ok(pid) = pid.parse::<u32>() else { continue };
                        *out.entry(pid).or_insert(0) += it.FmtValue.Anonymous.largeValue.max(0) as u64;
                    }
                }
            }
        }
        let _ = PdhCloseQuery(query);
    }
    out
}

#[cfg(not(windows))]
pub fn gpu_bytes_by_process() -> std::collections::HashMap<u32, u64> {
    std::collections::HashMap::new()
}

/// Windows 11 rounds an undecorated window's corners and draws its 1 px border along them; this sets that border's
/// colour, so a popup's edge is one weight all the way round (a CSS border is clipped away at the corners).
/// False where Windows can't (Windows 10), so the page keeps its own border there.
#[cfg(windows)]
pub fn set_window_border(hwnd: *mut std::ffi::c_void, r: u8, g: u8, b: u8) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR};
    let colorref: u32 = r as u32 | (g as u32) << 8 | (b as u32) << 16;
    unsafe {
        DwmSetWindowAttribute(
            HWND(hwnd),
            DWMWA_BORDER_COLOR,
            &colorref as *const u32 as *const std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
    }
}

#[cfg(not(windows))]
pub fn set_window_border(_hwnd: *mut std::ffi::c_void, _r: u8, _g: u8, _b: u8) -> bool {
    false
}
