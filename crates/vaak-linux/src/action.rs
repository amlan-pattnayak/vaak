//! Linux voice-action executor mirroring `Win32ActionExecutor`.

use std::process::Command;
use std::thread;
use std::time::Duration;

use std::time::Instant;

use vaak_core::plugins::{ActionStep, ExecutionPlan, StepTarget};
use vaak_core::ports::{
    pick_window, window_matches, InjectOutcome, TargetContext, TextInjector, WindowCandidate,
    WAIT_FOR_WINDOW_MAX_MS,
};

pub use vaak_core::ports::{parse_chord, ActionFailure, ActionOutcome, KeyChord, KeyToken};

use crate::clipboard::{
    foreground_unchanged, send_enter_key, target_app_in_front, write_clipboard_only,
    LinuxClipboardInjector,
};
use crate::context::{focus_window, front_window, list_windows};
use crate::is_wayland_session;

pub struct LinuxActionExecutor;

impl LinuxActionExecutor {
    pub fn execute(plan: &ExecutionPlan, ctx: &TargetContext) -> anyhow::Result<ActionOutcome> {
        // Where the user is now: what `restore_focus` goes back to. Not `ctx.hwnd`, which is
        // where they were when they began to speak.
        let origin = front_window();
        let mut moved: Option<isize> = None;
        let outcome = Self::run(plan, ctx, origin.as_ref(), &mut moved);
        // A command that says it brings the user back does so when it stops early too.
        //
        // Only while the window the command brought forward is still in front. If the user
        // has gone somewhere else in the meantime, that is where they want to be.
        // "Still in front" means that very window: the user moving to another window of
        // the same app is also a choice to respect.
        if let (Some(brought_forward), Some(origin)) = (moved, &origin) {
            if plan.restores_focus()
                && !matches!(outcome, Ok(ActionOutcome::Executed { .. }))
                && crate::context::window_in_front(brought_forward)
            {
                let back = focus_window(origin, true);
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
        origin: Option<&WindowCandidate>,
        moved: &mut Option<isize>,
    ) -> anyhow::Result<ActionOutcome> {
        // The command stopped before step `index` because another app was in front. Hand over
        // the text a later step would have pasted, if there is any; otherwise say it stopped.
        // Never reports a copy that was not made.
        let window_changed = |index: usize| match plan.text_to_recover(index) {
            Some(text) if write_clipboard_only(text).is_ok() => {
                ActionOutcome::ForegroundChangedFallbackClipboard
            }
            _ => ActionOutcome::Failed(ActionFailure::WindowChanged),
        };

        // Stop if the user switched windows while the speech was being transcribed. A plan
        // that sends nothing to the app it was spoken in (it only opens a page, or first
        // switches to an app it names) runs wherever the user is now, as on Windows. This
        // first check is against the exact window.
        if plan.needs_start_app_at_entry() && !foreground_unchanged(ctx.hwnd) {
            return Ok(window_changed(0));
        }

        let injector = LinuxClipboardInjector;
        // Ctrl or Shift held when a keystroke is due would change what it sends. This reads
        // the state the hotkey listeners track (it is always "released" if none is running),
        // and it is a check just before the keys go out, not a lock.
        let modifiers_released = || {
            crate::hotkey::wait_modifiers_released(Duration::from_millis(
                vaak_core::ports::STEP_MODIFIER_WAIT_MS,
            ))
        };
        // Asked just before each step that sends input, after any wait, since the window can
        // change while waiting. Against the app, not the window: the command's own keys may
        // have opened a dialog. A check, not a lock, and it cannot tell which control inside
        // the window has focus.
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
                StepTarget::Named(_) => named.is_some_and(|w| crate::context::known_app_in_front(w.handle, w.pid)),
                StepTarget::Origin => origin.is_some_and(|o| crate::context::known_app_in_front(o.handle, o.pid)),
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
                        if !modifiers_released() {
                            return Ok(ActionOutcome::Failed(ActionFailure::ModifierHeld));
                        }
                        if !target_in_front(index, named.as_ref()) {
                            return Ok(window_changed(index));
                        }
                        // No key tool worked (none installed, or none that can type in
                        // this session): say so, do not report the action as done.
                        if !send_key_chord(&chord) {
                            return Ok(ActionOutcome::Failed(ActionFailure::Keys));
                        }
                    }
                }
                ActionStep::WaitMs { ms } => {
                    thread::sleep(Duration::from_millis(*ms));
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
                        // Another app in front: copy what this step was about to paste.
                        if !target_in_front(index, named.as_ref()) {
                            return Ok(if write_clipboard_only(&text).is_ok() {
                                ActionOutcome::ForegroundChangedFallbackClipboard
                            } else {
                                ActionOutcome::Failed(ActionFailure::WindowChanged)
                            });
                        }
                        // Both fallbacks are true as reported: `inject` puts the text on the
                        // clipboard before it sends the paste keys.
                        match injector.inject(&text, &recipient(index, named.as_ref()), false)? {
                            InjectOutcome::ForegroundChangedFallbackClipboard => {
                                return Ok(ActionOutcome::ForegroundChangedFallbackClipboard);
                            }
                            InjectOutcome::BlockedByUipiFallbackClipboard => {
                                return Ok(ActionOutcome::BlockedByUipiFallbackClipboard);
                            }
                            InjectOutcome::Injected { .. } => {}
                        }
                    }
                }
                ActionStep::OpenUrl { template } => {
                    // `None`: the template is not an http(s) address. Reported, not skipped.
                    let Some(url) =
                        vaak_core::plugins::expand_url_template(template, &plan.payload)
                    else {
                        return Ok(ActionOutcome::Failed(ActionFailure::Launch));
                    };
                    // This only tells us whether xdg-open started (it is missing on some
                    // minimal installs). Whether it then found a browser is not visible here.
                    if Command::new("xdg-open").arg(&url).spawn().is_err() {
                        return Ok(ActionOutcome::Failed(ActionFailure::Launch));
                    }
                }
                ActionStep::PressEnter => {
                    if plan.effective_auto_submit {
                        if !modifiers_released() {
                            return Ok(ActionOutcome::Failed(ActionFailure::ModifierHeld));
                        }
                        // Checked after the wait, not before: the window can change while
                        // waiting, and Enter goes to whatever is in front. Not pressing it
                        // is right; reporting the command as done would not be.
                        if !target_in_front(index, named.as_ref()) {
                            return Ok(window_changed(index));
                        }
                        // An Enter that could not be sent leaves the command unfinished.
                        if !send_enter_key() {
                            return Ok(ActionOutcome::Failed(ActionFailure::Keys));
                        }
                    }
                }
                ActionStep::ReadSelection | ActionStep::LlmTransform { .. } => {}
                ActionStep::FocusApp {
                    processes,
                    window_title_contains,
                } => {
                    // Wayland gives no way to list or raise another app's window.
                    if !crate::context::can_switch_windows() {
                        println!("[FOCUS] switching windows is not possible in this session");
                        return Ok(ActionOutcome::Failed(ActionFailure::FocusRefused));
                    }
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
                    let deadline = Instant::now()
                        + Duration::from_millis((*timeout_ms).min(WAIT_FOR_WINDOW_MAX_MS));
                    let arrived = loop {
                        let front = front_window();
                        if let Some(w) = front.filter(|w| {
                            window_matches(
                                processes,
                                window_title_contains,
                                &w.process_name,
                                &w.title,
                            )
                        }) {
                            break Some(w);
                        }
                        if Instant::now() >= deadline {
                            break None;
                        }
                        thread::sleep(Duration::from_millis(50));
                    };
                    // Unlike the input checks, a window that cannot be read is not a pass
                    // here: this step exists to establish who is in front.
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
                            if crate::context::window_in_front(origin.handle) {
                                // Already back.
                            } else if !crate::context::known_app_in_front(there.handle, there.pid) {
                                // The user has gone somewhere else; leave them there.
                                println!("[FOCUS] not returning: another app was brought forward meanwhile");
                            } else if !focus_window(origin, true) {
                                println!(
                                    "[FOCUS] could not return to \"{}\" ({})",
                                    origin.title, origin.process_name
                                );
                                return Ok(ActionOutcome::Failed(ActionFailure::FocusRefused));
                            }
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

fn send_key_chord(chord: &KeyChord) -> bool {
    if is_wayland_session() {
        let mut args: Vec<String> = Vec::new();
        if chord.ctrl {
            args.extend(["-M".into(), "ctrl".into()]);
        }
        if chord.alt {
            args.extend(["-M".into(), "alt".into()]);
        }
        if chord.shift {
            args.extend(["-M".into(), "shift".into()]);
        }
        if chord.win {
            args.extend(["-M".into(), "logo".into()]);
        }
        if let Some(k) = token_to_wtype_key(&chord.key) {
            args.extend(["-k".into(), k]);
            if chord.win {
                args.extend(["-m".into(), "logo".into()]);
            }
            if chord.shift {
                args.extend(["-m".into(), "shift".into()]);
            }
            if chord.alt {
                args.extend(["-m".into(), "alt".into()]);
            }
            if chord.ctrl {
                args.extend(["-m".into(), "ctrl".into()]);
            }
            if Command::new("wtype")
                .args(&args)
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
            {
                return true;
            }
        }
    }

    if let Some(combo) = chord_to_xdotool(chord) {
        if Command::new("xdotool")
            .args(["key", "--clearmodifiers", &combo])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return true;
        }
    }
    false
}

fn token_to_wtype_key(tok: &KeyToken) -> Option<String> {
    Some(match tok {
        KeyToken::Enter => "Return".into(),
        KeyToken::Tab => "Tab".into(),
        KeyToken::Escape => "Escape".into(),
        KeyToken::Space => "space".into(),
        KeyToken::Backspace => "BackSpace".into(),
        KeyToken::Delete => "Delete".into(),
        KeyToken::Up => "Up".into(),
        KeyToken::Down => "Down".into(),
        KeyToken::Left => "Left".into(),
        KeyToken::Right => "Right".into(),
        KeyToken::Home => "Home".into(),
        KeyToken::End => "End".into(),
        KeyToken::MediaPlayPause => "XF86AudioPlay".into(),
        KeyToken::MediaNext => "XF86AudioNext".into(),
        KeyToken::MediaPrev => "XF86AudioPrev".into(),
        KeyToken::VolumeMute => "XF86AudioMute".into(),
        KeyToken::Char('/') => "slash".into(),
        KeyToken::Char(c) => c.to_string(),
    })
}

fn chord_to_xdotool(chord: &KeyChord) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if chord.ctrl {
        parts.push("ctrl".into());
    }
    if chord.alt {
        parts.push("alt".into());
    }
    if chord.shift {
        parts.push("shift".into());
    }
    if chord.win {
        parts.push("super".into());
    }
    parts.push(token_to_wtype_key(&chord.key)?);
    Some(parts.join("+"))
}
