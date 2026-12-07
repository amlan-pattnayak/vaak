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
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    MediaPlayPause,
    MediaNext,
    MediaPrev,
    VolumeMute,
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
            "up" | "arrowup" => key = Some(KeyToken::Up),
            "down" | "arrowdown" => key = Some(KeyToken::Down),
            "left" | "arrowleft" => key = Some(KeyToken::Left),
            "right" | "arrowright" => key = Some(KeyToken::Right),
            "home" => key = Some(KeyToken::Home),
            "end" => key = Some(KeyToken::End),
            "mediaplaypause" | "playpause" => key = Some(KeyToken::MediaPlayPause),
            "medianext" | "nexttrack" => key = Some(KeyToken::MediaNext),
            "mediaprev" | "prevtrack" => key = Some(KeyToken::MediaPrev),
            "volumemute" | "mute" => key = Some(KeyToken::VolumeMute),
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

        // Guard: abort if user switched windows while Whisper was transcribing
        // (skipped for pure foreground-independent plans like global `open_url`).
        if ctx.hwnd != 0 && !plan.is_foreground_independent() {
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
                            InjectOutcome::ForegroundChangedFallbackClipboard => {
                                return Ok(ActionOutcome::ForegroundChangedFallbackClipboard);
                            }
                        }
                        thread::sleep(Duration::from_millis(35));
                    }
                }
                ActionStep::PasteTemplate { template } => {
                    let clip = if template.contains("{{clipboard}}") {
                        crate::clipboard::read_clipboard_text().unwrap_or_default()
                    } else {
                        String::new()
                    };
                    let text = vaak_core::plugins::expand_paste_template(
                        template,
                        &plan.payload,
                        &clip,
                    );
                    if !text.is_empty() {
                        match injector.inject(&text, ctx, false)? {
                            InjectOutcome::Injected { .. } => {}
                            InjectOutcome::BlockedByUipiFallbackClipboard => {
                                return Ok(ActionOutcome::BlockedByUipiFallbackClipboard);
                            }
                            InjectOutcome::ForegroundChangedFallbackClipboard => {
                                return Ok(ActionOutcome::ForegroundChangedFallbackClipboard);
                            }
                        }
                        thread::sleep(Duration::from_millis(35));
                    }
                }
                ActionStep::OpenUrl { template } => {
                    if let Some(url) =
                        vaak_core::plugins::expand_url_template(template, &plan.payload)
                    {
                        use std::os::windows::process::CommandExt;
                        let _ = std::process::Command::new("rundll32")
                            .creation_flags(0x0800_0000)
                            .args(["url.dll,FileProtocolHandler", &url])
                            .spawn();
                    }
                }
                ActionStep::ReadSelection | ActionStep::LlmTransform { .. } => {
                    // Handled asynchronously by the daemon's LLM transform pipeline.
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
        KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE,
        VK_HOME, VK_LEFT, VK_LWIN, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
        VK_MENU, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, VK_VOLUME_MUTE,
    };

    let (vk, needs_shift) = match chord.key {
        KeyToken::Enter => (VK_RETURN, false),
        KeyToken::Tab => (VK_TAB, false),
        KeyToken::Escape => (VK_ESCAPE, false),
        KeyToken::Space => (VK_SPACE, false),
        KeyToken::Backspace => (VK_BACK, false),
        KeyToken::Delete => (VK_DELETE, false),
        KeyToken::Up => (VK_UP, false),
        KeyToken::Down => (VK_DOWN, false),
        KeyToken::Left => (VK_LEFT, false),
        KeyToken::Right => (VK_RIGHT, false),
        KeyToken::Home => (VK_HOME, false),
        KeyToken::End => (VK_END, false),
        KeyToken::MediaPlayPause => (VK_MEDIA_PLAY_PAUSE, false),
        KeyToken::MediaNext => (VK_MEDIA_NEXT_TRACK, false),
        KeyToken::MediaPrev => (VK_MEDIA_PREV_TRACK, false),
        KeyToken::VolumeMute => (VK_VOLUME_MUTE, false),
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
