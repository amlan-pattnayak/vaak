//! Global hotkey listener for Linux (Wayland + X11).
//!
//! - Primary backend: `evdev` (`/dev/input/event*`) reading `KEY_RIGHTALT`, `KEY_LEFTSHIFT`,
//!   `KEY_RIGHTSHIFT`, and `KEY_ESC`. Works identically on Wayland and X11 when the user belongs
//!   to the `input` group.
//! - Fallback backend (X11 when `/dev/input` is unreadable): `x11rb` `query_keymap` poller on
//!   `Alt_R` / `ISO_Level3_Shift`, `Shift`, and `Escape` — works on X11 with zero extra permissions.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use crossbeam_channel::Sender;
use vaak_core::ports::{CapturedKey, HotkeyEvent, HotkeyProvider, RecordIntent};

/// Physical Ctrl / Shift state as last seen by the listeners, kept even while capture mode or a
/// busy daemon makes them ignore everything else. Read by `wait_modifiers_released`.
static CTRL_HELD: AtomicBool = AtomicBool::new(false);
static SHIFT_HELD: AtomicBool = AtomicBool::new(false);

#[cfg(any(target_os = "linux", test))]
const MOD_LEFT_CTRL: u8 = 1;
#[cfg(any(target_os = "linux", test))]
const MOD_RIGHT_CTRL: u8 = 2;
#[cfg(any(target_os = "linux", test))]
const MOD_LEFT_SHIFT: u8 = 4;
#[cfg(any(target_os = "linux", test))]
const MOD_RIGHT_SHIFT: u8 = 8;

/// The modifier keys each evdev device currently holds down, as `MOD_*` bits keyed by device.
/// Every keyboard has its own listener thread, so the state is kept per device and per side:
/// releasing Ctrl on one keyboard, or one of two Ctrl keys, must not read as "Ctrl released"
/// while another is still down. The lock also orders the threads' updates, so a stale result
/// can never be published after a newer one.
#[cfg(target_os = "linux")]
static DEVICE_MODS: Mutex<std::collections::BTreeMap<usize, u8>> =
    Mutex::new(std::collections::BTreeMap::new());

/// (Ctrl held, Shift held) across every device's `MOD_*` bits.
#[cfg(any(target_os = "linux", test))]
fn held_modifiers(devices: impl Iterator<Item = u8>) -> (bool, bool) {
    let all = devices.fold(0u8, |acc, bits| acc | bits);
    (
        all & (MOD_LEFT_CTRL | MOD_RIGHT_CTRL) != 0,
        all & (MOD_LEFT_SHIFT | MOD_RIGHT_SHIFT) != 0,
    )
}

/// Changes one device's held-modifier bits, then publishes the combined Ctrl / Shift state to
/// `CTRL_HELD` / `SHIFT_HELD` and the state machine, all under one lock.
#[cfg(target_os = "linux")]
fn update_device_modifiers(
    sm: &Mutex<HotkeyStateMachine>,
    device: usize,
    update: impl FnOnce(u8) -> u8,
) {
    let mut mods = DEVICE_MODS.lock().unwrap_or_else(|e| e.into_inner());
    let bits = update(mods.get(&device).copied().unwrap_or(0));
    if bits == 0 {
        mods.remove(&device);
    } else {
        mods.insert(device, bits);
    }
    let (ctrl, shift) = held_modifiers(mods.values().copied());
    CTRL_HELD.store(ctrl, Ordering::Relaxed);
    SHIFT_HELD.store(shift, Ordering::Relaxed);
    if let Ok(mut guard) = sm.lock() {
        guard.on_ctrl(ctrl);
        guard.on_shift(shift);
    }
}

/// Waits until neither Ctrl nor Shift is held, so a voice command's keystrokes are not turned
/// into other shortcuts (`k` into Ctrl+K). Returns false if one is still down at the timeout.
pub fn wait_modifiers_released(timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if !CTRL_HELD.load(Ordering::Relaxed) && !SHIFT_HELD.load(Ordering::Relaxed) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// Pure, testable state machine implementing push-to-talk, double-tap hands-free,
/// `Shift + Right Alt` structured override, `Ctrl + Right Alt` voice command, and `Esc` cancel.
#[derive(Debug)]
pub struct HotkeyStateMachine {
    alt_down: bool,
    shift_down: bool,
    ctrl_down: bool,
    recording: bool,
    hands_free: bool,
    press_started: Option<Instant>,
    last_quick_tap: Option<Instant>,
}

impl HotkeyStateMachine {
    pub fn new() -> Self {
        Self {
            alt_down: false,
            shift_down: false,
            ctrl_down: false,
            recording: false,
            hands_free: false,
            press_started: None,
            last_quick_tap: None,
        }
    }

    pub fn on_shift(&mut self, down: bool) {
        self.shift_down = down;
    }

    pub fn on_ctrl(&mut self, down: bool) {
        self.ctrl_down = down;
    }

    /// Ends any recording because something else now owns the keyboard: Settings has started
    /// recording a key, and from here every key goes to it, the Right Alt release included.
    /// Returns `Cancel` if a recording (held or hands-free) was in progress. `alt_down` is
    /// left alone; it follows the physical key through [`Self::track_right_alt`].
    pub fn cancel_for_key_capture(&mut self) -> Option<HotkeyEvent> {
        self.hands_free = false;
        self.press_started = None;
        self.last_quick_tap = None;
        if self.recording {
            self.recording = false;
            return Some(HotkeyEvent::Cancel);
        }
        None
    }

    /// Follows the physical Right Alt while key capture has the keyboard, so a release during
    /// capture is not missed and a later auto-repeat is not taken for a new press.
    pub fn track_right_alt(&mut self, down: bool) {
        self.alt_down = down;
    }

    pub fn on_escape(&mut self, down: bool) -> Option<HotkeyEvent> {
        if down && self.recording {
            self.recording = false;
            self.hands_free = false;
            self.press_started = None;
            self.last_quick_tap = None;
            return Some(HotkeyEvent::Cancel);
        }
        None
    }

    pub fn on_right_alt(
        &mut self,
        down: bool,
        now: Instant,
        double_tap_ms: u64,
        paused: bool,
        busy: bool,
    ) -> Option<HotkeyEvent> {
        if paused {
            self.alt_down = down;
            return None;
        }
        if down {
            if self.alt_down {
                return None; // key auto-repeat
            }
            self.alt_down = true;
            if self.recording && self.hands_free {
                self.recording = false;
                self.hands_free = false;
                self.press_started = None;
                self.last_quick_tap = None;
                return Some(HotkeyEvent::StopRecording);
            }
            if busy {
                return None;
            }
            self.press_started = Some(now);
            // The intent is fixed by the modifiers held at this moment.
            let intent = RecordIntent::from_modifiers(self.ctrl_down, self.shift_down);
            // A command is hold-to-run only: letting go of Right Alt always ends it, so a
            // second tap inside the double-tap window never makes it hands-free.
            if intent == RecordIntent::Command {
                self.last_quick_tap = None;
            }
            let is_double_tap = self
                .last_quick_tap
                .map(|t| now.saturating_duration_since(t) <= Duration::from_millis(double_tap_ms))
                .unwrap_or(false);
            if is_double_tap {
                self.hands_free = true;
                self.last_quick_tap = None;
            }
            if !self.recording {
                self.recording = true;
                return Some(HotkeyEvent::StartRecording { intent });
            }
            None
        } else {
            if !self.alt_down {
                return None;
            }
            self.alt_down = false;
            let held = self
                .press_started
                .take()
                .map(|t| now.saturating_duration_since(t))
                .unwrap_or_default();
            if !self.recording {
                return None;
            }
            if self.hands_free {
                return None; // stays recording until next Right Alt press or Esc
            }
            if held < Duration::from_millis(200) {
                self.last_quick_tap = Some(now);
            } else {
                self.last_quick_tap = None;
            }
            self.recording = false;
            Some(HotkeyEvent::StopRecording)
        }
    }
}

impl Default for HotkeyStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

pub struct LinuxHotkeyProvider {
    double_tap_ms: Arc<AtomicU64>,
    paused: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
    capture_mode: Arc<AtomicBool>,
    key_tx: tokio::sync::broadcast::Sender<CapturedKey>,
    /// The evdev listeners' state machine and event channel, set by `start` once they are
    /// running. Lets `set_capture_mode` end a recording at once instead of waiting for the
    /// next key. Stays `None` on the X11 keymap fallback, which has no key capture.
    live: Mutex<Option<(Arc<Mutex<HotkeyStateMachine>>, Sender<HotkeyEvent>)>>,
}

impl LinuxHotkeyProvider {
    pub fn new(double_tap_ms: u64) -> Self {
        let (key_tx, _) = tokio::sync::broadcast::channel::<CapturedKey>(64);
        Self {
            double_tap_ms: Arc::new(AtomicU64::new(double_tap_ms)),
            paused: Arc::new(AtomicBool::new(false)),
            busy: Arc::new(AtomicBool::new(false)),
            capture_mode: Arc::new(AtomicBool::new(false)),
            key_tx,
            live: Mutex::new(None),
        }
    }

    pub fn set_double_tap_ms(&self, ms: u64) {
        self.double_tap_ms.store(ms, Ordering::SeqCst);
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::SeqCst);
    }

    pub fn set_busy(&self, busy: bool) {
        self.busy.store(busy, Ordering::SeqCst);
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    pub fn set_capture_mode(&self, enabled: bool) {
        let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        let Some((sm, out_tx)) = live.as_ref() else {
            // No evdev listeners (not started, or the X11 keymap fallback, which cannot
            // deliver captured keys and ignores this flag). Nothing is cancelled: ending a
            // dictation for a capture that cannot work would only lose the dictation.
            self.capture_mode.store(enabled, Ordering::SeqCst);
            return;
        };
        // The state-machine lock is held across the flag, the cancel and the send. The
        // listeners take the same lock to read the flag, change state and send their event,
        // so events reach the daemon in the order the state changed: a `Cancel` can never
        // overtake the `StartRecording` it cancels, and no press can start a recording after
        // capture is on.
        let mut machine = sm.lock().unwrap_or_else(|e| e.into_inner());
        self.capture_mode.store(enabled, Ordering::SeqCst);
        if enabled {
            // A recording in progress would never see its Right Alt release: end it now.
            if let Some(evt) = machine.cancel_for_key_capture() {
                let _ = out_tx.send(evt);
            }
        }
    }

    pub fn subscribe_keys(&self) -> tokio::sync::broadcast::Receiver<CapturedKey> {
        self.key_tx.subscribe()
    }
}

impl HotkeyProvider for LinuxHotkeyProvider {
    fn start(&self, out_tx: Sender<HotkeyEvent>) -> Result<()> {
        #[cfg(target_os = "linux")]
        {
            let sm = Arc::new(Mutex::new(HotkeyStateMachine::new()));
            let started_evdev = start_evdev_listeners(
                Arc::clone(&sm),
                out_tx.clone(),
                Arc::clone(&self.double_tap_ms),
                Arc::clone(&self.paused),
                Arc::clone(&self.busy),
                Arc::clone(&self.capture_mode),
                self.key_tx.clone(),
            );
            if started_evdev > 0 {
                *self.live.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some((Arc::clone(&sm), out_tx.clone()));
                println!(
                    "[HOTKEY] Listening on {started_evdev} evdev keyboard device(s) (Right Alt / Shift / Ctrl / Esc)"
                );
                return Ok(());
            }

            if std::env::var_os("DISPLAY").map(|v| !v.is_empty()).unwrap_or(false) {
                println!(
                    "[HOTKEY] /dev/input/event* not readable; falling back to X11 keymap listener (run `sudo usermod -aG input $USER` for Wayland + evdev)."
                );
                start_x11_fallback_listener(
                    sm,
                    out_tx,
                    Arc::clone(&self.double_tap_ms),
                    Arc::clone(&self.paused),
                    Arc::clone(&self.busy),
                );
                return Ok(());
            }

            eprintln!(
                "[HOTKEY] Cannot read /dev/input/event* and no X11 DISPLAY found. Add your user to the `input` group (`sudo usermod -aG input $USER`) and log out/in."
            );
            Ok(())
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = out_tx;
            Ok(())
        }
    }
}

/// Checks whether at least one readable keyboard exists under `/dev/input/event*`.
#[cfg(target_os = "linux")]
pub fn evdev_keyboard_count() -> usize {
    evdev::enumerate()
        .filter(|(_, dev)| {
            dev.supported_keys()
                .map(|k| k.contains(evdev::KeyCode::KEY_RIGHTALT))
                .unwrap_or(false)
        })
        .count()
}

#[cfg(not(target_os = "linux"))]
pub fn evdev_keyboard_count() -> usize {
    0
}

#[cfg(target_os = "linux")]
fn start_evdev_listeners(
    sm: Arc<Mutex<HotkeyStateMachine>>,
    out_tx: Sender<HotkeyEvent>,
    double_tap_ms: Arc<AtomicU64>,
    paused: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
    capture_mode: Arc<AtomicBool>,
    key_tx: tokio::sync::broadcast::Sender<CapturedKey>,
) -> usize {
    use evdev::{EventSummary, KeyCode};

    let mut count = 0usize;
    for (device_id, (path, mut dev)) in evdev::enumerate().enumerate() {
        let (has_ralt, has_modifier) = dev
            .supported_keys()
            .map(|k| {
                (
                    k.contains(KeyCode::KEY_RIGHTALT),
                    k.contains(KeyCode::KEY_LEFTCTRL)
                        || k.contains(KeyCode::KEY_RIGHTCTRL)
                        || k.contains(KeyCode::KEY_LEFTSHIFT)
                        || k.contains(KeyCode::KEY_RIGHTSHIFT),
                )
            })
            .unwrap_or((false, false));
        // A device with Ctrl or Shift but no Right Alt (a macro pad, a split keyboard half) is
        // still listened to, for its modifiers only: Ctrl held there must make Right Alt on
        // another keyboard a command, not dictation.
        if !has_ralt && !has_modifier {
            continue;
        }
        if has_ralt {
            count += 1;
        }
        let sm = Arc::clone(&sm);
        let out_tx = out_tx.clone();
        let double_tap_ms = Arc::clone(&double_tap_ms);
        let paused = Arc::clone(&paused);
        let busy = Arc::clone(&busy);
        let capture_mode = Arc::clone(&capture_mode);
        let key_tx = key_tx.clone();
        let dev_path = path.display().to_string();

        let _ = std::thread::Builder::new()
            .name(format!("vaak-evdev-{device_id}"))
            .spawn(move || loop {
                let events = match dev.fetch_events() {
                    Ok(ev) => ev,
                    Err(e) => {
                        tracing::warn!("evdev device {dev_path} stopped: {e}");
                        // An unplugged keyboard holds nothing down any more.
                        update_device_modifiers(&sm, device_id, |_| 0);
                        break;
                    }
                };
                for ev in events {
                    if let EventSummary::Key(_, code, val) = ev.destructure() {
                        if val != 0 && val != 1 {
                            continue; // ignore auto-repeat (2)
                        }
                        let down = val == 1;
                        // Modifiers are tracked before anything can skip the event, so a
                        // release seen in capture mode is never lost.
                        let modifier = match code {
                            KeyCode::KEY_LEFTCTRL => Some(MOD_LEFT_CTRL),
                            KeyCode::KEY_RIGHTCTRL => Some(MOD_RIGHT_CTRL),
                            KeyCode::KEY_LEFTSHIFT => Some(MOD_LEFT_SHIFT),
                            KeyCode::KEY_RIGHTSHIFT => Some(MOD_RIGHT_SHIFT),
                            _ => None,
                        };
                        if let Some(bit) = modifier {
                            update_device_modifiers(&sm, device_id, |bits| {
                                if down {
                                    bits | bit
                                } else {
                                    bits & !bit
                                }
                            });
                        }
                        if !has_ralt {
                            continue; // modifier-only device
                        }
                        // One lock for the capture check, the state change and the send
                        // (the channel is unbounded, so the send never waits). See
                        // `set_capture_mode`, which takes the same lock.
                        let Ok(mut guard) = sm.lock() else {
                            continue;
                        };
                        if capture_mode.load(Ordering::SeqCst) {
                            if code == KeyCode::KEY_RIGHTALT {
                                guard.track_right_alt(down);
                            }
                            drop(guard);
                            let label = format!("{code:?}");
                            let _ = key_tx.send(CapturedKey {
                                code: label.clone(),
                                label,
                                down,
                            });
                            continue;
                        }
                        let emitted = match code {
                            KeyCode::KEY_ESC => guard.on_escape(down),
                            KeyCode::KEY_RIGHTALT => guard.on_right_alt(
                                down,
                                Instant::now(),
                                double_tap_ms.load(Ordering::Relaxed),
                                paused.load(Ordering::Relaxed),
                                busy.load(Ordering::Relaxed),
                            ),
                            _ => None,
                        };
                        if let Some(evt) = emitted {
                            let _ = out_tx.send(evt);
                        }
                    }
                }
            });
    }
    count
}

#[cfg(target_os = "linux")]
fn start_x11_fallback_listener(
    sm: Arc<Mutex<HotkeyStateMachine>>,
    out_tx: Sender<HotkeyEvent>,
    double_tap_ms: Arc<AtomicU64>,
    paused: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
) {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::ConnectionExt;

    let _ = std::thread::Builder::new()
        .name("vaak-x11-hotkey".into())
        .spawn(move || {
            let Ok((conn, _)) = x11rb::connect(None) else {
                tracing::error!("X11 fallback hotkey failed to connect to DISPLAY");
                return;
            };
            // X11 keycodes are evdev codes + 8: Escape=9, Control_L=37 (29+8), Shift_L=50,
            // Shift_R=62, Control_R=105 (97+8), Alt_R/AltGr=108
            let is_down = |keys: &[u8; 32], kc: u8| -> bool {
                let idx = (kc / 8) as usize;
                let bit = 1u8 << (kc % 8);
                keys.get(idx).map(|b| (b & bit) != 0).unwrap_or(false)
            };

            let mut prev_ralt = false;
            let mut prev_shift = false;
            let mut prev_ctrl = false;
            let mut prev_esc = false;

            loop {
                if let Ok(cookie) = conn.query_keymap() {
                    if let Ok(reply) = cookie.reply() {
                        let k = &reply.keys;
                        let ralt = is_down(k, 108);
                        let shift = is_down(k, 50) || is_down(k, 62);
                        let ctrl = is_down(k, 37) || is_down(k, 105);
                        let esc = is_down(k, 9);

                        if shift != prev_shift {
                            prev_shift = shift;
                            SHIFT_HELD.store(shift, Ordering::Relaxed);
                            if let Ok(mut guard) = sm.lock() {
                                guard.on_shift(shift);
                            }
                        }
                        // A poll cannot tell which key went down first. When Ctrl and Right Alt
                        // both appear in one 12 ms snapshot, Ctrl is applied first, so the
                        // press counts as a command: a chord pressed that close together is
                        // far more likely a command than dictation, and a command never types.
                        if ctrl != prev_ctrl {
                            prev_ctrl = ctrl;
                            CTRL_HELD.store(ctrl, Ordering::Relaxed);
                            if let Ok(mut guard) = sm.lock() {
                                guard.on_ctrl(ctrl);
                            }
                        }
                        if esc != prev_esc {
                            prev_esc = esc;
                            let ev = sm.lock().ok().and_then(|mut g| g.on_escape(esc));
                            if let Some(e) = ev {
                                let _ = out_tx.send(e);
                            }
                        }
                        if ralt != prev_ralt {
                            prev_ralt = ralt;
                            let ev = sm.lock().ok().and_then(|mut g| {
                                g.on_right_alt(
                                    ralt,
                                    Instant::now(),
                                    double_tap_ms.load(Ordering::Relaxed),
                                    paused.load(Ordering::Relaxed),
                                    busy.load(Ordering::Relaxed),
                                )
                            });
                            if let Some(e) = ev {
                                let _ = out_tx.send(e);
                            }
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(12));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_held_at_right_alt_down_starts_a_command() {
        let mut sm = HotkeyStateMachine::new();
        let t0 = Instant::now();
        sm.on_ctrl(true);
        sm.on_shift(true); // Ctrl wins over Shift
        assert_eq!(
            sm.on_right_alt(true, t0, 350, false, false),
            Some(HotkeyEvent::StartRecording {
                intent: RecordIntent::Command
            })
        );
        assert_eq!(
            sm.on_right_alt(false, t0 + Duration::from_millis(600), 350, false, false),
            Some(HotkeyEvent::StopRecording)
        );
        // Ctrl released while the daemon was busy: the next press is plain dictation.
        sm.on_ctrl(false);
        sm.on_shift(false);
        assert_eq!(
            sm.on_right_alt(true, t0 + Duration::from_secs(5), 350, false, false),
            Some(HotkeyEvent::StartRecording {
                intent: RecordIntent::Dictate
            })
        );
    }

    #[test]
    fn modifiers_are_combined_across_sides_and_devices() {
        // Two keyboards hold Left Ctrl; one lets go. Ctrl is still held.
        assert_eq!(held_modifiers([0, MOD_LEFT_CTRL].into_iter()), (true, false));
        // Right Ctrl on one device, Left Shift on another.
        assert_eq!(
            held_modifiers([MOD_RIGHT_CTRL, MOD_LEFT_SHIFT].into_iter()),
            (true, true)
        );
        assert_eq!(held_modifiers([0u8, 0].into_iter()), (false, false));
        assert_eq!(held_modifiers(std::iter::empty()), (false, false));
    }

    #[test]
    fn key_capture_ends_a_recording_in_progress() {
        let t0 = Instant::now();
        // Held: Right Alt is down and a command is being recorded.
        let mut sm = HotkeyStateMachine::new();
        sm.on_ctrl(true);
        assert!(sm.on_right_alt(true, t0, 350, false, false).is_some());
        assert_eq!(sm.cancel_for_key_capture(), Some(HotkeyEvent::Cancel));
        // The release is seen during capture; nothing further is emitted for it.
        sm.track_right_alt(false);
        sm.on_ctrl(false);
        // After capture a fresh press starts a fresh recording.
        assert_eq!(
            sm.on_right_alt(true, t0 + Duration::from_secs(3), 350, false, false),
            Some(HotkeyEvent::StartRecording {
                intent: RecordIntent::Dictate
            })
        );

        // Held, and capture ends before the key is released: the late release stops nothing.
        let mut sm = HotkeyStateMachine::new();
        assert!(sm.on_right_alt(true, t0, 350, false, false).is_some());
        assert_eq!(sm.cancel_for_key_capture(), Some(HotkeyEvent::Cancel));
        assert_eq!(
            sm.on_right_alt(false, t0 + Duration::from_secs(1), 350, false, false),
            None
        );

        // Hands-free (double tap).
        let mut sm = HotkeyStateMachine::new();
        sm.on_right_alt(true, t0, 350, false, false);
        sm.on_right_alt(false, t0 + Duration::from_millis(80), 350, false, false);
        sm.on_right_alt(true, t0 + Duration::from_millis(200), 350, false, false);
        sm.on_right_alt(false, t0 + Duration::from_millis(260), 350, false, false);
        assert_eq!(sm.cancel_for_key_capture(), Some(HotkeyEvent::Cancel));
        // It is over: the next press starts a new recording, it does not "stop" the old one.
        assert_eq!(
            sm.on_right_alt(true, t0 + Duration::from_secs(3), 350, false, false),
            Some(HotkeyEvent::StartRecording {
                intent: RecordIntent::Dictate
            })
        );

        // Nothing being recorded: nothing to cancel.
        assert_eq!(HotkeyStateMachine::new().cancel_for_key_capture(), None);
    }

    #[test]
    fn a_command_inside_the_double_tap_window_is_never_hands_free() {
        let mut sm = HotkeyStateMachine::new();
        let t0 = Instant::now();
        // A quick plain tap...
        sm.on_right_alt(true, t0, 350, false, false);
        sm.on_right_alt(false, t0 + Duration::from_millis(80), 350, false, false);
        // ...then the command chord inside the double-tap window.
        sm.on_ctrl(true);
        assert_eq!(
            sm.on_right_alt(true, t0 + Duration::from_millis(200), 350, false, false),
            Some(HotkeyEvent::StartRecording {
                intent: RecordIntent::Command
            })
        );
        // Releasing Right Alt ends the command; it did not become hands-free.
        assert_eq!(
            sm.on_right_alt(false, t0 + Duration::from_millis(900), 350, false, false),
            Some(HotkeyEvent::StopRecording)
        );
    }

    #[test]
    fn ctrl_pressed_after_right_alt_does_not_change_the_intent() {
        let mut sm = HotkeyStateMachine::new();
        let t0 = Instant::now();
        assert_eq!(
            sm.on_right_alt(true, t0, 350, false, false),
            Some(HotkeyEvent::StartRecording {
                intent: RecordIntent::Dictate
            })
        );
        sm.on_ctrl(true);
        assert_eq!(
            sm.on_right_alt(false, t0 + Duration::from_millis(600), 350, false, false),
            Some(HotkeyEvent::StopRecording)
        );
    }

    #[test]
    fn hold_to_talk_starts_and_stops_with_shift_override() {
        let mut sm = HotkeyStateMachine::new();
        let t0 = Instant::now();
        sm.on_shift(true);
        assert_eq!(
            sm.on_right_alt(true, t0, 350, false, false),
            Some(HotkeyEvent::StartRecording {
                intent: RecordIntent::Structured
            })
        );
        assert_eq!(
            sm.on_right_alt(false, t0 + Duration::from_millis(600), 350, false, false),
            Some(HotkeyEvent::StopRecording)
        );
    }

    #[test]
    fn double_tap_engages_hands_free_until_next_tap_or_esc() {
        let mut sm = HotkeyStateMachine::new();
        let t0 = Instant::now();
        assert_eq!(
            sm.on_right_alt(true, t0, 350, false, false),
            Some(HotkeyEvent::StartRecording {
                intent: RecordIntent::Dictate
            })
        );
        assert_eq!(
            sm.on_right_alt(false, t0 + Duration::from_millis(80), 350, false, false),
            Some(HotkeyEvent::StopRecording)
        );
        // Second tap within 350ms enters hands-free
        assert_eq!(
            sm.on_right_alt(true, t0 + Duration::from_millis(200), 350, false, false),
            Some(HotkeyEvent::StartRecording {
                intent: RecordIntent::Dictate
            })
        );
        // Releasing in hands-free does NOT stop
        assert_eq!(
            sm.on_right_alt(false, t0 + Duration::from_millis(260), 350, false, false),
            None
        );
        // Pressing Escape cancels
        assert_eq!(sm.on_escape(true), Some(HotkeyEvent::Cancel));
    }
}
