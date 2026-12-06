use anyhow::Result;

use crate::config::{DictionaryConfig, ModeProfile, ModelTier, VaakConfig};
use crate::ports::{HudState, TargetContext};
use crate::tier0::run_tier0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineState {
    Idle,
    Recording,
    Processing,
    Injecting,
}

/// Enforces the `never_auto_execute` safety invariant before injection.
pub fn effective_auto_send(requested_auto_send: bool, mode: &ModeProfile) -> bool {
    if mode.never_auto_execute {
        false
    } else {
        requested_auto_send
    }
}

/// Formats the short target badge displayed on the floating pill.
pub fn format_target_badge(ctx: &TargetContext) -> String {
    if let Some(wsl) = &ctx.wsl {
        if let Some(leaf) = &wsl.leaf_command {
            return format!("WSL · tmux · {leaf}");
        }
        return "WSL · tmux".to_string();
    }
    let clean_proc = ctx
        .process_name
        .strip_suffix(".exe")
        .unwrap_or(&ctx.process_name);
    if clean_proc.is_empty() {
        "Desktop".to_string()
    } else {
        format!("Win · {clean_proc}")
    }
}

/// Pure helper combining Tier 0 + mode policy to decide whether Tier 1/2 LLM should run.
/// Everyday dictation (e.g. `prose`, `agent-light`) stays pure Whisper + Tier-0 unless
/// `cfg.llm.apply_to_dictation` is explicitly enabled; explicit transform modes
/// (`agent-structured`, `shell-translate`, `Strong`, `Byok`) always use the configured LLM.
pub fn prepare_cleanup_stage(
    raw_transcript: &str,
    cfg: &VaakConfig,
    dict: &DictionaryConfig,
    mode: &ModeProfile,
) -> Result<(String, bool)> {
    let explicit_transform_mode = mode.model_tier == ModelTier::Strong
        || mode.model_tier == ModelTier::Byok
        || matches!(mode.id.as_str(), "agent-structured" | "shell-translate");
    let llm_disabled = cfg.llm.provider == "none"
        || mode.model_tier == ModelTier::None
        || (!cfg.llm.apply_to_dictation && !explicit_transform_mode);
    let out = run_tier0(
        raw_transcript,
        &dict.phonetic_map,
        cfg.llm.bypass_max_words,
        llm_disabled,
    );
    Ok((out.text, !out.skip_llm))
}

pub fn listening_hud(cfg: &VaakConfig, ctx: &TargetContext, mode: &ModeProfile, rms: f32) -> HudState {
    HudState::Listening {
        target_badge: format_target_badge(ctx),
        mode_badge: mode.label.clone(),
        cloud_active: cfg.is_cloud_active(mode),
        rms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ModeMatch, ModePrompt};

    #[test]
    fn never_auto_execute_blocks_auto_send() {
        let shell_mode = ModeProfile {
            id: "shell-translate".into(),
            label: "SHELL".into(),
            model_tier: ModelTier::Strong,
            never_auto_execute: true,
            matcher: ModeMatch::default(),
            prompt: ModePrompt { system: String::new() },
        };
        assert!(!effective_auto_send(true, &shell_mode));
    }

    #[test]
    fn decoupled_dictation_skips_llm_for_prose_but_keeps_structured_active() {
        let mut cfg: VaakConfig =
            toml::from_str(include_str!("../../../defaults/config.toml")).expect("default config");
        cfg.llm.provider = "local".into();
        cfg.llm.apply_to_dictation = false;
        let dict = DictionaryConfig::default();

        let prose = ModeProfile {
            id: "prose".into(),
            label: "PROSE".into(),
            model_tier: ModelTier::Default,
            never_auto_execute: false,
            matcher: ModeMatch::default(),
            prompt: ModePrompt { system: String::new() },
        };
        let (_, run_prose) = prepare_cleanup_stage(
            "This is a long sentence that should stay faithful to Whisper.",
            &cfg,
            &dict,
            &prose,
        )
        .unwrap();
        assert!(!run_prose);

        let structured = ModeProfile {
            id: "agent-structured".into(),
            label: "STRUCTURED".into(),
            model_tier: ModelTier::Strong,
            never_auto_execute: false,
            matcher: ModeMatch::default(),
            prompt: ModePrompt { system: String::new() },
        };
        let (_, run_structured) = prepare_cleanup_stage(
            "Build a feature with strict constraints and clear acceptance criteria.",
            &cfg,
            &dict,
            &structured,
        )
        .unwrap();
        assert!(run_structured);
    }
}
