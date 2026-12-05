use vaak_core::plugins::ExecutionPlan;
use vaak_core::ports::TargetContext;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionOutcome {
    Executed { method: String },
    ForegroundChangedFallbackClipboard,
    BlockedByUipiFallbackClipboard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyChord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: KeyToken,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyToken {
    Enter,
    Tab,
    Escape,
    Space,
    Backspace,
    Delete,
    Char(char),
}

/// Parses a declarative key chord like `"/"`, `"Ctrl+A"`, `"Ctrl+Shift+P"`, or `"Enter"`.
pub fn parse_chord(spec: &str) -> Option<KeyChord> {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut win = false;
    let mut key: Option<KeyToken> = None;

    for raw in spec.split('+') {
        let tok = raw.trim();
        if tok.is_empty() {
            continue;
        }
        match tok.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "win" | "meta" | "super" => win = true,
            "enter" | "return" => key = Some(KeyToken::Enter),
            "tab" => key = Some(KeyToken::Tab),
            "esc" | "escape" => key = Some(KeyToken::Escape),
            "space" => key = Some(KeyToken::Space),
            "backspace" => key = Some(KeyToken::Backspace),
            "delete" | "del" => key = Some(KeyToken::Delete),
            _ => {
                let mut chars = tok.chars();
                if let (Some(c), None) = (chars.next(), chars.next()) {
                    key = Some(KeyToken::Char(c));
                } else {
                    return None;
                }
            }
        }
    }

    Some(KeyChord {
        ctrl,
        alt,
        shift,
        win,
        key: key?,
    })
}

#[cfg(windows)]
pub struct Win32ActionExecutor;

#[cfg(windows)]
impl Win32ActionExecutor {
    pub fn execute(plan: &ExecutionPlan, ctx: &TargetContext) -> anyhow::Result<ActionOutcome> {
        use std::thread;
        use std::time::Duration;

        use vaak_core::plugins::ActionStep;
        use vaak_core::ports::{InjectOutcome, TextInjector};
        use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

        use crate::clipboard::{write_clipboard_only, Win32ClipboardInjector};

        // Guard: abort if user switched windows while Whisper was transcribing.
        if ctx.hwnd != 0 {
            let current = unsafe { GetForegroundWindow().0 as isize };
            if current != ctx.hwnd {
                let _ = write_clipboard_only(&plan.payload);
                return Ok(ActionOutcome::ForegroundChangedFallbackClipboard);
            }
        }

        let injector = Win32ClipboardInjector;

        for step in &plan.steps {
            match step {
                ActionStep::SendKeys { keys } => {
                    if let Some(chord) = parse_chord(keys) {
                        if !send_chord(&chord) {
                            let _ = write_clipboard_only(&plan.payload);
                            return Ok(ActionOutcome::BlockedByUipiFallbackClipboard);
                        }
                    }
                }
                ActionStep::WaitMs { ms } => {
                    thread::sleep(Duration::from_millis((*ms).min(1000)));
                }
                ActionStep::PastePayload => {
                    if !plan.payload.is_empty() {
                        match injector.inject(&plan.payload, ctx, false)? {
                            InjectOutcome::Injected { .. } => {}
                            InjectOutcome::BlockedByUipiFallbackClipboard => {
                                return Ok(ActionOutcome::BlockedByUipiFallbackClipboard);
                            }
                        }
                        thread::sleep(Duration::from_millis(35));
                    }
                }
                ActionStep::PressEnter => {
                    if plan.effective_auto_submit {
                        let enter = KeyChord {
                            ctrl: false,
                            alt: false,
                            shift: false,
                            win: false,
                            key: KeyToken::Enter,
                        };
                        if !send_chord(&enter) {
                            return Ok(ActionOutcome::BlockedByUipiFallbackClipboard);
                        }
                    }
                }
            }
        }

        Ok(ActionOutcome::Executed {
            method: plan.method_name(),
        })
    }
}

#[cfg(windows)]
fn send_chord(chord: &KeyChord) -> bool {
    use std::mem::size_of;
    use std::thread;
    use std::time::Duration;

    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, VkKeyScanW, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_LWIN, VK_MENU,
        VK_RETURN, VK_SHIFT, VK_SPACE, VK_TAB,
    };

    let (vk, needs_shift) = match chord.key {
        KeyToken::Enter => (VK_RETURN, false),
        KeyToken::Tab => (VK_TAB, false),
        KeyToken::Escape => (VK_ESCAPE, false),
        KeyToken::Space => (VK_SPACE, false),
        KeyToken::Backspace => (VK_BACK, false),
        KeyToken::Delete => (VK_DELETE, false),
        KeyToken::Char(c) => {
            // Lowercase ASCII letters so "Ctrl+A" sends Ctrl+A rather than Ctrl+Shift+A
            // (VkKeyScanW sets the shift bit for uppercase 'A', which triggers Chrome Tab Search).
            let ch = if c.is_ascii_alphabetic() {
                c.to_ascii_lowercase()
            } else {
                c
            };
            let scan = unsafe { VkKeyScanW(ch as u16) };
            if scan == -1 {
                return false;
            }
            let vk_code = (scan & 0x00FF) as u16;
            let shift_bit = ((scan >> 8) & 1) != 0;
            (VIRTUAL_KEY(vk_code), shift_bit)
        }
    };

    let send_one = |k: VIRTUAL_KEY, up: bool| -> bool {
        let inp = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: k,
                    wScan: 0,
                    dwFlags: if up {
                        KEYEVENTF_KEYUP
                    } else {
                        KEYBD_EVENT_FLAGS(0)
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let sent = unsafe { SendInput(&[inp], size_of::<INPUT>() as i32) };
        thread::sleep(Duration::from_millis(12));
        sent > 0
    };

    let use_shift = chord.shift || needs_shift;

    if chord.ctrl && !send_one(VK_CONTROL, false) {
        return false;
    }
    if chord.alt && !send_one(VK_MENU, false) {
        return false;
    }
    if use_shift && !send_one(VK_SHIFT, false) {
        return false;
    }
    if chord.win && !send_one(VK_LWIN, false) {
        return false;
    }

    let ok_down = send_one(vk, false);
    let ok_up = send_one(vk, true);

    if chord.win {
        let _ = send_one(VK_LWIN, true);
    }
    if use_shift {
        let _ = send_one(VK_SHIFT, true);
    }
    if chord.alt {
        let _ = send_one(VK_MENU, true);
    }
    if chord.ctrl {
        let _ = send_one(VK_CONTROL, true);
    }

    ok_down && ok_up
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_slash_and_modifier_chords() {
        assert_eq!(
            parse_chord("/"),
            Some(KeyChord {
                ctrl: false,
                alt: false,
                shift: false,
                win: false,
                key: KeyToken::Char('/'),
            })
        );
        assert_eq!(
            parse_chord("Ctrl+A"),
            Some(KeyChord {
                ctrl: true,
                alt: false,
                shift: false,
                win: false,
                key: KeyToken::Char('A'),
            })
        );
        assert_eq!(
            parse_chord("Ctrl+Shift+Enter"),
            Some(KeyChord {
                ctrl: true,
                alt: false,
                shift: true,
                win: false,
                key: KeyToken::Enter,
            })
        );
    }
}
