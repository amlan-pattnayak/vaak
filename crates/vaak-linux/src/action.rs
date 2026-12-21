//! Linux voice-action executor mirroring `Win32ActionExecutor`.

use std::process::Command;
use std::thread;
use std::time::Duration;

use vaak_core::plugins::{ActionStep, ExecutionPlan};
use vaak_core::ports::{InjectOutcome, TargetContext, TextInjector};

pub use vaak_core::ports::{parse_chord, ActionFailure, ActionOutcome, KeyChord, KeyToken};

use crate::clipboard::{
    foreground_unchanged, send_enter_key, write_clipboard_only, LinuxClipboardInjector,
};
use crate::is_wayland_session;

pub struct LinuxActionExecutor;

impl LinuxActionExecutor {
    pub fn execute(plan: &ExecutionPlan, ctx: &TargetContext) -> anyhow::Result<ActionOutcome> {
        // Stop if the user switched windows while the speech was being transcribed. A plan
        // that only opens a page (and waits) sends nothing to the window in front, so it
        // runs wherever the user is now, as on Windows.
        if !plan.is_foreground_independent() && !foreground_unchanged(ctx.hwnd) {
            if !plan.payload.is_empty() {
                let _ = write_clipboard_only(&plan.payload);
            }
            return Ok(ActionOutcome::ForegroundChangedFallbackClipboard);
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
        for step in &plan.steps {
            match step {
                ActionStep::SendKeys { keys } => {
                    if let Some(chord) = parse_chord(keys) {
                        if !modifiers_released() {
                            return Ok(ActionOutcome::Failed(ActionFailure::ModifierHeld));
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
                ActionStep::PastePayload => {
                    if !plan.payload.is_empty() {
                        if !modifiers_released() {
                            return Ok(ActionOutcome::Failed(ActionFailure::ModifierHeld));
                        }
                        match injector.inject_into_start_window(&plan.payload, ctx, false)? {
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
                ActionStep::PasteTemplate { template } => {
                    let clip = if template.contains("{{clipboard}}") {
                        crate::clipboard::read_clipboard_text().unwrap_or_default()
                    } else {
                        String::new()
                    };
                    let rendered = vaak_core::plugins::expand_paste_template(
                        template,
                        &plan.payload,
                        &clip,
                    );
                    if !rendered.is_empty() {
                        if !modifiers_released() {
                            return Ok(ActionOutcome::Failed(ActionFailure::ModifierHeld));
                        }
                        match injector.inject_into_start_window(&rendered, ctx, false)? {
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
                        // waiting, and Enter goes to whatever is in front.
                        if !foreground_unchanged(ctx.hwnd) {
                            continue;
                        }
                        let _ = send_enter_key();
                    }
                }
                ActionStep::ReadSelection | ActionStep::LlmTransform { .. } => {}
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
