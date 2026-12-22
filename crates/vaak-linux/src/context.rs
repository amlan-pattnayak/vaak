//! Active window & process context detection for Linux (Wayland compositors + X11).
//!
//! Resolution priority:
//! 1. Hyprland (`hyprctl activewindow -j`)
//! 2. Sway / i3 (`swaymsg -t get_tree` / `i3-msg -t get_tree`)
//! 3. X11 EWMH (`_NET_ACTIVE_WINDOW`, `_NET_WM_NAME`, `_NET_WM_PID` -> `/proc/<pid>/comm`, `WM_CLASS`)
//! 4. Graceful fallback (`TargetContext::default()`) on restricted Wayland compositors (e.g., stock GNOME).

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::process::Command;

use anyhow::Result;
use vaak_core::ports::{ContextDetector, TargetContext};

use crate::classify_process;

#[derive(Debug, Clone, Default)]
pub struct ActiveWindowInfo {
    pub process_name: String,
    pub window_title: String,
    pub pid: u32,
    pub handle: isize,
}

pub struct LinuxContextDetector;

impl ContextDetector for LinuxContextDetector {
    fn detect(&self) -> Result<TargetContext> {
        crate::focus::start();
        let info = query_active_window().unwrap_or_default();
        let kind = classify_process(&info.process_name);
        Ok(TargetContext {
            kind,
            process_name: info.process_name,
            window_title: info.window_title,
            wsl: None,
            focus_editable: crate::focus::focus_editable(info.pid),
            hwnd: info.handle,
            pid: info.pid,
        })
    }
}

/// Returns the active window's native handle (X11 Window ID or compositor address hash; 0 if unknown).
pub fn active_window_handle() -> isize {
    query_active_window().map(|i| i.handle).unwrap_or(0)
}

/// Returns the active window's PID when known (0 if unavailable).
pub fn active_window_pid() -> u32 {
    query_active_window().map(|i| i.pid).unwrap_or(0)
}

pub fn query_active_window() -> Option<ActiveWindowInfo> {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        if let Some(info) = query_hyprland() {
            return Some(info);
        }
    }
    if std::env::var_os("SWAYSOCK").is_some() {
        if let Some(info) = query_sway_or_i3("swaymsg") {
            return Some(info);
        }
    }
    if std::env::var_os("I3SOCK").is_some() {
        if let Some(info) = query_sway_or_i3("i3-msg") {
            return Some(info);
        }
    }
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").map(|v| !v.is_empty()).unwrap_or(false) {
        if let Some(info) = query_x11() {
            return Some(info);
        }
    }
    None
}

fn hash_handle(s: &str) -> isize {
    if s.is_empty() {
        return 0;
    }
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    let v = (h.finish() & 0x7FFF_FFFF) as isize;
    if v == 0 { 1 } else { v }
}

fn proc_name_from_pid(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    if let Ok(exe) = std::fs::read_link(format!("/proc/{pid}/exe")) {
        if let Some(name) = exe.file_name().and_then(|s| s.to_str()) {
            let clean = name.strip_suffix(" (deleted)").unwrap_or(name).trim();
            if !clean.is_empty() {
                return Some(clean.to_string());
            }
        }
    }
    std::fs::read_to_string(format!("/proc/{pid}/comm"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn query_hyprland() -> Option<ActiveWindowInfo> {
    let out = Command::new("hyprctl")
        .args(["activewindow", "-j"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let mut info = parse_hyprland_json(&String::from_utf8_lossy(&out.stdout))?;
    if info.pid > 0 {
        if let Some(p) = proc_name_from_pid(info.pid) {
            info.process_name = p;
        }
    }
    Some(info)
}

pub fn parse_hyprland_json(raw: &str) -> Option<ActiveWindowInfo> {
    let v: serde_json::Value = serde_json::from_str(raw).ok()?;
    let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let class = v
        .get("class")
        .and_then(|x| x.as_str())
        .or_else(|| v.get("initialClass").and_then(|x| x.as_str()))
        .unwrap_or("")
        .to_string();
    let pid = v.get("pid").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    let addr = v.get("address").and_then(|x| x.as_str()).unwrap_or("");
    if title.is_empty() && class.is_empty() && pid == 0 {
        return None;
    }
    Some(ActiveWindowInfo {
        process_name: class,
        window_title: title,
        pid,
        handle: hash_handle(addr),
    })
}

fn query_sway_or_i3(bin: &str) -> Option<ActiveWindowInfo> {
    let out = Command::new(bin).args(["-t", "get_tree"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let mut info = parse_sway_tree_json(&String::from_utf8_lossy(&out.stdout))?;
    if info.pid > 0 {
        if let Some(p) = proc_name_from_pid(info.pid) {
            info.process_name = p;
        }
    }
    Some(info)
}

pub fn parse_sway_tree_json(raw: &str) -> Option<ActiveWindowInfo> {
    let v: serde_json::Value = serde_json::from_str(raw).ok()?;
    find_focused_sway_node(&v)
}

fn find_focused_sway_node(node: &serde_json::Value) -> Option<ActiveWindowInfo> {
    if node.get("focused").and_then(|b| b.as_bool()) == Some(true) {
        let title = node.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let app_id = node
            .get("app_id")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                node.get("window_properties")
                    .and_then(|wp| wp.get("class"))
                    .and_then(|x| x.as_str())
            })
            .unwrap_or("")
            .to_string();
        let pid = node.get("pid").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        let id = node.get("id").and_then(|x| x.as_i64()).unwrap_or(0) as isize;
        if !title.is_empty() || !app_id.is_empty() || pid > 0 {
            return Some(ActiveWindowInfo {
                process_name: app_id,
                window_title: title,
                pid,
                handle: id,
            });
        }
    }
    for key in ["nodes", "floating_nodes"] {
        if let Some(arr) = node.get(key).and_then(|a| a.as_array()) {
            for child in arr {
                if let Some(found) = find_focused_sway_node(child) {
                    return Some(found);
                }
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn query_x11() -> Option<ActiveWindowInfo> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};

    let (conn, screen_num) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots[screen_num].root;

    let net_active = conn.intern_atom(false, b"_NET_ACTIVE_WINDOW").ok()?.reply().ok()?.atom;
    let active_reply = conn
        .get_property(false, root, net_active, AtomEnum::WINDOW, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    let win = active_reply.value32()?.next()?;
    if win == 0 {
        return None;
    }

    x11_window_info(&conn, win)
}

/// Title, process and pid of one X11 window.
#[cfg(target_os = "linux")]
fn x11_window_info(
    conn: &impl x11rb::connection::Connection,
    win: u32,
) -> Option<ActiveWindowInfo> {
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};

    let utf8_string = conn.intern_atom(false, b"UTF8_STRING").ok()?.reply().ok()?.atom;
    let net_wm_name = conn.intern_atom(false, b"_NET_WM_NAME").ok()?.reply().ok()?.atom;
    let net_wm_pid = conn.intern_atom(false, b"_NET_WM_PID").ok()?.reply().ok()?.atom;

    let title = conn
        .get_property(false, win, net_wm_name, utf8_string, 0, 1024)
        .ok()
        .and_then(|c| c.reply().ok())
        .filter(|r| !r.value.is_empty())
        .map(|r| String::from_utf8_lossy(&r.value).to_string())
        .or_else(|| {
            conn.get_property(false, win, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 1024)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| String::from_utf8_lossy(&r.value).to_string())
        })
        .unwrap_or_default();

    let pid = conn
        .get_property(false, win, net_wm_pid, AtomEnum::CARDINAL, 0, 1)
        .ok()
        .and_then(|c| c.reply().ok())
        .and_then(|r| r.value32().and_then(|mut it| it.next()))
        .unwrap_or(0);

    let process_name = proc_name_from_pid(pid).or_else(|| {
        conn.get_property(false, win, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| {
                r.value
                    .split(|&b| b == 0)
                    .find(|s| !s.is_empty())
                    .map(|s| String::from_utf8_lossy(s).to_string())
            })
    }).unwrap_or_default();

    Some(ActiveWindowInfo {
        process_name,
        window_title: title,
        pid,
        handle: win as isize,
    })
}

/// True where vaak can list other apps' windows and ask for one to be brought forward: a
/// plain X11 session. Wayland gives a program no general way to do either.
pub fn can_switch_windows() -> bool {
    !crate::is_wayland_session()
        && std::env::var_os("DISPLAY").map(|v| !v.is_empty()).unwrap_or(false)
}

/// Open windows front to back, for `vaak_core::ports::pick_window` to choose from. Empty
/// where [`can_switch_windows`] is false, or the window manager keeps no stacking list.
/// vaak's own windows are left out.
#[cfg(target_os = "linux")]
pub fn list_windows() -> Vec<vaak_core::ports::WindowCandidate> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};

    if !can_switch_windows() {
        return Vec::new();
    }
    let list = || -> Option<Vec<vaak_core::ports::WindowCandidate>> {
        let (conn, screen_num) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots[screen_num].root;
        let stacking = conn
            .intern_atom(false, b"_NET_CLIENT_LIST_STACKING")
            .ok()?
            .reply()
            .ok()?
            .atom;
        let reply = conn
            .get_property(false, root, stacking, AtomEnum::WINDOW, 0, 4096)
            .ok()?
            .reply()
            .ok()?;
        // The list is bottom to top.
        let mut windows: Vec<u32> = reply.value32()?.collect();
        windows.reverse();
        let own_pid = std::process::id();
        Some(
            windows
                .into_iter()
                .filter_map(|w| x11_window_info(&conn, w))
                .filter(|i| i.pid != own_pid)
                .map(|i| vaak_core::ports::WindowCandidate {
                    handle: i.handle,
                    pid: i.pid,
                    process_name: i.process_name,
                    title: i.window_title,
                })
                .collect(),
        )
    };
    list().unwrap_or_default()
}

#[cfg(not(target_os = "linux"))]
pub fn list_windows() -> Vec<vaak_core::ports::WindowCandidate> {
    Vec::new()
}

/// True if exactly this window is in front now. False when the window in front cannot be
/// read: for a window the command itself named, "cannot tell" is not a yes.
pub fn window_in_front(handle: isize) -> bool {
    front_window().is_some_and(|w| w.handle == handle)
}

/// True if `hwnd`, or another window of process `pid`, is in front now. Unlike the check
/// for the app a command was spoken in, a window in front that cannot be read is a no.
pub fn known_app_in_front(hwnd: isize, pid: u32) -> bool {
    front_window()
        .is_some_and(|w| vaak_core::ports::same_target_app(hwnd, pid, w.handle, w.pid))
}

/// Asks the window manager to bring `target` to the front (`_NET_ACTIVE_WINDOW`), then
/// checks that it really is in front (with `exact`, that very window; otherwise it or
/// another window of its process). The window manager
/// is free to refuse, so the request going out proves nothing.
#[cfg(target_os = "linux")]
pub fn focus_window(target: &vaak_core::ports::WindowCandidate, exact: bool) -> bool {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt, EventMask};

    if !can_switch_windows() {
        return false;
    }
    let ask = || -> Option<()> {
        let (conn, screen_num) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots[screen_num].root;
        let net_active = conn
            .intern_atom(false, b"_NET_ACTIVE_WINDOW")
            .ok()?
            .reply()
            .ok()?
            .atom;
        // Source indication 2: the request comes from a tool acting for the user, which
        // window managers honour where they would refuse an ordinary application.
        let event = ClientMessageEvent::new(
            32,
            target.handle as u32,
            net_active,
            [2u32, 0, 0, 0, 0],
        );
        conn.send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        )
        .ok()?;
        conn.flush().ok()
    };
    if ask().is_none() {
        return false;
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
    loop {
        if let Some(front) = query_active_window() {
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
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[cfg(not(target_os = "linux"))]
pub fn focus_window(_target: &vaak_core::ports::WindowCandidate, _exact: bool) -> bool {
    false
}

/// The window in front now, in the shape [`list_windows`] uses.
pub fn front_window() -> Option<vaak_core::ports::WindowCandidate> {
    query_active_window()
        .filter(|i| i.handle != 0)
        .map(|i| vaak_core::ports::WindowCandidate {
            handle: i.handle,
            pid: i.pid,
            process_name: i.process_name,
            title: i.window_title,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hyprland_activewindow_json() {
        let sample = r#"{"address":"0x55a1234","class":"com.mitchellh.ghostty","title":"vaak — zsh","pid":4242}"#;
        let info = parse_hyprland_json(sample).expect("hyprland info");
        assert_eq!(info.process_name, "com.mitchellh.ghostty");
        assert_eq!(info.window_title, "vaak — zsh");
        assert_eq!(info.pid, 4242);
        assert_ne!(info.handle, 0);
    }

    #[test]
    fn parses_sway_tree_focused_node() {
        let sample = r#"{
            "id": 1,
            "focused": false,
            "nodes": [
                {
                    "id": 42,
                    "focused": true,
                    "app_id": "Alacritty",
                    "name": "tmux — claude",
                    "pid": 9001,
                    "nodes": []
                }
            ],
            "floating_nodes": []
        }"#;
        let info = parse_sway_tree_json(sample).expect("sway node");
        assert_eq!(info.process_name, "Alacritty");
        assert_eq!(info.window_title, "tmux — claude");
        assert_eq!(info.pid, 9001);
        assert_eq!(info.handle, 42);
    }
}
