use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::ports::TargetContext;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ActionSafety {
    ReadOnly,
    #[default]
    Mutating,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ActionStep {
    SendKeys { keys: String },
    WaitMs { ms: u64 },
    PastePayload,
    PressEnter,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginMatch {
    #[serde(default)]
    pub processes: Vec<String>,
    #[serde(default)]
    pub window_title_contains: Vec<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginAction {
    pub id: String,
    pub label: String,
    pub triggers: Vec<String>,
    #[serde(default)]
    pub safety: ActionSafety,
    #[serde(default)]
    pub allow_in_editable: bool,
    #[serde(default = "default_true")]
    pub require_payload: bool,
    #[serde(default = "default_true")]
    pub strip_trailing_punctuation: bool,
    #[serde(default)]
    pub auto_submit: bool,
    #[serde(default)]
    pub allow_mutating_auto_submit: bool,
    #[serde(default)]
    pub steps: Vec<ActionStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginSpec {
    pub id: String,
    pub label: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, rename = "match")]
    pub matcher: PluginMatch,
    #[serde(default)]
    pub actions: Vec<PluginAction>,
}

/// Concrete, OS-agnostic execution plan emitted by `PluginRegistry::match_intent`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionPlan {
    pub plugin_id: String,
    pub plugin_label: String,
    pub action_id: String,
    pub action_label: String,
    pub payload: String,
    pub effective_auto_submit: bool,
    pub steps: Vec<ActionStep>,
}

impl ExecutionPlan {
    pub fn method_name(&self) -> String {
        format!("plugin:{}:{}", self.plugin_id, self.action_id)
    }

    pub fn detail_label(&self) -> String {
        format!("{} · {}", self.plugin_label, self.action_label)
    }

    pub fn hud_preview(&self) -> String {
        if self.payload.is_empty() {
            self.detail_label()
        } else {
            format!("{} — {}", self.detail_label(), self.payload)
        }
    }
}

/// Ordered registry of declarative contextual action plugins loaded from `%APPDATA%\vaak\plugins\*.toml`.
#[derive(Debug, Clone, Default)]
pub struct PluginRegistry {
    plugins: Vec<PluginSpec>,
}

impl PluginRegistry {
    pub fn from_specs(mut plugins: Vec<PluginSpec>) -> Self {
        plugins.sort_by(|a, b| a.id.cmp(&b.id));
        Self { plugins }
    }

    /// Loads all `*.toml` plugins from `dir`. Missing directory returns an empty registry.
    pub fn load_dir(dir: &Path) -> Result<Self> {
        if !dir.exists() {
            return Ok(Self::default());
        }
        let mut plugins = Vec::new();
        for entry in fs::read_dir(dir)
            .with_context(|| format!("failed to read plugins dir {}", dir.display()))?
        {
            let path = entry?.path();
            if path.extension().and_then(|e| e.to_str()) == Some("toml") {
                let raw = fs::read_to_string(&path)
                    .with_context(|| format!("failed to read plugin {}", path.display()))?;
                let spec: PluginSpec = toml::from_str(&raw)
                    .with_context(|| format!("invalid plugin TOML in {}", path.display()))?;
                plugins.push(spec);
            }
        }
        Ok(Self::from_specs(plugins))
    }

    pub fn plugins(&self) -> &[PluginSpec] {
        &self.plugins
    }

    /// Returns the first enabled plugin whose process/title matcher fits `ctx` (for HUD badge display).
    pub fn matched_plugin(&self, ctx: &TargetContext) -> Option<&PluginSpec> {
        self.plugins
            .iter()
            .find(|p| p.enabled && context_matches(&p.matcher, ctx))
    }

    /// Matches a Tier-0-cleaned utterance against enabled plugins for `ctx`.
    pub fn match_intent(&self, tier0_text: &str, ctx: &TargetContext) -> Option<ExecutionPlan> {
        let trimmed = tier0_text.trim();
        if trimmed.is_empty() {
            return None;
        }

        for plugin in &self.plugins {
            if !plugin.enabled || !context_matches(&plugin.matcher, ctx) {
                continue;
            }

            for action in &plugin.actions {
                if ctx.focus_editable && !action.allow_in_editable {
                    continue;
                }

                // Longest-prefix trigger match so "search for" beats "search".
                let mut triggers: Vec<&str> = action
                    .triggers
                    .iter()
                    .map(String::as_str)
                    .filter(|t| !t.trim().is_empty())
                    .collect();
                triggers.sort_by(|a, b| b.len().cmp(&a.len()));

                for trigger in triggers {
                    if let Some(rest) = strip_trigger_prefix(trimmed, trigger) {
                        let mut payload = rest.trim().to_string();
                        if action.strip_trailing_punctuation {
                            payload = payload
                                .trim_end_matches(|c: char| matches!(c, '.' | ',' | '?' | '!'))
                                .trim()
                                .to_string();
                        }
                        if action.require_payload && payload.is_empty() {
                            continue;
                        }

                        let effective_auto_submit = action.auto_submit
                            && (action.safety == ActionSafety::ReadOnly
                                || action.allow_mutating_auto_submit);

                        return Some(ExecutionPlan {
                            plugin_id: plugin.id.clone(),
                            plugin_label: plugin.label.clone(),
                            action_id: action.id.clone(),
                            action_label: action.label.clone(),
                            payload,
                            effective_auto_submit,
                            steps: action.steps.clone(),
                        });
                    }
                }
            }
        }

        None
    }
}

fn context_matches(matcher: &PluginMatch, ctx: &TargetContext) -> bool {
    if !matcher.processes.is_empty() {
        let proc_ok = matcher
            .processes
            .iter()
            .any(|p| p.eq_ignore_ascii_case(&ctx.process_name));
        if !proc_ok {
            return false;
        }
    }

    if !matcher.window_title_contains.is_empty() {
        let title_lower = ctx.window_title.to_ascii_lowercase();
        let title_ok = matcher
            .window_title_contains
            .iter()
            .any(|needle| title_lower.contains(&needle.to_ascii_lowercase()));
        if !title_ok {
            return false;
        }
    }

    true
}

/// Case-insensitive word-boundary prefix match, trimming leading separators (` `, `,`, `:`, `-`).
fn strip_trigger_prefix<'a>(input: &'a str, trigger: &str) -> Option<&'a str> {
    let trig = trigger.trim();
    if trig.is_empty() || input.len() < trig.len() {
        return None;
    }
    if !input.is_char_boundary(trig.len()) {
        return None;
    }
    let (head, tail) = input.split_at(trig.len());
    if !head.eq_ignore_ascii_case(trig) {
        return None;
    }

    // Must end on a word boundary (end of string, whitespace, or punctuation).
    if let Some(first) = tail.chars().next() {
        if first.is_alphanumeric() {
            return None;
        }
    }

    let cleaned = tail.trim_start_matches(|c: char| {
        c.is_whitespace() || matches!(c, ',' | ':' | '-' | '—' | '.')
    });
    Some(cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::TargetKind;

    const YOUTUBE_TOML: &str = include_str!("../../../defaults/plugins/youtube.toml");

    fn yt_registry() -> PluginRegistry {
        let spec: PluginSpec = toml::from_str(YOUTUBE_TOML).expect("valid youtube.toml");
        PluginRegistry::from_specs(vec![spec])
    }

    fn yt_ctx(focus_editable: bool) -> TargetContext {
        TargetContext {
            kind: TargetKind::WindowsNative,
            process_name: "chrome.exe".into(),
            window_title: "Rust Async - YouTube - Google Chrome".into(),
            wsl: None,
            focus_editable,
            hwnd: 1234,
        }
    }

    #[test]
    fn parses_default_youtube_plugin_and_matches_longest_trigger() {
        let reg = yt_registry();
        let plan = reg
            .match_intent("Search for rust async tutorial.", &yt_ctx(false))
            .expect("should match youtube search");
        assert_eq!(plan.plugin_id, "youtube");
        assert_eq!(plan.action_id, "search");
        assert_eq!(plan.payload, "rust async tutorial");
        assert!(plan.effective_auto_submit);
        assert_eq!(plan.method_name(), "plugin:youtube:search");
    }

    #[test]
    fn strips_punctuation_after_trigger_and_at_end() {
        let reg = yt_registry();
        let plan = reg
            .match_intent("Search, Neovim LSP setup?!", &yt_ctx(false))
            .expect("should match");
        assert_eq!(plan.payload, "Neovim LSP setup");
    }

    #[test]
    fn skips_when_focus_is_editable() {
        let reg = yt_registry();
        assert!(reg
            .match_intent("search for the timestamp at 4:20", &yt_ctx(true))
            .is_none());
    }

    #[test]
    fn rejects_empty_payload_when_required() {
        let reg = yt_registry();
        assert!(reg.match_intent("search.", &yt_ctx(false)).is_none());
    }

    #[test]
    fn ignores_non_matching_window_or_process() {
        let reg = yt_registry();
        let mut ctx = yt_ctx(false);
        ctx.window_title = "GitHub - Google Chrome".into();
        assert!(reg.match_intent("search rust", &ctx).is_none());

        let mut ctx2 = yt_ctx(false);
        ctx2.process_name = "notepad.exe".into();
        assert!(reg.match_intent("search rust", &ctx2).is_none());
    }

    #[test]
    fn mutating_safety_hard_blocks_auto_submit_unless_explicitly_allowed() {
        let mut spec: PluginSpec = toml::from_str(YOUTUBE_TOML).unwrap();
        spec.actions[0].safety = ActionSafety::Mutating;
        spec.actions[0].auto_submit = true;
        spec.actions[0].allow_mutating_auto_submit = false;
        let reg = PluginRegistry::from_specs(vec![spec.clone()]);
        let plan = reg.match_intent("search test", &yt_ctx(false)).unwrap();
        assert!(!plan.effective_auto_submit);

        spec.actions[0].allow_mutating_auto_submit = true;
        let reg2 = PluginRegistry::from_specs(vec![spec]);
        let plan2 = reg2.match_intent("search test", &yt_ctx(false)).unwrap();
        assert!(plan2.effective_auto_submit);
    }
}
