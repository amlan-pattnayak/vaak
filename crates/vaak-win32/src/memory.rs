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
