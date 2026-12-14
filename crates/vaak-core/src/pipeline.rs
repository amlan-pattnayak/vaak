use anyhow::Result;

use crate::config::{DictionaryConfig, ModeProfile, ModelTier, ResolvedLlm, VaakConfig};
use crate::ports::{HudState, TargetContext};
use crate::tier0::run_tier0;

/// Enforces the `never_auto_execute` safety invariant before injection.
pub fn effective_auto_send(requested_auto_send: bool, mode: &ModeProfile) -> bool {
    if mode.never_auto_execute {
        false
    } else {
        requested_auto_send
    }
}

/// Returns true when a terminal emulator's active window title clearly belongs to a native
/// Windows shell (PowerShell, pwsh, cmd.exe, or a Windows backslash path like `C:\` or `~\`)
/// rather than a WSL2 / Linux pane. Used to avoid falsely attributing a split Windows pane
/// (e.g. PowerShell inside Rex / WezTerm / Windows Terminal) to a background WSL multiplexer.
pub fn is_windows_shell_title(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    // Explicit Linux / WSL markers win if present.
    if lower.contains("wsl")
        || lower.contains("/home/")
        || lower.contains("/mnt/")
        || lower.contains("ubuntu")
        || lower.contains("debian")
        || lower.contains("herdr")
        || lower.contains("tmux")
        || lower.contains("zellij")
    {
        return false;
    }
    lower.contains("powershell")
        || lower.contains("pwsh")
        || lower.contains("cmd.exe")
        || lower.contains("command prompt")
        || title.contains(":\\")
        || title.contains("~\\")
}

/// Formats the short target badge displayed on the floating pill.
pub fn format_target_badge(ctx: &TargetContext) -> String {
    let clean_proc = ctx
        .process_name
        .strip_suffix(".exe")
        .or_else(|| ctx.process_name.strip_suffix(".EXE"))
        .unwrap_or(&ctx.process_name);

    if let Some(wsl) = &ctx.wsl {
        let mux = wsl.multiplexer.as_deref().or(if wsl.in_tmux {
            Some("tmux")
        } else {
            None
        });
        match (mux, wsl.leaf_command.as_deref()) {
            #[cfg(windows)]
            (Some("tmux"), Some(leaf)) => return format!("WSL · tmux · {leaf}"),
            #[cfg(not(windows))]
            (Some("tmux"), Some(leaf)) => return format!("tmux · {leaf}"),
            #[cfg(windows)]
            (Some("tmux"), None) => return "WSL · tmux".to_string(),
            #[cfg(not(windows))]
            (Some("tmux"), None) => return "tmux".to_string(),
            #[cfg(windows)]
            (Some("herdr"), Some(leaf)) => return format!("WSL · herdr · {leaf}"),
            #[cfg(not(windows))]
            (Some("herdr"), Some(leaf)) => return format!("herdr · {leaf}"),
            #[cfg(windows)]
            (Some("herdr"), None) => return "WSL · herdr".to_string(),
            #[cfg(not(windows))]
            (Some("herdr"), None) => return "herdr".to_string(),
            #[cfg(windows)]
            (Some("zellij"), Some(leaf)) => return format!("WSL · zellij · {leaf}"),
            #[cfg(not(windows))]
            (Some("zellij"), Some(leaf)) => return format!("zellij · {leaf}"),
            #[cfg(windows)]
            (Some("zellij"), None) => return "WSL · zellij".to_string(),
            #[cfg(not(windows))]
            (Some("zellij"), None) => return "zellij".to_string(),
            (_, Some(leaf)) => {
                if !clean_proc.is_empty() {
                    return format!("{clean_proc} · {leaf}");
                }
                #[cfg(windows)]
                return format!("WSL · {leaf}");
                #[cfg(not(windows))]
                return leaf.to_string();
            }
            _ => {}
        }
    }
    if clean_proc.is_empty() {
        "Desktop".to_string()
    } else {
        #[cfg(windows)]
        {
            format!("Win · {clean_proc}")
        }
        #[cfg(not(windows))]
        {
            clean_proc.to_string()
        }
    }
}

/// Pure helper combining Tier 0 + mode policy to decide whether Tier 1/2 LLM should run.
/// Everyday dictation (e.g. `prose`, `agent-light`) stays pure Whisper + Tier-0 unless
/// `cfg.llm.apply_to_dictation` is explicitly enabled; explicit transform modes
/// (`agent-structured`, `shell-translate`, `Strong`, `Byok`) always use the configured LLM.
///
/// The short-utterance bypass (`bypass_max_words`) applies to clean-up only: a transform mode
/// must reach the LLM however short the request ("show disk usage" is 3 words).
pub fn prepare_cleanup_stage(
    raw_transcript: &str,
    cfg: &VaakConfig,
    dict: &DictionaryConfig,
    mode: &ModeProfile,
) -> Result<(String, bool)> {
    let explicit_transform_mode = is_transform_mode(mode);
    let llm_disabled = matches!(cfg.resolve_llm(), ResolvedLlm::None)
        || mode.model_tier == ModelTier::None
        || (!cfg.llm.apply_to_dictation && !explicit_transform_mode);
    let bypass_max_words = if explicit_transform_mode {
        0 // only an empty transcript skips the LLM
    } else {
        cfg.llm.bypass_max_words
    };
    let out = run_tier0(
        raw_transcript,
        &dict.phonetic_map,
        bypass_max_words,
        llm_disabled,
    );
    Ok((out.text, !out.skip_llm))
}

/// A mode whose LLM output is meant to differ from the spoken words (a structured agent prompt,
/// a shell command), as opposed to clean-up, which keeps the words and fixes them.
pub fn is_transform_mode(mode: &ModeProfile) -> bool {
    mode.model_tier == ModelTier::Strong
        || mode.model_tier == ModelTier::Byok
        || matches!(mode.id.as_str(), "agent-structured" | "shell-translate")
}

/// Identifies the active shell environment from `TargetContext` so `shell-translate` emits
/// syntax for the exact shell the user has focused (WSL bash/zsh/fish vs Windows PowerShell/cmd).
pub fn active_shell_hint(ctx: &TargetContext) -> &'static str {
    if let Some(wsl) = &ctx.wsl {
        if let Some(leaf) = wsl.leaf_command.as_deref() {
            match leaf.trim().to_ascii_lowercase().as_str() {
                "zsh" => return "zsh (Linux / WSL2)",
                "bash" => return "bash (Linux / WSL2)",
                "fish" => return "fish (Linux / WSL2)",
                "nu" => return "nushell (Linux / WSL2)",
                "sh" => return "POSIX sh (Linux / WSL2)",
                "pwsh" => return "PowerShell (pwsh)",
                _ => {}
            }
        }
    }
    let proc_lower = ctx.process_name.to_ascii_lowercase();
    let title_lower = ctx.window_title.to_ascii_lowercase();
    if proc_lower == "cmd.exe"
        || title_lower.contains("cmd.exe")
        || title_lower.contains("command prompt")
    {
        return "Windows Command Prompt (cmd.exe)";
    }
    if proc_lower == "powershell.exe"
        || proc_lower == "pwsh.exe"
        || is_windows_shell_title(&ctx.window_title)
    {
        return "Windows PowerShell";
    }
    "bash (Linux / WSL2) or PowerShell"
}

/// Returns the final system prompt sent for `mode` in `ctx`. For `shell-translate`, appends
/// the detected active shell so the LLM never has to guess between bash and PowerShell.
pub fn effective_mode_system_prompt(mode: &ModeProfile, ctx: &TargetContext) -> String {
    if mode.id == "shell-translate" {
        format!(
            "{}\nActive shell: {}.",
            mode.prompt.system.trim(),
            active_shell_hint(ctx)
        )
    } else {
        mode.prompt.system.clone()
    }
}

/// Reconstructs the active shell hint from a persisted `DictationRecord`'s `app` and `detail`
/// fields so replaying a `SHELL` dictation preserves its original PowerShell / cmd / WSL target.
pub fn shell_hint_from_record(app: Option<&str>, detail: Option<&str>) -> &'static str {
    if let Some(d) = detail {
        match d.trim().to_ascii_lowercase().as_str() {
            "zsh" => return "zsh (Linux / WSL2)",
            "bash" => return "bash (Linux / WSL2)",
            "fish" => return "fish (Linux / WSL2)",
            "nu" => return "nushell (Linux / WSL2)",
            "sh" => return "POSIX sh (Linux / WSL2)",
            "pwsh" => return "PowerShell (pwsh)",
            "powershell" => return "Windows PowerShell",
            "cmd" => return "Windows Command Prompt (cmd.exe)",
            _ => {}
        }
    }
    if let Some(a) = app {
        let lower = a.trim().to_ascii_lowercase();
        if lower == "cmd" || lower.contains("cmd.exe") || lower.contains("command prompt") {
            return "Windows Command Prompt (cmd.exe)";
        }
        if lower.contains("powershell") || lower.contains("pwsh") {
            return "Windows PowerShell";
        }
        if lower.starts_with("wsl") {
            return "bash (Linux / WSL2)";
        }
    }
    "bash (Linux / WSL2) or PowerShell"
}

/// Replay equivalent of `effective_mode_system_prompt` using persisted history metadata.
pub fn effective_mode_system_prompt_for_replay(
    mode: &ModeProfile,
    app: Option<&str>,
    detail: Option<&str>,
) -> String {
    if mode.id == "shell-translate" {
        format!(
            "{}\nActive shell: {}.",
            mode.prompt.system.trim(),
            shell_hint_from_record(app, detail)
        )
    } else {
        mode.prompt.system.clone()
    }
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

    #[test]
    fn short_requests_reach_the_llm_in_transform_modes_only() {
        let mut cfg: VaakConfig =
            toml::from_str(include_str!("../../../defaults/config.toml")).expect("default config");
        cfg.llm.provider = "local".into();
        cfg.llm.apply_to_dictation = true;
        cfg.llm.bypass_max_words = 5;
        let dict = DictionaryConfig::default();
        let mode = |id: &str, tier: ModelTier| ModeProfile {
            id: id.into(),
            label: id.to_ascii_uppercase(),
            model_tier: tier,
            never_auto_execute: false,
            matcher: ModeMatch::default(),
            prompt: ModePrompt { system: String::new() },
        };

        // 3 words: clean-up skips the LLM, but shell-translate must still translate it.
        let (_, run) =
            prepare_cleanup_stage("Show disk usage.", &cfg, &dict, &mode("prose", ModelTier::Default))
                .unwrap();
        assert!(!run, "short prose keeps the bypass");
        for (id, tier) in [
            ("shell-translate", ModelTier::Strong),
            ("agent-structured", ModelTier::Default),
        ] {
            let (_, run) =
                prepare_cleanup_stage("Show disk usage.", &cfg, &dict, &mode(id, tier)).unwrap();
            assert!(run, "{id} must reach the LLM for a 3-word request");
        }

        // An empty transcript (e.g. a Whisper hallucination) still skips it.
        let (text, run) = prepare_cleanup_stage(
            "",
            &cfg,
            &dict,
            &mode("shell-translate", ModelTier::Strong),
        )
        .unwrap();
        assert!(text.is_empty() && !run);
    }

    #[test]
    fn formats_target_badge_for_tmux_zellij_and_direct_terminals() {
        use vaak_bridge_proto::WslContext;

        let tmux_ctx = TargetContext {
            process_name: "wezterm-gui.exe".into(),
            wsl: Some(WslContext {
                in_tmux: true,
                multiplexer: Some("tmux".into()),
                leaf_command: Some("claude".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        #[cfg(windows)]
        assert_eq!(format_target_badge(&tmux_ctx), "WSL · tmux · claude");
        #[cfg(not(windows))]
        assert_eq!(format_target_badge(&tmux_ctx), "tmux · claude");

        let zellij_ctx = TargetContext {
            process_name: "ghostty.exe".into(),
            wsl: Some(WslContext {
                in_tmux: false,
                multiplexer: Some("zellij".into()),
                leaf_command: Some("nvim".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        #[cfg(windows)]
        assert_eq!(format_target_badge(&zellij_ctx), "WSL · zellij · nvim");
        #[cfg(not(windows))]
        assert_eq!(format_target_badge(&zellij_ctx), "zellij · nvim");

        let herdr_ctx = TargetContext {
            process_name: "rex.exe".into(),
            wsl: Some(WslContext {
                in_tmux: false,
                multiplexer: Some("herdr".into()),
                leaf_command: Some("agy".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        #[cfg(windows)]
        assert_eq!(format_target_badge(&herdr_ctx), "WSL · herdr · agy");
        #[cfg(not(windows))]
        assert_eq!(format_target_badge(&herdr_ctx), "herdr · agy");

        let direct_ctx = TargetContext {
            process_name: "rex.exe".into(),
            wsl: Some(WslContext {
                in_tmux: false,
                multiplexer: Some("direct".into()),
                leaf_command: Some("herdr".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(format_target_badge(&direct_ctx), "rex · herdr");
    }

    #[test]
    fn detects_windows_shell_titles_inside_multiplexed_terminals() {
        assert!(is_windows_shell_title("vaak-settings ~\\vaak-alpha"));
        assert!(is_windows_shell_title("Windows PowerShell"));
        assert!(is_windows_shell_title("pwsh - C:\\Users\\dev"));
        assert!(is_windows_shell_title("Command Prompt"));
        assert!(!is_windows_shell_title("wsl /home/dev/projects/vaak"));
        assert!(!is_windows_shell_title("agy --conversation=123"));
        assert!(!is_windows_shell_title("Rex"));
    }

    #[test]
    fn active_shell_hint_and_prompt_adapt_to_wsl_and_windows_shells() {
        use vaak_bridge_proto::WslContext;

        let shell_mode: ModeProfile =
            toml::from_str(include_str!("../../../defaults/modes/shell-translate.toml"))
                .expect("valid shell-translate.toml");
        assert!(shell_mode.never_auto_execute);
        assert!(is_transform_mode(&shell_mode));

        let wsl_zsh = TargetContext {
            process_name: "WindowsTerminal.exe".into(),
            wsl: Some(WslContext {
                leaf_command: Some("zsh".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(active_shell_hint(&wsl_zsh), "zsh (Linux / WSL2)");
        assert!(effective_mode_system_prompt(&shell_mode, &wsl_zsh)
            .contains("Active shell: zsh (Linux / WSL2)."));

        let win_ps = TargetContext {
            process_name: "WindowsTerminal.exe".into(),
            window_title: "Windows PowerShell".into(),
            ..Default::default()
        };
        assert_eq!(active_shell_hint(&win_ps), "Windows PowerShell");
        assert!(effective_mode_system_prompt(&shell_mode, &win_ps)
            .contains("Active shell: Windows PowerShell."));

        let win_cmd = TargetContext {
            process_name: "cmd.exe".into(),
            window_title: "Command Prompt".into(),
            ..Default::default()
        };
        assert_eq!(active_shell_hint(&win_cmd), "Windows Command Prompt (cmd.exe)");

        // Non-shell modes keep their system prompt untouched.
        let prose_mode: ModeProfile =
            toml::from_str(include_str!("../../../defaults/modes/prose.toml"))
                .expect("valid prose.toml");
        assert_eq!(
            effective_mode_system_prompt(&prose_mode, &win_ps),
            prose_mode.prompt.system
        );

        // Replay preserves shell hint from persisted history app/detail fields.
        assert!(
            effective_mode_system_prompt_for_replay(&shell_mode, Some("Windows PowerShell"), None)
                .contains("Active shell: Windows PowerShell.")
        );
        assert!(
            effective_mode_system_prompt_for_replay(&shell_mode, Some("WezTerm"), Some("zsh"))
                .contains("Active shell: zsh (Linux / WSL2).")
        );
        assert!(
            effective_mode_system_prompt_for_replay(&shell_mode, Some("cmd.exe"), None)
                .contains("Active shell: Windows Command Prompt (cmd.exe).")
        );
    }

    #[test]
    fn raw_mode_always_skips_llm_while_keeping_tier0_dictionary() {
        let mut cfg: VaakConfig =
            toml::from_str(include_str!("../../../defaults/config.toml")).expect("default config");
        cfg.llm.provider = "local".into();
        cfg.llm.apply_to_dictation = true;
        let mut dict = DictionaryConfig::default();
        dict.phonetic_map.insert("vark".into(), "vaak".into());

        let raw_mode: ModeProfile =
            toml::from_str(include_str!("../../../defaults/modes/raw.toml")).expect("valid raw.toml");
        let (text, run_llm) =
            prepare_cleanup_stage("check vark status right now please", &cfg, &dict, &raw_mode)
                .unwrap();
        assert!(!run_llm, "raw mode (model_tier = none) must never invoke LLM");
        assert!(text.contains("vaak"), "Tier 0 dictionary fixes still apply in raw mode");
    }
}
