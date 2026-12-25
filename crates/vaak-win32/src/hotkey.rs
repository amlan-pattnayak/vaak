#[cfg(windows)]
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
#[cfg(windows)]
use std::sync::{Arc, OnceLock};
#[cfg(windows)]
use std::thread;
#[cfg(windows)]
use std::time::{Duration, Instant};

#[cfg(windows)]
use anyhow::{anyhow, Result};
#[cfg(windows)]
use crossbeam_channel::{bounded, Sender};
#[cfg(windows)]
use tokio::sync::broadcast;
#[cfg(windows)]
use vaak_core::ports::{CapturedKey, HotkeyEvent, HotkeyProvider, RecordIntent};
#[cfg(windows)]
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN,
    VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, SetTimer, SetWindowsHookExW, TranslateMessage,
    UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, MSG,
    WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
};

#[cfg(windows)]
#[derive(Debug, Clone, Copy)]
struct RawKey {
    vk: u16,
    is_down: bool,
    is_extended: bool,
    /// Whether a real Ctrl / Shift was physically held when this key entered the hook. Read
    /// there, not later on the state-machine thread, so the answer belongs to this key press
    /// even if the modifier is released before the thread gets to it. Only used for Right Alt.
    ctrl: bool,
    shift: bool,
}

/// True between the key-down and key-up of the Left Ctrl that Windows generates alongside Right
/// Alt on AltGr layouts. It is not a key the user pressed. Only touched on the hook thread.
#[cfg(windows)]
static ALTGR_CTRL_DOWN: AtomicBool = AtomicBool::new(false);
/// Whether the real Left Ctrl was held just before that generated Ctrl arrived. While the
/// generated one is down the OS reports Left Ctrl as held, so this is the only honest reading.
#[cfg(windows)]
static LCTRL_BEFORE_ALTGR: AtomicBool = AtomicBool::new(false);

/// Scan-code bit that marks the Left Ctrl Windows generates for AltGr (a real Left Ctrl is 0x1D,
/// the generated one 0x21D).
#[cfg(windows)]
const ALTGR_CTRL_SCAN_BIT: u32 = 0x200;

/// Decides whether the hook swallows Esc. During a voice command (Ctrl + Right Alt) Ctrl is
/// physically held, so an Esc that cancels it would reach Windows as Ctrl+Esc and open the
/// Start menu.
///
/// Only the hook thread reads or writes this, in the order the keys arrive. The state-machine
/// thread runs later and may still be working through older keys, so it has no say here: a
/// write made for an earlier press could otherwise undo the suppression for the current one.
#[cfg(any(windows, test))]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct EscGate {
    /// A command chord is held: Right Alt went down with Ctrl held, and is not yet up.
    chord: bool,
    /// The current Esc press was swallowed, so its auto-repeats and key-up are too.
    latched: bool,
}

#[cfg(any(windows, test))]
impl EscGate {
    const fn new() -> Self {
        Self {
            chord: false,
            latched: false,
        }
    }

    /// First key-down of a Right Alt press (not an auto-repeat).
    fn right_alt_down(&mut self, ctrl: bool, paused: bool, capture: bool) {
        self.chord = ctrl && !paused && !capture;
    }

    /// A command is hold-to-run, so letting go of Right Alt always ends the chord.
    fn right_alt_up(&mut self) {
        self.chord = false;
    }

    /// Returns whether this Esc event is swallowed. A new press is swallowed only while the
    /// chord is held with Ctrl still down (otherwise there is no Ctrl+Esc to prevent) and
    /// Settings is not recording a key.
    fn escape(&mut self, down: bool, ctrl_held: bool, capture: bool) -> bool {
        if down {
            self.latched = self.latched || (self.chord && ctrl_held && !capture);
            self.latched
        } else {
            std::mem::take(&mut self.latched)
        }
    }
}

#[cfg(windows)]
static ESC_GATE: std::sync::Mutex<EscGate> = std::sync::Mutex::new(EscGate::new());
/// Mirror of the key-capture flag readable from the hook: while Settings is recording a key,
/// Esc belongs to it, so a new Esc press is never swallowed.
#[cfg(windows)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Waits until neither Ctrl nor Shift is held, so a voice command's keystrokes are not turned
/// into other shortcuts (`k` into Ctrl+K). Returns false if one is still down at the timeout.
#[cfg(windows)]
pub fn wait_modifiers_released(timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        let held = unsafe {
            GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 || GetAsyncKeyState(VK_SHIFT.0 as i32) < 0
        };
        if !held {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(15));
    }
}

#[cfg(windows)]
static RAW_KEY_TX: OnceLock<Sender<RawKey>> = OnceLock::new();

/// Mirror of `Win32HotkeyProvider::paused` readable from the hook callback: while paused,
/// Right-Alt passes through untouched so AltGr layouts and Alt menus behave normally.
#[cfg(windows)]
static HOOK_PAUSED: AtomicBool = AtomicBool::new(false);

/// Set by `set_paused(true)` and consumed by the state machine thread, which then cancels any
/// recording in progress and resets its press state. A latch rather than a comparison with the
/// last seen pause flag, so a pause-then-unpause the thread has not looked at yet still cancels.
#[cfg(windows)]
static PAUSE_PENDING: AtomicBool = AtomicBool::new(false);
/// Set by `set_capture_mode(true)` and consumed by the state machine thread, which then cancels
/// any recording in progress. While Settings records a key the thread hands every key to it,
/// the Right Alt release included, so a recording still running would never be told to stop.
#[cfg(windows)]
static CAPTURE_PENDING: AtomicBool = AtomicBool::new(false);

/// Inert raw event (vk 0 is never a real key) that `set_paused` sends to wake the state machine
/// out of its `recv_timeout`, so a pause cancels the recording now rather than on the next key.
#[cfg(windows)]
const WAKE_VK: u16 = 0;

/// Swallow-or-pass decision for the Right-Alt press in progress, fixed on its first key-down
/// and reused for auto-repeats and the key-up, so apps always see a balanced down/up pair
/// (never a stuck Alt) even if pause is toggled mid-press. Only touched on the hook thread.
#[cfg(windows)]
static RALT_PRESS: AtomicU8 = AtomicU8::new(RALT_UP);
#[cfg(windows)]
const RALT_UP: u8 = 0;
#[cfg(windows)]
const RALT_SWALLOWED: u8 = 1;
#[cfg(windows)]
const RALT_PASSED: u8 = 2;

/// Converts a Win32 virtual key code + extended flag into `(code, label)` for the settings hotkey recorder.
#[cfg(windows)]
fn vk_to_captured(vk: u16, is_extended: bool, down: bool) -> Option<CapturedKey> {
    let (code, label) = match vk {
        x if x == VK_RMENU.0 && is_extended => ("AltRight".to_string(), "Right Alt".to_string()),
        x if x == VK_LMENU.0 => ("AltLeft".to_string(), "Left Alt".to_string()),
        x if x == VK_RCONTROL.0 => ("ControlRight".to_string(), "Right Ctrl".to_string()),
        x if x == VK_LCONTROL.0 || x == VK_CONTROL.0 => {
            ("ControlLeft".to_string(), "Left Ctrl".to_string())
        }
        x if x == VK_RSHIFT.0 => ("ShiftRight".to_string(), "Right Shift".to_string()),
        x if x == VK_LSHIFT.0 => ("ShiftLeft".to_string(), "Left Shift".to_string()),
        x if x == VK_LWIN.0 => ("MetaLeft".to_string(), "Left Win".to_string()),
        x if x == VK_RWIN.0 => ("MetaRight".to_string(), "Right Win".to_string()),
        x if x == VK_SPACE.0 => ("Space".to_string(), "Space".to_string()),
        x if x == VK_ESCAPE.0 => ("Escape".to_string(), "Esc".to_string()),
        0x70..=0x87 => {
            let n = vk - 0x70 + 1;
            (format!("F{n}"), format!("F{n}"))
        }
        0x41..=0x5A => {
            let ch = (vk as u8) as char;
            (format!("Key{ch}"), ch.to_string())
        }
        0x30..=0x39 => {
            let ch = (vk as u8) as char;
            (format!("Digit{ch}"), ch.to_string())
        }
        _ => return None,
    };
    Some(CapturedKey { code, label, down })
}

#[cfg(windows)]
unsafe extern "system" fn low_level_kb_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        if is_down || is_up {
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let is_injected = (kb.flags.0 & LLKHF_INJECTED.0) != 0;
            if !is_injected {
                let is_extended = (kb.flags.0 & LLKHF_EXTENDED.0) != 0;
                let vk = kb.vkCode as u16;
                // Inside this callback the OS key state does not yet include the key being
                // delivered, so these reads describe the moment just before it.
                if vk == VK_LCONTROL.0 && (kb.scanCode & ALTGR_CTRL_SCAN_BIT) != 0 {
                    if !is_down {
                        ALTGR_CTRL_DOWN.store(false, Ordering::Relaxed);
                    } else if !ALTGR_CTRL_DOWN.swap(true, Ordering::Relaxed) {
                        // First key-down, not an auto-repeat: Left Ctrl still reads as the user
                        // left it.
                        LCTRL_BEFORE_ALTGR.store(
                            GetAsyncKeyState(VK_LCONTROL.0 as i32) < 0,
                            Ordering::Relaxed,
                        );
                    }
                }
                let (ctrl, shift) = if vk == VK_RMENU.0 && is_extended && is_down {
                    let left_ctrl = if ALTGR_CTRL_DOWN.load(Ordering::Relaxed) {
                        LCTRL_BEFORE_ALTGR.load(Ordering::Relaxed)
                    } else {
                        GetAsyncKeyState(VK_LCONTROL.0 as i32) < 0
                    };
                    (
                        left_ctrl || GetAsyncKeyState(VK_RCONTROL.0 as i32) < 0,
                        GetAsyncKeyState(VK_SHIFT.0 as i32) < 0,
                    )
                } else {
                    (false, false)
                };
                // Each use of the gate takes the lock briefly; it is never held across
                // `CallNextHookEx`.
                let swallow_esc = vk == VK_ESCAPE.0
                    && ESC_GATE.lock().unwrap_or_else(|e| e.into_inner()).escape(
                        is_down,
                        GetAsyncKeyState(VK_CONTROL.0 as i32) < 0,
                        CAPTURE_ACTIVE.load(Ordering::SeqCst),
                    );
                if let Some(tx) = RAW_KEY_TX.get() {
                    let _ = tx.try_send(RawKey {
                        vk,
                        is_down,
                        is_extended,
                        ctrl,
                        shift,
                    });
                }
                if swallow_esc {
                    return LRESULT(1);
                }
                // Swallow Right-Alt so Notepad/Chrome/Office never open Alt menu keytips ([F] [E] [V]),
                // unless vaak is paused: then it passes through (AltGr for @ { € on intl layouts).
                if vk == VK_RMENU.0 && is_extended {
                    let paused = HOOK_PAUSED.load(Ordering::Relaxed);
                    let swallow = if is_down {
                        let mut state = RALT_PRESS.load(Ordering::Relaxed);
                        if state == RALT_UP {
                            state = if paused { RALT_PASSED } else { RALT_SWALLOWED };
                            RALT_PRESS.store(state, Ordering::Relaxed);
                            // A command chord suppresses Esc from this moment, not from
                            // when the state machine gets to this key.
                            ESC_GATE
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .right_alt_down(
                                    ctrl,
                                    paused,
                                    CAPTURE_ACTIVE.load(Ordering::SeqCst),
                                );
                        }
                        state == RALT_SWALLOWED
                    } else {
                        ESC_GATE
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .right_alt_up();
                        match RALT_PRESS.swap(RALT_UP, Ordering::Relaxed) {
                            RALT_SWALLOWED => true,
                            RALT_PASSED => false,
                            // Key-up without an observed key-down: fall back to the current mode.
                            _ => !paused,
                        }
                    };
                    if swallow {
                        return LRESULT(1);
                    }
                }
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

#[cfg(windows)]
pub struct Win32HotkeyProvider {
    double_tap_ms: Arc<AtomicU64>,
    paused: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
    capture_mode: Arc<AtomicBool>,
    key_tx: broadcast::Sender<CapturedKey>,
}

#[cfg(windows)]
impl Win32HotkeyProvider {
    pub fn new(double_tap_ms: u64) -> Self {
        let (key_tx, _) = broadcast::channel(64);
        Self {
            double_tap_ms: Arc::new(AtomicU64::new(double_tap_ms)),
            paused: Arc::new(AtomicBool::new(false)),
            busy: Arc::new(AtomicBool::new(false)),
            capture_mode: Arc::new(AtomicBool::new(false)),
            key_tx,
        }
    }

    pub fn set_double_tap_ms(&self, ms: u64) {
        self.double_tap_ms.store(ms, Ordering::Relaxed);
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
        HOOK_PAUSED.store(paused, Ordering::Relaxed);
        if paused {
            // The state machine owns the press state, so it does the cancel and reset; this
            // thread only flags it and wakes it. If the wake cannot be queued (hook not started,
            // channel full), the flag is still picked up on the next key or the 5 s timeout.
            PAUSE_PENDING.store(true, Ordering::SeqCst);
            if let Some(tx) = RAW_KEY_TX.get() {
                let _ = tx.try_send(RawKey {
                    vk: WAKE_VK,
                    is_down: false,
                    is_extended: false,
                    ctrl: false,
                    shift: false,
                });
            }
        }
    }

    pub fn set_busy(&self, busy: bool) {
        self.busy.store(busy, Ordering::SeqCst);
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    pub fn set_capture_mode(&self, enabled: bool) {
        CAPTURE_ACTIVE.store(enabled, Ordering::SeqCst);
        self.capture_mode.store(enabled, Ordering::Relaxed);
        if enabled {
            // As with pause: the state machine owns the press state, so it does the cancel.
            // This thread flags it and wakes it; without the wake it would only notice on
            // the next key or the 5 s timeout.
            CAPTURE_PENDING.store(true, Ordering::SeqCst);
            if let Some(tx) = RAW_KEY_TX.get() {
                let _ = tx.try_send(RawKey {
                    vk: WAKE_VK,
                    is_down: false,
                    is_extended: false,
                    ctrl: false,
                    shift: false,
                });
            }
        }
    }

    pub fn subscribe_keys(&self) -> broadcast::Receiver<CapturedKey> {
        self.key_tx.subscribe()
    }
}

#[cfg(windows)]
impl HotkeyProvider for Win32HotkeyProvider {
    fn start(&self, out_tx: Sender<HotkeyEvent>) -> Result<()> {
        let (raw_tx, raw_rx) = bounded::<RawKey>(256);
        RAW_KEY_TX
            .set(raw_tx)
            .map_err(|_| anyhow!("Win32HotkeyProvider already started"))?;

        let double_tap_ms = Arc::clone(&self.double_tap_ms);
        let paused = Arc::clone(&self.paused);
        let busy = Arc::clone(&self.busy);
        let capture_mode = Arc::clone(&self.capture_mode);
        let capture_mode_hook = Arc::clone(&self.capture_mode);
        let recording_active = Arc::new(AtomicBool::new(false));
        let recording_active_hook = Arc::clone(&recording_active);
        let key_tx = self.key_tx.clone();

        // State machine thread: handles Hold-to-Talk, Double-Tap Hands-Free, the Shift (structured)
        // and Ctrl (voice command) chords, and Escape cancel.
        thread::spawn(move || {
            let mut right_alt_down = false;
            let mut hands_free = false;
            let mut press_started: Option<Instant> = None;
            let mut last_quick_tap: Option<Instant> = None;

            loop {
                // Pausing cancels a recording in progress (hold or hands-free) and drops any
                // half-finished tap. `right_alt_down` is left alone: it tracks the physical key,
                // so a Right Alt still held after unpause is ignored until released.
                if PAUSE_PENDING.swap(false, Ordering::SeqCst) {
                    if hands_free || press_started.is_some() {
                        let _ = out_tx.send(HotkeyEvent::Cancel);
                    }
                    hands_free = false;
                    press_started = None;
                    last_quick_tap = None;
                    recording_active.store(false, Ordering::Relaxed);
                }
                // Settings started recording a key while a dictation or command was being
                // recorded (held or hands-free): end it. `right_alt_down` is left alone; it
                // follows the physical key, below.
                if CAPTURE_PENDING.swap(false, Ordering::SeqCst) {
                    if hands_free || press_started.is_some() {
                        let _ = out_tx.send(HotkeyEvent::Cancel);
                    }
                    hands_free = false;
                    press_started = None;
                    last_quick_tap = None;
                    recording_active.store(false, Ordering::Relaxed);
                }

                let ev = match raw_rx.recv_timeout(Duration::from_secs(5)) {
                    Ok(ev) => ev,
                    Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                        // Self-heal stuck modifier state if KEYUP was lost during UAC, Lock Screen,
                        // or an elevated window (where WH_KEYBOARD_LL cannot observe keyups).
                        unsafe {
                            if right_alt_down && !hands_free && GetAsyncKeyState(VK_RMENU.0 as i32) >= 0 {
                                right_alt_down = false;
                                press_started = None;
                                recording_active.store(false, Ordering::Relaxed);
                                let _ = out_tx.send(HotkeyEvent::Cancel);
                            }
                        }
                        continue;
                    }
                    Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
                };

                if capture_mode.load(Ordering::Relaxed) {
                    // Keep following the physical Right Alt, so a release during capture is
                    // not missed and a later auto-repeat is not taken for a new press.
                    if ev.vk == VK_RMENU.0 && ev.is_extended {
                        right_alt_down = ev.is_down;
                    }
                    // (The wake sentinel maps to no key, so it is never sent to Settings.)
                    if let Some(captured) = vk_to_captured(ev.vk, ev.is_extended, ev.is_down) {
                        let _ = key_tx.send(captured);
                    }
                    continue;
                }

                if ev.vk == WAKE_VK {
                    continue;
                }

                if paused.load(Ordering::Relaxed) {
                    // Act on nothing, but keep tracking the physical key so the state is
                    // right on unpause: no auto-repeat mistaken for a new press.
                    if ev.vk == VK_RMENU.0 && ev.is_extended {
                        right_alt_down = ev.is_down;
                    }
                    continue;
                }

                // While the daemon is busy transcribing / warming GPU / running LLM, ignore Right-Alt
                // presses so we never queue up stale (Start, Stop) bursts that replay in 0ms afterwards.
                if busy.load(Ordering::SeqCst) {
                    if ev.vk == VK_RMENU.0 && ev.is_extended && !ev.is_down {
                        right_alt_down = false;
                        press_started = None;
                        recording_active.store(hands_free, Ordering::Relaxed);
                    }
                    continue;
                }

                if ev.vk == VK_ESCAPE.0 && ev.is_down && (right_alt_down || hands_free) {
                    // Like the pause path: `right_alt_down` tracks the physical key and is left
                    // alone, so a repeated key-down from a Right Alt still held cannot start a
                    // new recording. Dropping the press and tap state means its release sends no
                    // StopRecording and cannot count towards a double-tap (OI-08).
                    hands_free = false;
                    press_started = None;
                    last_quick_tap = None;
                    recording_active.store(false, Ordering::Relaxed);
                    let _ = out_tx.send(HotkeyEvent::Cancel);
                    continue;
                }

                let is_right_alt = ev.vk == VK_RMENU.0 && ev.is_extended;
                if !is_right_alt {
                    continue;
                }

                let double_tap_window = Duration::from_millis(double_tap_ms.load(Ordering::Relaxed));

                if ev.is_down && !right_alt_down {
                    right_alt_down = true;
                    if hands_free {
                        hands_free = false;
                        recording_active.store(false, Ordering::Relaxed);
                        let _ = out_tx.send(HotkeyEvent::StopRecording);
                        press_started = None;
                        last_quick_tap = None;
                        continue;
                    }

                    let now = Instant::now();
                    // The intent is fixed by the modifiers held as Right Alt went down.
                    let intent = RecordIntent::from_modifiers(ev.ctrl, ev.shift);
                    // A command is hold-to-run only: letting go of Right Alt always ends it,
                    // so a second tap inside the double-tap window never makes it hands-free.
                    if intent == RecordIntent::Command {
                        last_quick_tap = None;
                    }
                    if let Some(prev) = last_quick_tap {
                        if now.duration_since(prev) <= double_tap_window {
                            hands_free = true;
                            recording_active.store(true, Ordering::Relaxed);
                            last_quick_tap = None;
                            press_started = None;
                            let _ = out_tx.send(HotkeyEvent::StartRecording { intent });
                            continue;
                        }
                    }

                    press_started = Some(now);
                    recording_active.store(true, Ordering::Relaxed);
                    let _ = out_tx.send(HotkeyEvent::StartRecording { intent });
                } else if !ev.is_down && right_alt_down {
                    right_alt_down = false;
                    if hands_free {
                        continue;
                    }
                    recording_active.store(false, Ordering::Relaxed);
                    if let Some(started) = press_started.take() {
                        if started.elapsed() < Duration::from_millis(200) {
                            last_quick_tap = Some(Instant::now());
                        }
                        let _ = out_tx.send(HotkeyEvent::StopRecording);
                    }
                }
            }
        });

        // Dedicated Win32 message-loop thread for WH_KEYBOARD_LL with a 60s self-healing watchdog:
        // Windows can silently evict low-level keyboard hooks after sleep/lock/UAC or a transient stall.
        // Atomically installing a fresh hook before unhooking the old one ensures zero downtime.
        thread::spawn(move || unsafe {
            let mut current_hook = match SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(low_level_kb_proc),
                HINSTANCE::default(),
                0,
            ) {
                Ok(h) => h,
                Err(e) => {
                    tracing::error!("SetWindowsHookExW failed: {e}");
                    return;
                }
            };
            SetTimer(HWND::default(), 0, 60_000, None);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
                if msg.message == WM_TIMER
                    && !recording_active_hook.load(Ordering::Relaxed)
                    && !capture_mode_hook.load(Ordering::Relaxed)
                {
                    if let Ok(new_hook) = SetWindowsHookExW(
                        WH_KEYBOARD_LL,
                        Some(low_level_kb_proc),
                        HINSTANCE::default(),
                        0,
                    ) {
                        let _ = UnhookWindowsHookEx(current_hook);
                        current_hook = new_hook;
                    }
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = UnhookWindowsHookEx(current_hook);
        });

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::EscGate;

    #[test]
    fn esc_right_after_the_command_chord_is_swallowed() {
        // Nothing but the hook's own key order decides this, so an Esc that arrives before
        // the state-machine thread has seen Right Alt is already suppressed.
        let mut gate = EscGate::new();
        gate.right_alt_down(true, false, false);
        assert!(gate.escape(true, true, false));
        // Auto-repeat and key-up of the same press stay swallowed.
        assert!(gate.escape(true, true, false));
        assert!(gate.escape(false, true, false));
    }

    #[test]
    fn an_earlier_plain_press_does_not_undo_the_current_chord() {
        // A plain Right Alt press and release, then the command chord. The state machine may
        // still be working through the first press; it cannot touch the gate, so the chord
        // stays armed.
        let mut gate = EscGate::new();
        gate.right_alt_down(false, false, false);
        gate.right_alt_up();
        gate.right_alt_down(true, false, false);
        assert!(gate.escape(true, true, false));
    }

    #[test]
    fn esc_is_not_swallowed_outside_a_command_chord() {
        let mut gate = EscGate::new();
        // Plain dictation.
        gate.right_alt_down(false, false, false);
        assert!(!gate.escape(true, false, false));
        assert!(!gate.escape(false, false, false));
        gate.right_alt_up();
        // Paused, or Settings recording a key: the chord is not armed.
        gate.right_alt_down(true, true, false);
        assert!(!gate.escape(true, true, false));
        gate.right_alt_up();
        gate.right_alt_down(true, false, true);
        assert!(!gate.escape(true, true, false));
        gate.right_alt_up();
        // Chord released: Ctrl+Esc is the user's own again.
        gate.right_alt_down(true, false, false);
        gate.right_alt_up();
        assert!(!gate.escape(true, true, false));
    }

    #[test]
    fn a_new_esc_press_passes_when_ctrl_is_up_or_capture_started() {
        let mut gate = EscGate::new();
        gate.right_alt_down(true, false, false);
        // Ctrl already released: a plain Esc, nothing to prevent.
        assert!(!gate.escape(true, false, false));
        assert!(!gate.escape(false, false, false));
        // Key capture began mid-chord: Esc belongs to Settings.
        assert!(!gate.escape(true, true, true));
        assert!(!gate.escape(false, true, true));
        // A press that was swallowed stays paired even if capture starts before its key-up.
        assert!(gate.escape(true, true, false));
        assert!(gate.escape(false, true, true));
    }
}
