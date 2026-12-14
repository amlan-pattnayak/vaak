use std::collections::HashMap;
use std::process::Command;

/// Parses `/proc/meminfo` contents and returns `(used_mb, total_mb)`.
pub fn parse_proc_meminfo_mb(raw: &str) -> (u64, u64) {
    let mut total_kb: u64 = 0;
    let mut avail_kb: Option<u64> = None;
    let mut free_kb: u64 = 0;

    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = parse_kb(rest);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = Some(parse_kb(rest));
        } else if let Some(rest) = line.strip_prefix("MemFree:") {
            free_kb = parse_kb(rest);
        }
    }
    let avail = avail_kb.unwrap_or(free_kb);
    let used_kb = total_kb.saturating_sub(avail);
    (used_kb / 1024, total_kb / 1024)
}

fn parse_kb(s: &str) -> u64 {
    s.split_whitespace()
        .next()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0)
}

/// Parses `VmRSS:` from `/proc/<pid>/status` and returns kilobytes.
pub fn parse_proc_status_rss_kb(raw: &str) -> u64 {
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            return parse_kb(rest);
        }
    }
    0
}

/// Returns `(in_use_mb, total_mb)` for system RAM.
pub fn system_mb() -> (u64, u64) {
    let Ok(raw) = std::fs::read_to_string("/proc/meminfo") else {
        return (0, 0);
    };
    parse_proc_meminfo_mb(&raw)
}

/// Sums resident set size (RSS) in MiB across the given process IDs.
pub fn processes_mb(pids: &[u32]) -> u64 {
    let mut total_kb: u64 = 0;
    for &pid in pids {
        if pid == 0 {
            continue;
        }
        if let Ok(raw) = std::fs::read_to_string(format!("/proc/{pid}/status")) {
            total_kb = total_kb.saturating_add(parse_proc_status_rss_kb(&raw));
        }
    }
    total_kb / 1024
}

/// Queries per-process NVIDIA VRAM usage in bytes via `nvidia-smi` when available.
pub fn gpu_bytes_by_process() -> HashMap<u32, u64> {
    let mut map = HashMap::new();
    let Ok(out) = Command::new("nvidia-smi")
        .args([
            "--query-compute-apps=pid,used_gpu_memory",
            "--format=csv,noheader,nounits",
        ])
        .output()
    else {
        return map;
    };
    if !out.status.success() {
        return map;
    }
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut parts = line.split(',').map(|s| s.trim());
        let Some(pid) = parts.next().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        let Some(mib) = parts.next().and_then(|s| s.parse::<u64>().ok()) else {
            continue;
        };
        *map.entry(pid).or_insert(0) += mib * 1024 * 1024;
    }
    map
}

/// No-op on Linux (DWM border tinting is Windows 11-only; Settings falls back to CSS borders).
pub fn set_window_border(_hwnd: *mut core::ffi::c_void, _r: u8, _g: u8, _b: u8) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_meminfo_and_status_rss() {
        let meminfo = "\
MemTotal:       16384000 kB
MemFree:         2048000 kB
MemAvailable:    6144000 kB
";
        assert_eq!(parse_proc_meminfo_mb(meminfo), (10_000, 16_000));

        let status = "Name:\tvaak\nPid:\t1234\nVmSize:\t512000 kB\nVmRSS:\t 65536 kB\n";
        assert_eq!(parse_proc_status_rss_kb(status), 65_536);
    }
}
