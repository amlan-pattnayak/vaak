use vaak_core::plugins::ExecutionPlan;
use vaak_core::ports::TargetContext;

pub use vaak_core::ports::{parse_chord, ActionFailure, ActionOutcome, KeyChord, KeyToken};

#[cfg(windows)]
pub struct Win32ActionExecutor;

#[cfg(windows)]
impl Win32ActionExecutor {
    pub fn execute(plan: &ExecutionPlan, ctx: &TargetContext) -> anyhow::Result<ActionOutcome> {
        // Where the user is now: what `restore_focus` goes back to. Not `ctx.hwnd`, which is
        // where they were when they began to speak.
        let origin = crate::focus::front_window();
        let mut moved: Option<isize> = None;
        let outcome = Self::run(plan, ctx, origin.as_ref(), &mut moved);
        // A command that says it brings the user back does so when it stops early too:
        // otherwise a failed "mute teams" leaves them in Teams.
        //
        // Only while the window the command brought forward is still in front. If the user
        // has gone somewhere else in the meantime, that is where they want to be.
        // "Still in front" means that very window: the user moving to another window of
        // the same app is also a choice to respect.
        if let (Some(brought_forward), Some(origin)) = (moved, &origin) {
            if plan.restores_focus()
                && !matches!(outcome, Ok(ActionOutcome::Executed { .. }))
                && crate::focus::window_in_front(brought_forward)
            {
                let back = crate::focus::focus_window(origin, true);
                println!(
                    "[FOCUS] command stopped early; back to \"{}\" ({}): {}",
                    origin.title,
                    origin.process_name,
                    if back { "ok" } else { "refused" }
                );
            }
        }
        outcome
    }

    /// The steps. `moved` holds the window the command itself has brought to the front (a
    /// successful `focus_app`; not one it only waited for), until it has brought the user
    /// back.
    fn run(
        plan: &ExecutionPlan,
        ctx: &TargetContext,
        origin: Option<&vaak_core::ports::WindowCandidate>,
        moved: &mut Option<isize>,
    ) -> anyhow::Result<ActionOutcome> {
        use std::thread;
        use std::time::Duration;

        use std::time::Instant;

        use vaak_core::plugins::{ActionStep, StepTarget};
        use vaak_core::ports::{
            pick_window, window_matches, WindowCandidate, WAIT_FOR_WINDOW_MAX_MS,
        };

        use crate::clipboard::app_in_front;
        use crate::focus::{focus_window, front_window, list_windows};
        use vaak_core::ports::{InjectOutcome, TextInjector};
        use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

        use crate::clipboard::{target_app_in_front, write_clipboard_only, Win32ClipboardInjector};

        // The command stopped before step `index`. Hand over the text a later step would have
        // pasted, if there is any, and report `copied`; otherwise report `bare`. Never writes
        // an empty clipboard, and never reports a copy that was not made.
        let stopped = |index: usize, copied: ActionOutcome, bare: ActionFailure| {
            match plan.text_to_recover(index) {
                Some(text) if write_clipboard_only(text).is_ok() => copied,
                _ => ActionOutcome::Failed(bare),
            }
        };
        // A paste step found another app in front: copy what it was about to paste.
        let paste_stopped = |text: &str| {
            if write_clipboard_only(text).is_ok() {
                ActionOutcome::ForegroundChangedFallbackClipboard
            } else {
                ActionOutcome::Failed(ActionFailure::WindowChanged)
            }
        };

        // Stop if the user switched windows while the speech was being transcribed. Only for
        // a plan that sends input to the app it was spoken in: one that only opens a page,
        // or that first switches to an app it names, runs wherever the user is now. This
        // first check is against the exact window.
        if ctx.hwnd != 0 && plan.needs_start_app_at_entry() {
            let current = unsafe { GetForegroundWindow().0 as isize };
            if current != ctx.hwnd {
                return Ok(stopped(
                    0,
                    ActionOutcome::ForegroundChangedFallbackClipboard,
                    ActionFailure::WindowChanged,
                ));
            }
        }

        let injector = Win32ClipboardInjector;
        let modifiers_released = || {
            crate::hotkey::wait_modifiers_released(Duration::from_millis(
                vaak_core::ports::STEP_MODIFIER_WAIT_MS,
            ))
        };
        // Asked just before each step that sends input, after any wait, since the window can
        // change while waiting. Against the app, not the window: the command's own keys may
        // have opened a dialog. A check, not a lock: a switch in the instant after it still
        // gets through, and it cannot tell which control inside the window has focus.
        //
        // Which app a step is meant for comes from the plan (`step_target`); `named` holds the
        // window a `focus_app` or `wait_for_window` step found. With no known recipient
        // (after `open_url`) nothing is sent. Packs with such a step are refused at load.
        let mut named: Option<WindowCandidate> = None;
        // For the start app the check keeps its old leniency (an unknown window passes). For
        // a window the command named, or the origin, "cannot tell" is a no.
        let target_in_front = |index: usize, named: Option<&WindowCandidate>| {
            if !plan.step_sends_input(index) {
                return true;
            }
            match plan.step_target(index) {
                StepTarget::StartApp => target_app_in_front(ctx),
                StepTarget::Named(_) => named.is_some_and(|w| app_in_front(w.handle, w.pid)),
                StepTarget::Origin => origin.is_some_and(|o| app_in_front(o.handle, o.pid)),
                StepTarget::Unknown => false,
            }
        };
        // What a paste step tells the injector about its recipient. The injector picks the
        // paste shortcut from this (Ctrl+Shift+V in a terminal), so after a switch it must
        // describe the app the step is meant for, not the one the command was spoken in.
        let recipient = |index: usize, named: Option<&WindowCandidate>| -> TargetContext {
            let window = match plan.step_target(index) {
                StepTarget::Named(_) => named,
                StepTarget::Origin => origin,
                StepTarget::StartApp | StepTarget::Unknown => None,
            };
            match window {
                Some(w) => TargetContext {
                    kind: crate::classify_process(&w.process_name),
                    process_name: w.process_name.clone(),
                    window_title: w.title.clone(),
                    wsl: None,
                    focus_editable: false,
                    hwnd: w.handle,
                    pid: w.pid,
                },
                None => ctx.clone(),
            }
        };

        for (index, step) in plan.steps.iter().enumerate() {
            match step {
                ActionStep::SendKeys { keys } => {
                    if let Some(chord) = parse_chord(keys) {
                        // Ctrl or Shift held now would change what this step sends. This is a check
                        // just before the keys go out, not a lock: a key pressed in the instant
                        // after it still gets through. It closes the practical window, not all
                        // of it.
                        if !modifiers_released() {
                            return Ok(ActionOutcome::Failed(ActionFailure::ModifierHeld));
                        }
                        if !target_in_front(index, named.as_ref()) {
                            return Ok(stopped(
                                index,
                                ActionOutcome::ForegroundChangedFallbackClipboard,
                                ActionFailure::WindowChanged,
                            ));
                        }
                        if !send_chord(&chord) {
                            return Ok(stopped(
                                index,
                                ActionOutcome::BlockedByUipiFallbackClipboard,
                                ActionFailure::Keys,
                            ));
                        }
                    }
                }
                ActionStep::WaitMs { ms } => {
                    thread::sleep(Duration::from_millis((*ms).min(1000)));
                }
                ActionStep::PastePayload | ActionStep::PasteTemplate { .. } => {
                    let text = match step {
                        ActionStep::PasteTemplate { template } => {
                            let clip = if template.contains("{{clipboard}}") {
                                crate::clipboard::read_clipboard_text().unwrap_or_default()
                            } else {
                                String::new()
                            };
                            vaak_core::plugins::expand_paste_template(
                                template,
                                &plan.payload,
                                &clip,
                            )
                        }
                        _ => plan.payload.clone(),
                    };
                    if !text.is_empty() {
                        if !modifiers_released() {
                            return Ok(ActionOutcome::Failed(ActionFailure::ModifierHeld));
                        }
                        if !target_in_front(index, named.as_ref()) {
                            return Ok(paste_stopped(&text));
                        }
                        // Both fallbacks are true as reported: `inject` puts the text on the
                        // clipboard before it sends the paste keys.
                        match injector.inject(&text, &recipient(index, named.as_ref()), false)? {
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
                    // `None`: the template is not an http(s) address. Reported, not skipped.
                    let Some(url) =
                        vaak_core::plugins::expand_url_template(template, &plan.payload)
                    else {
                        return Ok(ActionOutcome::Failed(ActionFailure::Launch));
                    };
                    use std::os::windows::process::CommandExt;
                    // This only tells us whether rundll32 itself started. It hands the
                    // address to the default browser afterwards, and a failure there (no
                    // browser registered) is not visible from here.
                    if std::process::Command::new("rundll32")
                        .creation_flags(0x0800_0000)
                        .args(["url.dll,FileProtocolHandler", &url])
                        .spawn()
                        .is_err()
                    {
                        return Ok(ActionOutcome::Failed(ActionFailure::Launch));
                    }
                }
                ActionStep::ReadSelection | ActionStep::LlmTransform { .. } => {
                    // Handled asynchronously by the daemon's LLM transform pipeline.
                }
                ActionStep::FocusApp {
                    processes,
                    window_title_contains,
                } => {
                    let open = list_windows();
                    let Some(found) = pick_window(processes, window_title_contains, &open)
                    else {
                        println!(
                            "[FOCUS] no open window for {processes:?} {window_title_contains:?} among {} windows",
                            open.len()
                        );
                        return Ok(ActionOutcome::Failed(ActionFailure::AppNotFound));
                    };
                    // Teams and Zoom keep small always-on-top windows; the log shows what
                    // there was to choose from.
                    let matching: Vec<&str> = open
                        .iter()
                        .filter(|w| {
                            window_matches(
                                processes,
                                window_title_contains,
                                &w.process_name,
                                &w.title,
                            )
                        })
                        .map(|w| w.title.as_str())
                        .collect();
                    println!("[FOCUS] matching windows, front to back: {matching:?}");
                    let ok = focus_window(found, false);
                    // Only the process of whatever is in front is logged: its title may
                    // be an unrelated document or conversation.
                    let front = front_window();
                    println!(
                        "[FOCUS] \"{}\" ({}): {}; in front now: {:?}",
                        found.title,
                        found.process_name,
                        if ok { "ok" } else { "refused" },
                        front.as_ref().map(|w| w.process_name.as_str())
                    );
                    // A refused switch changes nothing: an earlier `focus_app` that did
                    // work is still what the command has brought forward.
                    if !ok {
                        return Ok(ActionOutcome::Failed(ActionFailure::FocusRefused));
                    }
                    *moved = Some(front.map_or(found.handle, |w| w.handle));
                    named = Some(found.clone());
                }
                ActionStep::WaitForWindow {
                    processes,
                    window_title_contains,
                    timeout_ms,
                } => {
                    let deadline =
                        Instant::now() + Duration::from_millis((*timeout_ms).min(WAIT_FOR_WINDOW_MAX_MS));
                    let arrived = loop {
                        let front = front_window();
                        if let Some(w) = front.filter(|w| {
                            window_matches(processes, window_title_contains, &w.process_name, &w.title)
                        }) {
                            break Some(w);
                        }
                        if Instant::now() >= deadline {
                            break None;
                        }
                        thread::sleep(Duration::from_millis(50));
                    };
                    let Some(w) = arrived else {
                        println!(
                            "[FOCUS] waited for {processes:?} {window_title_contains:?}; in front: {:?}",
                            front_window().map(|w| w.process_name)
                        );
                        return Ok(ActionOutcome::Failed(ActionFailure::AppNotFound));
                    };
                    // Observed, not moved: the command did not bring this window forward
                    // itself, so an early stop does not take the user away from it.
                    named = Some(w);
                }
                ActionStep::RestoreFocus => {
                    // Whatever happens below, the wrapper must not try again.
                    *moved = None;
                    match (named.as_ref(), origin) {
                        // The command has put nothing in front; there is nowhere to
                        // come back from.
                        (None, _) => {}
                        // It has, and where the user was is not known: say so, do not
                        // report the command as done with them left in the other app.
                        (Some(_), None) => {
                            println!("[FOCUS] cannot return: the starting window was not known");
                            return Ok(ActionOutcome::Failed(ActionFailure::FocusRefused));
                        }
                        (Some(there), Some(origin)) => {
                            if crate::focus::window_in_front(origin.handle) {
                                // Already back.
                            } else if !app_in_front(there.handle, there.pid) {
                                // The user has gone somewhere else; leave them there.
                                println!("[FOCUS] not returning: another app was brought forward meanwhile");
                            } else if !crate::focus::focus_window(origin, true) {
                                println!(
                                    "[FOCUS] could not return to \"{}\" ({})",
                                    origin.title, origin.process_name
                                );
                                return Ok(ActionOutcome::Failed(ActionFailure::FocusRefused));
                            }
                        }
                    }
                }
                ActionStep::PressEnter => {
                    if plan.effective_auto_submit {
                        if !modifiers_released() {
                            return Ok(ActionOutcome::Failed(ActionFailure::ModifierHeld));
                        }
                        // Enter in another app can send a message or submit a form there.
                        if !target_in_front(index, named.as_ref()) {
                            return Ok(stopped(
                                index,
                                ActionOutcome::ForegroundChangedFallbackClipboard,
                                ActionFailure::WindowChanged,
                            ));
                        }
                        let enter = KeyChord {
                            ctrl: false,
                            alt: false,
                            shift: false,
                            win: false,
                            key: KeyToken::Enter,
                        };
                        if !send_chord(&enter) {
                            return Ok(stopped(
                                index,
                                ActionOutcome::BlockedByUipiFallbackClipboard,
                                ActionFailure::Keys,
                            ));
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
