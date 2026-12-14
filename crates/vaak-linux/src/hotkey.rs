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
use vaak_core::ports::{CapturedKey, HotkeyEvent, HotkeyProvider};

/// Pure, testable state machine implementing push-to-talk, double-tap hands-free,
/// `Right Alt + Shift` structured override, and `Esc` cancel.
#[derive(Debug)]
pub struct HotkeyStateMachine {
    alt_down: bool,
    shift_down: bool,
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
            recording: false,
            hands_free: false,
            press_started: None,
            last_quick_tap: None,
        }
    }

    pub fn on_shift(&mut self, down: bool) {
        self.shift_down = down;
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
                return Some(HotkeyEvent::StartRecording {
                    structured_override: self.shift_down,
                });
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
        self.capture_mode.store(enabled, Ordering::SeqCst);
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
                println!(
                    "[HOTKEY] Listening on {started_evdev} evdev keyboard device(s) (Right Alt / Shift / Esc)"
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
    for (path, mut dev) in evdev::enumerate() {
        let has_ralt = dev
            .supported_keys()
            .map(|k| k.contains(KeyCode::KEY_RIGHTALT))
            .unwrap_or(false);
        if !has_ralt {
            continue;
        }
        count += 1;
        let sm = Arc::clone(&sm);
        let out_tx = out_tx.clone();
        let double_tap_ms = Arc::clone(&double_tap_ms);
        let paused = Arc::clone(&paused);
        let busy = Arc::clone(&busy);
        let capture_mode = Arc::clone(&capture_mode);
        let key_tx = key_tx.clone();
        let dev_path = path.display().to_string();

        let _ = std::thread::Builder::new()
            .name(format!("vaak-evdev-{count}"))
            .spawn(move || loop {
                let events = match dev.fetch_events() {
                    Ok(ev) => ev,
                    Err(e) => {
                        tracing::warn!("evdev device {dev_path} stopped: {e}");
                        break;
                    }
                };
                for ev in events {
                    if let EventSummary::Key(_, code, val) = ev.destructure() {
                        if val != 0 && val != 1 {
                            continue; // ignore auto-repeat (2)
                        }
                        let down = val == 1;
                        if capture_mode.load(Ordering::Relaxed) {
                            let label = format!("{code:?}");
                            let _ = key_tx.send(CapturedKey {
                                code: label.clone(),
                                label,
                                down,
                            });
                            continue;
                        }
                        let emitted = {
                            let Ok(mut guard) = sm.lock() else {
                                continue;
                            };
                            match code {
                                KeyCode::KEY_LEFTSHIFT | KeyCode::KEY_RIGHTSHIFT => {
                                    guard.on_shift(down);
                                    None
                                }
                                KeyCode::KEY_ESC => guard.on_escape(down),
                                KeyCode::KEY_RIGHTALT => guard.on_right_alt(
                                    down,
                                    Instant::now(),
                                    double_tap_ms.load(Ordering::Relaxed),
                                    paused.load(Ordering::Relaxed),
                                    busy.load(Ordering::Relaxed),
                                ),
                                _ => None,
                            }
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
            // Standard X11/evdev keycodes: Escape=9, Shift_L=50, Shift_R=62, Alt_R/AltGr=108
            let is_down = |keys: &[u8; 32], kc: u8| -> bool {
                let idx = (kc / 8) as usize;
                let bit = 1u8 << (kc % 8);
                keys.get(idx).map(|b| (b & bit) != 0).unwrap_or(false)
            };

            let mut prev_ralt = false;
            let mut prev_shift = false;
            let mut prev_esc = false;

            loop {
                if let Ok(cookie) = conn.query_keymap() {
                    if let Ok(reply) = cookie.reply() {
                        let k = &reply.keys;
                        let ralt = is_down(k, 108);
                        let shift = is_down(k, 50) || is_down(k, 62);
                        let esc = is_down(k, 9);

                        if shift != prev_shift {
                            prev_shift = shift;
                            if let Ok(mut guard) = sm.lock() {
                                guard.on_shift(shift);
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
    fn hold_to_talk_starts_and_stops_with_shift_override() {
        let mut sm = HotkeyStateMachine::new();
        let t0 = Instant::now();
        sm.on_shift(true);
        assert_eq!(
            sm.on_right_alt(true, t0, 350, false, false),
            Some(HotkeyEvent::StartRecording {
                structured_override: true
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
                structured_override: false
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
                structured_override: false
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
