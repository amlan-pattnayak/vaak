#[cfg(windows)]
use std::sync::OnceLock;
#[cfg(windows)]
use std::thread;
#[cfg(windows)]
use std::time::{Duration, Instant};

#[cfg(windows)]
use anyhow::{anyhow, Result};
#[cfg(windows)]
use crossbeam_channel::{bounded, Sender};
#[cfg(windows)]
use vaak_core::ports::{HotkeyEvent, HotkeyProvider};
#[cfg(windows)]
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_LSHIFT, VK_RMENU, VK_RSHIFT};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage, HHOOK,
    KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP,
    WM_SYSKEYDOWN, WM_SYSKEYUP,
};

#[cfg(windows)]
#[derive(Debug, Clone, Copy)]
struct RawKey {
    vk: u16,
    is_down: bool,
    is_extended: bool,
}

#[cfg(windows)]
static RAW_KEY_TX: OnceLock<Sender<RawKey>> = OnceLock::new();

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
                if let Some(tx) = RAW_KEY_TX.get() {
                    let _ = tx.try_send(RawKey {
                        vk,
                        is_down,
                        is_extended,
                    });
                }
                // Swallow Right-Alt so Notepad/Chrome/Office never open Alt menu keytips ([F] [E] [V]).
                if vk == VK_RMENU.0 && is_extended {
                    return LRESULT(1);
                }
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

#[cfg(windows)]
pub struct Win32HotkeyProvider {
    pub double_tap_ms: u64,
}

#[cfg(windows)]
impl Win32HotkeyProvider {
    pub fn new(double_tap_ms: u64) -> Self {
        Self { double_tap_ms }
    }
}

#[cfg(windows)]
impl HotkeyProvider for Win32HotkeyProvider {
    fn start(&self, out_tx: Sender<HotkeyEvent>) -> Result<()> {
        let (raw_tx, raw_rx) = bounded::<RawKey>(256);
        RAW_KEY_TX
            .set(raw_tx)
            .map_err(|_| anyhow!("Win32HotkeyProvider already started"))?;

        let double_tap_window = Duration::from_millis(self.double_tap_ms);

        // State machine thread: handles Hold-to-Talk, Double-Tap Hands-Free, Shift structured chord, Escape cancel.
        thread::spawn(move || {
            let mut right_alt_down = false;
            let mut shift_down = false;
            let mut hands_free = false;
            let mut press_started: Option<Instant> = None;
            let mut last_quick_tap: Option<Instant> = None;

            while let Ok(ev) = raw_rx.recv() {
                if ev.vk == VK_LSHIFT.0 || ev.vk == VK_RSHIFT.0 {
                    shift_down = ev.is_down;
                    continue;
                }

                if ev.vk == VK_ESCAPE.0 && ev.is_down && (right_alt_down || hands_free) {
                    hands_free = false;
                    right_alt_down = false;
                    let _ = out_tx.send(HotkeyEvent::Cancel);
                    continue;
                }

                let is_right_alt = ev.vk == VK_RMENU.0 && ev.is_extended;
                if !is_right_alt {
                    continue;
                }

                if ev.is_down && !right_alt_down {
                    right_alt_down = true;
                    if hands_free {
                        hands_free = false;
                        let _ = out_tx.send(HotkeyEvent::StopRecording);
                        press_started = None;
                        last_quick_tap = None;
                        continue;
                    }

                    let now = Instant::now();
                    if let Some(prev) = last_quick_tap {
                        if now.duration_since(prev) <= double_tap_window {
                            hands_free = true;
                            last_quick_tap = None;
                            press_started = None;
                            let _ = out_tx.send(HotkeyEvent::StartRecording {
                                structured_override: shift_down,
                            });
                            continue;
                        }
                    }

                    press_started = Some(now);
                    let _ = out_tx.send(HotkeyEvent::StartRecording {
                        structured_override: shift_down,
                    });
                } else if !ev.is_down && right_alt_down {
                    right_alt_down = false;
                    if hands_free {
                        continue;
                    }
                    if let Some(started) = press_started.take() {
                        if started.elapsed() < Duration::from_millis(200) {
                            last_quick_tap = Some(Instant::now());
                        }
                        let _ = out_tx.send(HotkeyEvent::StopRecording);
                    }
                }
            }
        });

        // Dedicated Win32 message-loop thread for WH_KEYBOARD_LL.
        thread::spawn(move || unsafe {
            let hook = SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(low_level_kb_proc),
                HINSTANCE::default(),
                0,
            );
            if let Err(e) = hook {
                tracing::error!("SetWindowsHookExW failed: {e}");
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });

        Ok(())
    }
}
