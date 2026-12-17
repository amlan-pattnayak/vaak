//! Keyboard-focus tracking over AT-SPI, so `TargetContext::focus_editable` works on Linux.
//!
//! AT-SPI has no "which object has focus?" call, so a background thread listens for
//! `object:state-changed:focused` events on the accessibility bus. When an object gains focus
//! the thread asks it once for its role and states and stores the answer; `focus_editable()`
//! then only reads that stored answer, so the hotkey path never waits on D-Bus.
//!
//! Everything fails to `false` (the behaviour before this module existed): no accessibility
//! bus, an app that exposes no accessibility tree (Chromium and Electron unless accessibility
//! is switched on for them), a timeout, an unidentified active window, or a focused object
//! that belongs to another process than the active window. This module only reads; it never
//! turns accessibility on.

use std::sync::Mutex;

/// `ATSPI_STATE_EDITABLE` in at-spi2-core `atspi-constants.h`.
const STATE_EDITABLE: u32 = 7;
/// `ATSPI_ROLE_TERMINAL` in at-spi2-core `atspi-constants.h`.
const ROLE_TERMINAL: u32 = 60;

/// What the listener last learned about the object holding keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Focused {
    /// Process that owns the object's accessibility-bus connection (0 if unknown).
    pub pid: u32,
    pub editable: bool,
}

static FOCUSED: Mutex<Option<Focused>> = Mutex::new(None);

fn set_focused(value: Option<Focused>) {
    if let Ok(mut guard) = FOCUSED.lock() {
        *guard = value;
    }
}

/// `GetState` returns the state set as 32-bit words: state `n` is bit `n % 32` of word `n / 32`.
pub fn has_state(state_words: &[u32], state: u32) -> bool {
    state_words
        .get((state / 32) as usize)
        .map(|word| word & (1u32 << (state % 32)) != 0)
        .unwrap_or(false)
}

/// Mirrors the Windows rule: only a control the user can type into counts. A read-only web
/// document has no editable state, and a terminal widget is never treated as a text box
/// (terminals have their own rules in `match_intent`).
pub fn is_editable(role: u32, state_words: &[u32]) -> bool {
    role != ROLE_TERMINAL && has_state(state_words, STATE_EDITABLE)
}

/// Decides `focus_editable` for the active window from the listener's last answer.
/// The stored focus only counts when it provably belongs to the active window: both pids
/// known and equal. A toolkit need not report losing focus when its window is deactivated, so
/// without that proof the answer could be left over from the previous window.
pub fn editable_for(focused: Option<Focused>, window_pid: u32) -> bool {
    match focused {
        Some(f) => f.editable && f.pid != 0 && f.pid == window_pid,
        None => false,
    }
}

/// True when keyboard focus is in an editable text control of the window owned by
/// `window_pid` (0 = unknown). Never blocks on D-Bus.
pub fn focus_editable(window_pid: u32) -> bool {
    let focused = FOCUSED.lock().map(|guard| *guard).unwrap_or(None);
    editable_for(focused, window_pid)
}

/// Starts the listener thread once. Safe to call repeatedly; a no-op off Linux.
pub fn start() {
    #[cfg(target_os = "linux")]
    {
        static STARTED: std::sync::Once = std::sync::Once::new();
        STARTED.call_once(|| {
            let _ = std::thread::Builder::new()
                .name("vaak-a11y-focus".into())
                .spawn(listener::supervise);
        });
    }
}

#[cfg(target_os = "linux")]
mod listener {
    use std::collections::HashMap;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use dbus::blocking::Connection;
    use dbus::channel::Channel;
    use dbus::message::MatchRule;
    use dbus::Message;

    use super::{is_editable, set_focused, Focused};

    /// Per-call limit for the listener's own queries, so one hung app cannot stall it for long.
    const CALL_TIMEOUT: Duration = Duration::from_millis(150);
    const RETRY_AFTER: Duration = Duration::from_secs(30);
    const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
    const REGISTRY: &str = "org.a11y.atspi.Registry";
    const FOCUS_EVENT: &str = "object:state-changed:focused";

    struct FocusEvent {
        sender: String,
        path: String,
        gained: bool,
    }

    /// Runs the listener, and reconnects after a pause if the accessibility bus is missing or
    /// goes away (it can start later than vaak does).
    pub fn supervise() {
        let mut reported = false;
        loop {
            if let Err(e) = run() {
                if !reported {
                    tracing::debug!("AT-SPI focus listener unavailable: {e}");
                    reported = true;
                }
            }
            set_focused(None);
            thread::sleep(RETRY_AFTER);
        }
    }

    fn run() -> Result<(), dbus::Error> {
        let address: String = {
            let session = Connection::new_session()?;
            let bus = session.with_proxy("org.a11y.Bus", "/org/a11y/bus", Duration::from_secs(2));
            let (address,): (String,) = bus.method_call("org.a11y.Bus", "GetAddress", ())?;
            address
        };
        let mut channel = Channel::open_private(&address)?;
        channel.register()?;
        let conn = Connection::from(channel);
        println!("[A11Y] Listening for focus changes on the accessibility bus");

        // The callback only queues events; the queries happen in the loop below, outside
        // message dispatch.
        let (tx, rx) = mpsc::channel::<FocusEvent>();
        let rule = MatchRule::new_signal("org.a11y.atspi.Event.Object", "StateChanged");
        conn.add_match(rule, move |_: (), _: &Connection, msg: &Message| {
            if let Ok((state, enabled)) = msg.read2::<&str, i32>() {
                if state == "focused" {
                    if let (Some(sender), Some(path)) = (msg.sender(), msg.path()) {
                        let _ = tx.send(FocusEvent {
                            sender: sender.to_string(),
                            path: path.to_string(),
                            gained: enabled != 0,
                        });
                    }
                }
            }
            true
        })?;

        // Toolkits may only emit the events some client registered for. Newer registries take
        // (event, properties, app_bus_name); older ones take the event name alone.
        let registry = conn.with_proxy(REGISTRY, "/org/a11y/atspi/registry", CALL_TIMEOUT);
        let registered: Result<(), dbus::Error> = registry.method_call(
            REGISTRY,
            "RegisterEvent",
            (FOCUS_EVENT, Vec::<String>::new(), ""),
        );
        if registered.is_err() {
            let _: Result<(), dbus::Error> =
                registry.method_call(REGISTRY, "RegisterEvent", (FOCUS_EVENT,));
        }

        let mut pids: HashMap<String, u32> = HashMap::new();
        let mut current: Option<(String, String)> = None;
        loop {
            conn.process(Duration::from_millis(1000))?;

            // Collapse a burst (fast tabbing) to the last object that gained focus.
            let mut gained: Option<FocusEvent> = None;
            while let Ok(ev) = rx.try_recv() {
                if ev.gained {
                    gained = Some(ev);
                    continue;
                }
                if gained
                    .as_ref()
                    .is_some_and(|g| g.sender == ev.sender && g.path == ev.path)
                {
                    gained = None;
                }
                if current
                    .as_ref()
                    .is_some_and(|(s, p)| *s == ev.sender && *p == ev.path)
                {
                    current = None;
                    set_focused(None);
                }
            }
            let Some(ev) = gained else { continue };

            let (role, states) = {
                let object = conn.with_proxy(ev.sender.as_str(), ev.path.as_str(), CALL_TIMEOUT);
                let role = object
                    .method_call(ACCESSIBLE, "GetRole", ())
                    .map(|(role,): (u32,)| role)
                    .unwrap_or(0);
                let states = object
                    .method_call(ACCESSIBLE, "GetState", ())
                    .map(|(states,): (Vec<u32>,)| states)
                    .unwrap_or_default();
                (role, states)
            };

            if pids.len() > 256 {
                pids.clear();
            }
            let pid = match pids.get(&ev.sender) {
                Some(pid) => *pid,
                None => {
                    let daemon = conn.with_proxy(
                        "org.freedesktop.DBus",
                        "/org/freedesktop/DBus",
                        CALL_TIMEOUT,
                    );
                    let pid = daemon
                        .method_call(
                            "org.freedesktop.DBus",
                            "GetConnectionUnixProcessID",
                            (ev.sender.as_str(),),
                        )
                        .map(|(pid,): (u32,)| pid)
                        .unwrap_or(0);
                    pids.insert(ev.sender.clone(), pid);
                    pid
                }
            };

            set_focused(Some(Focused {
                pid,
                editable: is_editable(role, &states),
            }));
            current = Some((ev.sender, ev.path));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDITABLE_BIT: u32 = 1 << 7;
    const FOCUSED_BIT: u32 = 1 << 12;
    const ROLE_ENTRY: u32 = 79;
    const ROLE_DOCUMENT_WEB: u32 = 95;

    #[test]
    fn reads_states_from_both_words() {
        assert!(has_state(&[EDITABLE_BIT, 0], 7));
        assert!(!has_state(&[FOCUSED_BIT, 0], 7));
        // Same layout as at-spi2-core's BITARRAY_SET: word n >> 5, bit n & 31.
        // ATSPI_STATE_READ_ONLY = 43 lives in the second word.
        assert!(has_state(&[0, 1 << (43 - 32)], 43));
        assert!(!has_state(&[], 7));
        assert!(!has_state(&[u32::MAX], 43));
    }

    #[test]
    fn text_entry_is_editable_but_web_document_and_terminal_are_not() {
        assert!(is_editable(ROLE_ENTRY, &[EDITABLE_BIT | FOCUSED_BIT, 0]));
        assert!(!is_editable(ROLE_DOCUMENT_WEB, &[FOCUSED_BIT, 0]));
        assert!(!is_editable(ROLE_TERMINAL, &[EDITABLE_BIT | FOCUSED_BIT, 0]));
        assert!(!is_editable(ROLE_ENTRY, &[]));
    }

    #[test]
    fn stored_focus_only_counts_for_the_active_window() {
        let entry = Some(Focused {
            pid: 100,
            editable: true,
        });
        assert!(editable_for(entry, 100));
        assert!(!editable_for(entry, 200));
        // Unknown window pid (e.g. stock GNOME Wayland) or unknown owner: no proof, so false.
        assert!(!editable_for(entry, 0));
        assert!(!editable_for(
            Some(Focused {
                pid: 0,
                editable: true
            }),
            200
        ));
        assert!(!editable_for(
            Some(Focused {
                pid: 100,
                editable: false
            }),
            100
        ));
        assert!(!editable_for(None, 100));
    }
}
