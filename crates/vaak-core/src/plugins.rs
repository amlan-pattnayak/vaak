use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::ports::{TargetContext, TargetKind};

/// True unless the focused window is known to be an ordinary (non-terminal) app.
/// Unidentified windows count too: an elevated terminal hides its process name.
fn may_be_terminal(ctx: &TargetContext) -> bool {
    ctx.kind != TargetKind::WindowsNative
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ActionSafety {
    ReadOnly,
    #[default]
    Mutating,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TransformOutput {
    #[default]
    Replace,
    Clipboard,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ActionStep {
    SendKeys { keys: String },
    WaitMs { ms: u64 },
    PastePayload,
    PasteTemplate { template: String },
    OpenUrl { template: String },
    ReadSelection,
    LlmTransform {
        system_prompt: String,
        #[serde(default)]
        output: TransformOutput,
    },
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
    /// The file this pack was loaded from, so a save goes back to it even when its name is
    /// not `<id>.toml`. Never read from or written to TOML; `None` for a brand-new pack.
    #[serde(skip)]
    pub source_path: Option<PathBuf>,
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

    /// True if every step in this plan is foreground-independent (e.g. `open_url` or `wait_ms`).
    pub fn is_foreground_independent(&self) -> bool {
        !self.steps.is_empty()
            && self
                .steps
                .iter()
                .all(|s| matches!(s, ActionStep::OpenUrl { .. } | ActionStep::WaitMs { .. }))
    }

    /// Returns the first `LlmTransform` step if this plan performs selection-aware voice editing.
    pub fn llm_transform_step(&self) -> Option<(&str, TransformOutput)> {
        self.steps.iter().find_map(|s| match s {
            ActionStep::LlmTransform {
                system_prompt,
                output,
            } => Some((system_prompt.as_str(), *output)),
            _ => None,
        })
    }

    pub fn needs_selection(&self) -> bool {
        self.steps
            .iter()
            .any(|s| matches!(s, ActionStep::ReadSelection))
    }
}

/// Builds the structured user message passed to the LLM for selection-aware voice editing.
pub fn build_transform_user_prompt(selection: &str, instruction: &str) -> String {
    let inst = instruction.trim();
    if inst.is_empty() {
        format!("Selected text:\n{selection}")
    } else {
        format!("Instruction: {inst}\n\nSelected text:\n{selection}")
    }
}

/// Percent-encodes a spoken query for safe insertion into `https://` / `http://` URL templates.
pub fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            other => {
                use std::fmt::Write;
                let _ = write!(out, "%{other:02X}");
            }
        }
    }
    out
}

/// Expands `{{query}}` / `{{payload}}` in a URL template and enforces an `http(s)://` scheme.
pub fn expand_url_template(template: &str, payload: &str) -> Option<String> {
    let encoded = percent_encode_query(payload.trim());
    let url = template
        .replace("{{query}}", &encoded)
        .replace("{{payload}}", &encoded);
    if url.starts_with("https://") || url.starts_with("http://") {
        Some(url)
    } else {
        None
    }
}

/// Expands `{{payload}}`, `{{clipboard}}`, `{{date}}`, and `{{time}}` in a deterministic snippet template.
pub fn expand_paste_template(template: &str, payload: &str, clipboard: &str) -> String {
    let iso = crate::history::now_iso_utc(); // e.g. "2026-12-05T15:30:00Z"
    let date = iso.get(0..10).unwrap_or("2026-01-01");
    let time = iso.get(11..16).unwrap_or("00:00");
    template
        .replace("{{payload}}", payload)
        .replace("{{clipboard}}", clipboard)
        .replace("{{date}}", date)
        .replace("{{time}}", time)
}

/// Built-in declarative plugin packs shipped with `vaak`.
pub const DEFAULT_PLUGINS: &[(&str, &str)] = &[
    ("youtube.toml", include_str!("../../../defaults/plugins/youtube.toml")),
    ("github.toml", include_str!("../../../defaults/plugins/github.toml")),
    ("gmail.toml", include_str!("../../../defaults/plugins/gmail.toml")),
    ("slack-discord.toml", include_str!("../../../defaults/plugins/slack-discord.toml")),
    ("vscode.toml", include_str!("../../../defaults/plugins/vscode.toml")),
    ("spotify.toml", include_str!("../../../defaults/plugins/spotify.toml")),
    ("zz-edit.toml", include_str!("../../../defaults/plugins/zz-edit.toml")),
    ("zz-global.toml", include_str!("../../../defaults/plugins/zz-global.toml")),
];

/// Seeds any missing built-in plugin packs into `<root>/plugins/` without overwriting user edits.
pub fn ensure_default_plugins(root: &Path) {
    let dir = root.join("plugins");
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    for (filename, content) in DEFAULT_PLUGINS {
        let path = dir.join(filename);
        if !path.exists() {
            let _ = fs::write(path, content);
        }
    }
}

/// Persists a single `PluginSpec` back to the file it was loaded from
/// (`spec.source_path`), or to `<dir>/<id>.toml` for a pack that has no file yet.
///
/// When the file on disk differs from `spec` only in `enabled` (the Settings on/off toggle),
/// just that value is changed in place, keeping the user's comments and layout. Any other
/// change rewrites the whole file from `spec`.
pub fn save_plugin(dir: &Path, spec: &PluginSpec) -> Result<()> {
    let path = match &spec.source_path {
        Some(p) => p.clone(),
        None => dir.join(format!("{}.toml", spec.id)),
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Ok(existing) = fs::read_to_string(&path) {
        if let Some(patched) = set_enabled_in_place(&existing, spec) {
            return write_file_atomic(&path, &patched);
        }
    }
    let raw = toml::to_string_pretty(spec)?;
    write_file_atomic(&path, &raw)
}

/// If `existing` describes the same pack as `spec` apart from `enabled`, returns `existing` with
/// only its top-level `enabled` value set to `spec.enabled`: comments, key order, spacing and
/// line endings are kept. Returns `None` whenever that can't be done unambiguously, and the
/// caller rewrites the whole file instead.
fn set_enabled_in_place(existing: &str, spec: &PluginSpec) -> Option<String> {
    let target = toml::to_string(spec).ok()?;
    let mut on_disk: PluginSpec = toml::from_str(existing).ok()?;
    on_disk.enabled = spec.enabled;
    if toml::to_string(&on_disk).ok()? != target {
        return None;
    }
    let patched = patch_top_level_enabled(existing, spec.enabled)?;
    // Trust the text edit only if it parses back to exactly the spec being saved.
    let check: PluginSpec = toml::from_str(&patched).ok()?;
    (toml::to_string(&check).ok()? == target).then_some(patched)
}

/// Line-based edit of the top-level `enabled = true|false` key (the lines before the first
/// `[table]` header). Replaces just the value when there is exactly one such line; inserts
/// `enabled = …` after a one-line `label = …` when there is none. The result must still be
/// checked by parsing it: this doesn't understand multi-line strings.
fn patch_top_level_enabled(text: &str, enabled: bool) -> Option<String> {
    let new_value = if enabled { "true" } else { "false" };
    let mut offset = 0;
    let mut value_range: Option<(usize, usize)> = None;
    // Byte offset just past the `label = …` line, and that line's ending.
    let mut after_label: Option<(usize, &str)> = None;

    for line in text.split_inclusive('\n') {
        let line_start = offset;
        offset += line.len();
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("label") {
            if rest.trim_start_matches([' ', '\t']).starts_with('=') {
                let ending = if line.ends_with("\r\n") {
                    "\r\n"
                } else {
                    "\n"
                };
                after_label = Some((offset, ending));
            }
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("enabled") else {
            continue;
        };
        let Some(after_eq) = rest.trim_start_matches([' ', '\t']).strip_prefix('=') else {
            continue; // another key that starts with "enabled"
        };
        let value = after_eq.trim_start_matches([' ', '\t']);
        let old_len = if value.starts_with("true") {
            4
        } else if value.starts_with("false") {
            5
        } else {
            return None;
        };
        let after_value = value[old_len..].trim();
        if !(after_value.is_empty() || after_value.starts_with('#')) {
            return None;
        }
        if value_range.is_some() {
            return None; // more than one candidate: ambiguous
        }
        // `value` is a suffix of `line`, so this is its byte offset in `text`.
        let start = line_start + (line.len() - value.len());
        value_range = Some((start, start + old_len));
    }

    let mut out = String::with_capacity(text.len() + 20);
    match (value_range, after_label) {
        (Some((start, end)), _) => {
            out.push_str(&text[..start]);
            out.push_str(new_value);
            out.push_str(&text[end..]);
        }
        (None, Some((at, ending))) => {
            out.push_str(&text[..at]);
            if !text[..at].ends_with('\n') {
                out.push_str(ending); // `label` was the last line, with no newline
            }
            out.push_str("enabled = ");
            out.push_str(new_value);
            out.push_str(ending);
            out.push_str(&text[at..]);
        }
        (None, None) => return None,
    }
    Some(out)
}

/// Writes `content` to a sibling `<name>.tmp` file, flushes it to disk, then renames it over
/// `path`, so a crash or power loss leaves either the old file or the new one, never half of one.
/// The temp name does not end in `.toml`, so a leftover is never loaded as a pack.
/// (`std::fs::rename` replaces an existing file on Windows as well as Unix.)
fn write_file_atomic(path: &Path, content: &str) -> Result<()> {
    let file_name = path
        .file_name()
        .with_context(|| format!("invalid plugin path {}", path.display()))?;
    let mut tmp_name = file_name.to_os_string();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);

    let written = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut f = fs::File::create(&tmp)?;
        f.write_all(content.as_bytes())?;
        f.sync_all()
    })();
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("failed to write temp file {}", tmp.display()));
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("failed to replace plugin {}", path.display()));
    }
    Ok(())
}

/// Ordered registry of declarative contextual action plugins loaded from `%APPDATA%\vaak\plugins\*.toml`.
#[derive(Debug, Clone, Default)]
pub struct PluginRegistry {
    plugins: Vec<PluginSpec>,
    load_errors: Vec<String>,
}

/// Reads and parses one pack file, remembering where it came from.
fn load_plugin_file(path: &Path) -> Result<PluginSpec> {
    let raw = fs::read_to_string(path)
        .with_context(|| format!("failed to read plugin {}", path.display()))?;
    let mut spec: PluginSpec = toml::from_str(&raw)
        .with_context(|| format!("invalid plugin TOML in {}", path.display()))?;
    spec.source_path = Some(path.to_path_buf());
    Ok(spec)
}

impl PluginRegistry {
    pub fn from_specs(mut plugins: Vec<PluginSpec>) -> Self {
        plugins.sort_by(|a, b| a.id.cmp(&b.id));
        Self {
            plugins,
            load_errors: Vec::new(),
        }
    }

    /// Loads all `*.toml` plugins from `dir`. Missing directory returns an empty registry.
    ///
    /// A file that can't be read or parsed is skipped, so one broken pack never disables the
    /// others; its error is kept in [`load_errors`](Self::load_errors) for the caller to show
    /// or log. Only failing to list `dir` itself returns `Err`.
    pub fn load_dir(dir: &Path) -> Result<Self> {
        if !dir.exists() {
            return Ok(Self::default());
        }
        let mut plugins = Vec::new();
        let mut load_errors = Vec::new();
        for entry in fs::read_dir(dir)
            .with_context(|| format!("failed to read plugins dir {}", dir.display()))?
        {
            let path = match entry {
                Ok(entry) => entry.path(),
                Err(e) => {
                    load_errors.push(format!(
                        "failed to read an entry of plugins dir {}: {e}",
                        dir.display()
                    ));
                    continue;
                }
            };
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            match load_plugin_file(&path) {
                Ok(spec) => plugins.push(spec),
                Err(e) => load_errors.push(format!("{e:#}")),
            }
        }
        load_errors.sort();
        let mut reg = Self::from_specs(plugins);
        reg.load_errors = load_errors;
        Ok(reg)
    }

    /// One message per pack file that `load_dir` skipped because it couldn't be read or parsed
    /// (each names the file). Empty when every pack loaded.
    pub fn load_errors(&self) -> &[String] {
        &self.load_errors
    }

    pub fn plugins(&self) -> &[PluginSpec] {
        &self.plugins
    }

    /// Returns the first enabled app-specific plugin whose process/title matcher fits `ctx` (for HUD badge display).
    /// Global catch-all packs (empty processes & window_title_contains) still match intents, but don't override the app badge.
    pub fn matched_plugin(&self, ctx: &TargetContext) -> Option<&PluginSpec> {
        self.plugins.iter().find(|p| {
            p.enabled
                && (!p.matcher.processes.is_empty() || !p.matcher.window_title_contains.is_empty())
                && context_matches(&p.matcher, ctx)
        })
    }

    /// Matches a Tier-0-cleaned utterance spoken on the dictation key (Right Alt) against
    /// enabled plugins for `ctx`.
    ///
    /// The dictation key is for dictating, so a sentence must not turn into a command by
    /// accident. Only triggers of two or more words match here ("search google …", "make this
    /// formal", "pause video"). One-word triggers ("google …", "pause", "search …") begin
    /// ordinary sentences far more often than commands, in every app and every pack; they
    /// belong to the command key (`match_command`).
    ///
    /// Terminals report "not editable" to UI Automation, so `allow_in_editable` never protects
    /// them. While a terminal (or an unidentified window) is focused, actions that read the
    /// selection never match: copying there means Ctrl+C, which interrupts the running program.
    ///
    /// Triggers ignore case and punctuation (see `strip_trigger_prefix`). Only if nothing
    /// matches as said, a second pass lets the first word be a known Whisper mishearing
    /// (`FIRST_WORD_ALIASES`), so an alias never changes a match the triggers already make.
    pub fn match_intent(&self, tier0_text: &str, ctx: &TargetContext) -> Option<ExecutionPlan> {
        let trimmed = tier0_text.trim();
        if trimmed.is_empty() {
            return None;
        }
        self.match_pass(trimmed, ctx, false, false)
            .or_else(|| self.match_pass(trimmed, ctx, true, false))
    }

    /// Matches an utterance spoken on the command key (Ctrl + Right Alt).
    ///
    /// The key already says "this is a command", so the one rule that exists only because a
    /// sentence might not be one is dropped: one-word triggers ("google …", "pause") match
    /// here, in every app including terminals and unidentified windows. The rules that guard
    /// against a physical side effect stay: `allow_in_editable`, and no selection actions in
    /// terminals (the copy there is Ctrl+C, which interrupts the running program).
    pub fn match_command(&self, text: &str, ctx: &TargetContext) -> Option<ExecutionPlan> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        self.match_pass(trimmed, ctx, false, true)
            .or_else(|| self.match_pass(trimmed, ctx, true, true))
    }

    /// Whether words about to be typed by the dictation key look like a command meant for the
    /// command key: nothing matches on the dictation key, the same words would run a command
    /// on the command key (so only a one-word trigger separates the two), and the utterance
    /// is at most [`COMMAND_HINT_MAX_WORDS`] words. The daemon still types the words; it only
    /// adds a hint, so habits from before the one-word rule do not fail silently.
    ///
    /// The word limit keeps the hint off ordinary sentences that merely start with a trigger
    /// word ("Google is hiring again this quarter").
    pub fn looks_like_command_key_command(&self, text: &str, ctx: &TargetContext) -> bool {
        let trimmed = text.trim();
        let words = words_with_ends(trimmed).len();
        words > 0
            && words <= COMMAND_HINT_MAX_WORDS
            && self.match_intent(trimmed, ctx).is_none()
            && self.match_command(trimmed, ctx).is_some()
    }

    fn match_pass(
        &self,
        trimmed: &str,
        ctx: &TargetContext,
        allow_alias: bool,
        explicit_command: bool,
    ) -> Option<ExecutionPlan> {
        let terminal = may_be_terminal(ctx);

        // Every eligible (pack, action, trigger) for this window, from every pack that
        // matches it.
        let mut candidates: Vec<(&PluginSpec, &PluginAction, &str)> = Vec::new();
        for plugin in &self.plugins {
            if !plugin.enabled || !context_matches(&plugin.matcher, ctx) {
                continue;
            }
            for action in &plugin.actions {
                if ctx.focus_editable && !action.allow_in_editable {
                    continue;
                }
                if terminal
                    && action
                        .steps
                        .iter()
                        .any(|s| matches!(s, ActionStep::ReadSelection))
                {
                    continue;
                }
                for trigger in action
                    .triggers
                    .iter()
                    .map(String::as_str)
                    .filter(|t| !t.trim().is_empty())
                    // One-word triggers are for the command key only (see `match_intent`).
                    // Words are counted the way triggers are matched, so "pause-video" is
                    // two words and "pause !" is one.
                    .filter(|t| explicit_command || trigger_words(t).len() > 1)
                {
                    candidates.push((plugin, action, trigger));
                }
            }
        }

        // Rank them all together, longest trigger first (most words, then most letters). The
        // sort is stable, so equal triggers keep pack order (app packs before the `zz-`
        // global ones) and then action order.
        //
        // Ranking across packs, not inside each pack in turn, is what makes the two keys
        // agree: in Gmail, "search google rust" is the global "search google" on both keys,
        // not Gmail's shorter "search" on the command key and the global one on the
        // dictation key. It also keeps GitHub's "find file" ahead of its own "find".
        candidates.sort_by_cached_key(|(_, _, t)| {
            let words = trigger_words(t);
            let letters: usize = words.iter().map(String::len).sum();
            std::cmp::Reverse((words.len(), letters))
        });

        for (plugin, action, trigger) in candidates {
            if let Some(rest) = strip_trigger_prefix(trimmed, trigger, allow_alias) {
                let mut payload = rest.trim().to_string();
                if action.strip_trailing_punctuation {
                    payload = payload
                        .trim_end_matches(|c: char| {
                            matches!(c, '.' | ',' | '?' | '!' | ';' | ':' | '…')
                        })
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

        None
    }
}

fn context_matches(matcher: &PluginMatch, ctx: &TargetContext) -> bool {
    if !matcher.processes.is_empty() {
        let actual = crate::ports::normalize_process_name(&ctx.process_name);
        let proc_ok = matcher
            .processes
            .iter()
            .any(|p| crate::ports::normalize_process_name(p) == actual);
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

/// The longest utterance, in words, that [`PluginRegistry::looks_like_command_key_command`]
/// treats as a likely command: "pause", "google rust async", "search neovim lsp setup".
pub const COMMAND_HINT_MAX_WORDS: usize = 4;

/// Characters that separate the words of a spoken command. Whisper scatters punctuation between
/// them ("Insert, To Do, Test the Card.") and writes "to-do" for "to do", so all of these count
/// as spaces when matching a trigger. Apostrophes stay inside words: "google's" is not "google".
fn is_word_separator(c: char) -> bool {
    c.is_whitespace() || matches!(c, ',' | '.' | ':' | ';' | '!' | '?' | '-' | '–' | '—' | '…')
}

/// The words of `text`, each with the byte offset just past its end in `text`.
fn words_with_ends(text: &str) -> Vec<(&str, usize)> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, c) in text.char_indices() {
        if is_word_separator(c) {
            if let Some(s) = start.take() {
                out.push((&text[s..i], i));
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        out.push((&text[s..], text.len()));
    }
    out
}

/// A trigger's words, lowercased: `"Insert To-Do"` → `["insert", "to", "do"]`.
fn trigger_words(trigger: &str) -> Vec<String> {
    words_with_ends(trigger)
        .into_iter()
        .map(|(w, _)| w.to_lowercase())
        .collect()
}

/// Matches `trigger` against the first words of `input`, ignoring case and the punctuation in
/// [`is_word_separator`], whole words only ("googled" never matches "google"). Returns the rest
/// of the original `input` after the trigger, with leading separators trimmed and its own
/// capitalization kept: `("Insert, To Do, Test the Card.", "insert to-do")` → `"Test the Card."`.
///
/// With `allow_alias`, the first word of a trigger of two or more words may also be heard as one
/// of its [`FIRST_WORD_ALIASES`], but then the utterance must be the whole trigger: "Made this
/// concise." matches "make this concise"; "Made this concise for the client." does not.
fn strip_trigger_prefix<'a>(input: &'a str, trigger: &str, allow_alias: bool) -> Option<&'a str> {
    let trig = trigger_words(trigger);
    if trig.is_empty() {
        return None; // a trigger of only punctuation would match everything
    }
    let said = words_with_ends(input);
    if said.len() < trig.len() {
        return None;
    }
    let mut via_alias = false;
    for (i, (t, (w, _))) in trig.iter().zip(&said).enumerate() {
        let w = w.to_lowercase();
        if w == *t {
            continue;
        }
        if allow_alias && i == 0 && trig.len() >= 2 && first_word_alias(&w) == Some(t.as_str()) {
            via_alias = true;
            continue;
        }
        return None;
    }
    let end = said[trig.len() - 1].1;
    let rest = input[end..].trim_start_matches(is_word_separator);
    if via_alias && !rest.is_empty() {
        return None;
    }
    Some(rest)
}

/// Words Whisper writes for the first word of a spoken command, as `(heard, meant)`. Kept short
/// and explicit on purpose (no fuzzy matching); see `strip_trigger_prefix` for where they apply.
const FIRST_WORD_ALIASES: &[(&str, &str)] = &[
    // daemon.log: "Made this concise." for "make this concise".
    ("made", "make"),
    // Same sound as "made", the other spelling Whisper picks for it.
    ("maid", "make"),
    // daemon.log: "Fixed grammar." for "fix grammar". Packs installed before the
    // "fixed grammar" trigger was added lack it, and this also covers "fixed spelling".
    ("fixed", "fix"),
    // Whisper writes British spelling for some speakers: "Summarise this."
    ("summarise", "summarize"),
];

/// The word a trigger uses for `heard`, if `heard` is a known mishearing of it.
fn first_word_alias(heard: &str) -> Option<&'static str> {
    FIRST_WORD_ALIASES
        .iter()
        .find(|(h, _)| *h == heard)
        .map(|(_, meant)| *meant)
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
            pid: 0,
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
            .match_command("Search, Neovim LSP setup?!", &yt_ctx(false))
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
        assert!(reg.match_command("search.", &yt_ctx(false)).is_none());
        assert!(reg.match_intent("search for.", &yt_ctx(false)).is_none());
    }

    #[test]
    fn ignores_non_matching_window_or_process() {
        let reg = yt_registry();
        let mut ctx = yt_ctx(false);
        ctx.window_title = "GitHub - Google Chrome".into();
        assert!(reg.match_command("search rust", &ctx).is_none());

        let mut ctx2 = yt_ctx(false);
        ctx2.process_name = "notepad.exe".into();
        assert!(reg.match_command("search rust", &ctx2).is_none());
    }

    #[test]
    fn mutating_safety_hard_blocks_auto_submit_unless_explicitly_allowed() {
        let mut spec: PluginSpec = toml::from_str(YOUTUBE_TOML).unwrap();
        spec.actions[0].safety = ActionSafety::Mutating;
        spec.actions[0].auto_submit = true;
        spec.actions[0].allow_mutating_auto_submit = false;
        let reg = PluginRegistry::from_specs(vec![spec.clone()]);
        let plan = reg.match_command("search test", &yt_ctx(false)).unwrap();
        assert!(!plan.effective_auto_submit);

        spec.actions[0].allow_mutating_auto_submit = true;
        let reg2 = PluginRegistry::from_specs(vec![spec]);
        let plan2 = reg2.match_command("search test", &yt_ctx(false)).unwrap();
        assert!(plan2.effective_auto_submit);
    }

    #[test]
    fn expands_url_and_paste_templates_safely() {
        let url = expand_url_template(
            "https://www.youtube.com/results?search_query={{query}}",
            "rust & tokio async",
        )
        .expect("https url");
        assert_eq!(
            url,
            "https://www.youtube.com/results?search_query=rust%20%26%20tokio%20async"
        );
        assert!(expand_url_template("javascript:alert(1)", "x").is_none());

        let expanded = expand_paste_template(
            "TODO({{date}}): {{payload}} [ref: {{clipboard}}]",
            "fix pipe retry",
            "https://example.com",
        );
        assert!(expanded.starts_with("TODO(20"));
        assert!(expanded.ends_with(": fix pipe retry [ref: https://example.com]"));
    }

    #[test]
    fn all_bundled_default_plugins_parse_and_global_runs_after_app_packs() {
        let specs: Vec<PluginSpec> = DEFAULT_PLUGINS
            .iter()
            .map(|(name, raw)| toml::from_str(raw).unwrap_or_else(|e| panic!("invalid {name}: {e}")))
            .collect();
        let reg = PluginRegistry::from_specs(specs);
        assert_eq!(reg.plugins().len(), DEFAULT_PLUGINS.len());

        // App-specific YouTube wins when on YouTube
        let yt = reg.match_command("search rust", &yt_ctx(false)).unwrap();
        assert_eq!(yt.plugin_id, "youtube");
        let yt = reg.match_intent("search for rust", &yt_ctx(false)).unwrap();
        assert_eq!(yt.plugin_id, "youtube");

        // Global launcher works from any app (e.g. Notepad)
        let mut notepad = yt_ctx(false);
        notepad.process_name = "notepad.exe".into();
        notepad.window_title = "Untitled - Notepad".into();
        let g = reg.match_intent("search youtube rust async", &notepad).unwrap();
        assert_eq!(g.plugin_id, "zz-global");
        assert_eq!(g.action_id, "open_youtube");
        assert!(g.is_foreground_independent());
        // Global pack does not hijack the pill badge
        assert!(reg.matched_plugin(&notepad).is_none());

        // Selection editing matches even when focus_editable = true
        let mut editable = yt_ctx(true);
        editable.process_name = "notepad.exe".into();
        editable.window_title = "Notes - Notepad".into();
        let edit = reg
            .match_intent("rewrite this concisely", &editable)
            .expect("should match zz-edit rewrite");
        assert_eq!(edit.plugin_id, "zz-edit");
        assert_eq!(edit.action_id, "rewrite");
        assert!(edit.needs_selection());
        assert_eq!(
            edit.llm_transform_step().map(|(_, o)| o),
            Some(TransformOutput::Replace)
        );
    }

    fn default_registry() -> PluginRegistry {
        PluginRegistry::from_specs(
            DEFAULT_PLUGINS
                .iter()
                .map(|(name, raw)| {
                    toml::from_str(raw).unwrap_or_else(|e| panic!("invalid {name}: {e}"))
                })
                .collect(),
        )
    }

    fn terminal_ctx() -> TargetContext {
        TargetContext {
            kind: TargetKind::TerminalWsl,
            process_name: "rex.exe".into(),
            window_title: "wsl /home/dev/projects/vaak - Rex".into(),
            wsl: None,
            // UI Automation reports terminals as not editable (227 of 230 terminal dictations in the log).
            focus_editable: false,
            hwnd: 42,
            pid: 0,
        }
    }

    fn notepad_ctx(focus_editable: bool) -> TargetContext {
        TargetContext {
            kind: TargetKind::WindowsNative,
            process_name: "notepad.exe".into(),
            window_title: "Notes - Notepad".into(),
            wsl: None,
            focus_editable,
            hwnd: 7,
            pid: 0,
        }
    }

    #[test]
    fn selection_actions_never_match_in_terminals() {
        let reg = default_registry();
        // "Make this concise." in tmux sent Ctrl+C into the pane (daemon.log).
        for said in ["Make this concise.", "Explain this.", "Fix grammar.", "rewrite this as bullets"] {
            assert!(
                reg.match_intent(said, &terminal_ctx()).is_none(),
                "{said:?} matched a selection action in a terminal"
            );
            let plan = reg
                .match_intent(said, &notepad_ctx(true))
                .unwrap_or_else(|| panic!("{said:?} should still edit in Notepad"));
            assert_eq!(plan.plugin_id, "zz-edit");
        }

        // An unidentified window (e.g. an elevated terminal) is treated the same way.
        let mut unknown = terminal_ctx();
        unknown.kind = TargetKind::Unknown;
        unknown.process_name.clear();
        assert!(reg.match_intent("Make this concise.", &unknown).is_none());
    }

    #[test]
    fn the_dictation_key_ignores_one_word_triggers_everywhere() {
        let reg = default_registry();
        let term = terminal_ctx();
        // This sentence opened a Google search from tmux (daemon.log).
        assert!(reg
            .match_intent("Google software factory is right now in production.", &term)
            .is_none());
        assert!(reg.match_intent("YouTube Pause.", &term).is_none());
        assert!(reg.match_intent("Perplexity is down again", &term).is_none());

        // The same holds outside terminals, for global packs...
        let notepad = notepad_ctx(false);
        for said in [
            "Google is hiring again.",
            "google rust async",
            "YouTube has too many ads.",
            "Perplexity is down again",
        ] {
            assert!(reg.match_intent(said, &notepad).is_none(), "{said:?} in Notepad");
        }
        // ...and for app packs in their own app.
        let yt = yt_ctx(false);
        for said in [
            "Pause.",
            "Play it again later.",
            "Mute",
            "Search rust async",
            "Find me a good tutorial.",
            "Captions are wrong here.",
        ] {
            assert!(reg.match_intent(said, &yt).is_none(), "{said:?} on YouTube");
        }
        // Selection editing: "rewrite" and "proofread" alone are one word.
        for said in ["Rewrite.", "Proofread."] {
            assert!(reg.match_intent(said, &notepad_ctx(true)).is_none(), "{said:?}");
        }

        // Multi-word forms still work on the dictation key, in a terminal...
        let g = reg
            .match_intent("search google rust async", &term)
            .expect("search google in a terminal");
        assert_eq!((g.action_id.as_str(), g.payload.as_str()), ("open_google", "rust async"));
        let m = reg.match_intent("pause music", &term).expect("pause music in a terminal");
        assert_eq!(m.action_id, "media_play_pause");
        let t = reg
            .match_intent("insert todo fix pipe retry", &term)
            .expect("insert todo in a terminal");
        assert_eq!((t.action_id.as_str(), t.payload.as_str()), ("snippet_todo", "fix pipe retry"));
        // ...and elsewhere.
        let g2 = reg
            .match_intent("Search Google, rust async.", &notepad)
            .expect("search google in Notepad");
        assert_eq!(g2.action_id, "open_google");
        let p = reg.match_intent("Pause video.", &yt).expect("pause video on YouTube");
        assert_eq!((p.plugin_id.as_str(), p.action_id.as_str()), ("youtube", "play_pause"));
        let e = reg
            .match_intent("Rewrite this.", &notepad_ctx(true))
            .expect("rewrite this in Notepad");
        assert_eq!(e.action_id, "rewrite");
    }

    #[test]
    fn dictation_key_counts_trigger_words_the_way_they_are_matched() {
        let spec: PluginSpec = toml::from_str(
            r#"
id = "odd-triggers"
label = "Odd triggers"
[[actions]]
id = "hyphenated"
label = "Hyphenated"
triggers = ["pause-video"]
require_payload = false
allow_in_editable = true
steps = [{ kind = "send_keys", keys = "k" }]

[[actions]]
id = "padded"
label = "Padded"
triggers = ["stop !", "halt ,"]
require_payload = false
allow_in_editable = true
steps = [{ kind = "send_keys", keys = "s" }]
"#,
        )
        .expect("valid spec");
        let reg = PluginRegistry::from_specs(vec![spec]);
        let notepad = notepad_ctx(true);
        // A hyphen separates words, so this is a two-word trigger.
        let plan = reg.match_intent("Pause video.", &notepad).expect("pause-video");
        assert_eq!(plan.action_id, "hyphenated");
        // Punctuation is not a word: these are one-word triggers and need the command key.
        assert!(reg.match_intent("Stop the build.", &notepad).is_none());
        assert!(reg.match_intent("Halt.", &notepad).is_none());
        assert_eq!(
            reg.match_command("Stop.", &notepad).expect("stop on the command key").action_id,
            "padded"
        );
    }

    fn app_ctx(process: &str, title: &str) -> TargetContext {
        TargetContext {
            kind: TargetKind::WindowsNative,
            process_name: process.into(),
            window_title: title.into(),
            ..Default::default()
        }
    }

    #[test]
    fn the_longest_trigger_wins_across_packs_on_both_keys() {
        let reg = default_registry();
        // "search google …" names Google, whichever app is in front and whichever key is
        // held. Before, the command key gave the app pack's one-word "search" instead.
        for ctx in [
            app_ctx("chrome.exe", "Inbox (3) - Gmail - Google Chrome"),
            app_ctx("chrome.exe", "amlan-pattnayak/vaak - GitHub - Google Chrome"),
            yt_ctx(false),
            app_ctx("slack.exe", "general - Slack"),
            notepad_ctx(false),
        ] {
            let title = ctx.window_title.clone();
            let dictated = reg
                .match_intent("Search Google rust async.", &ctx)
                .unwrap_or_else(|| panic!("dictation key in {title:?}"));
            let commanded = reg
                .match_command("Search Google rust async.", &ctx)
                .unwrap_or_else(|| panic!("command key in {title:?}"));
            for plan in [&dictated, &commanded] {
                assert_eq!(
                    (plan.plugin_id.as_str(), plan.action_id.as_str(), plan.payload.as_str()),
                    ("zz-global", "open_google", "rust async"),
                    "{title:?}"
                );
            }
        }

        // "search youtube …" on YouTube is the global launcher on both keys too.
        for plan in [
            reg.match_intent("search youtube lofi", &yt_ctx(false)),
            reg.match_command("search youtube lofi", &yt_ctx(false)),
        ] {
            let plan = plan.expect("search youtube on YouTube");
            assert_eq!((plan.action_id.as_str(), plan.payload.as_str()), ("open_youtube", "lofi"));
        }

        // The app pack still wins when its trigger is the longer or the only match.
        let gmail = app_ctx("chrome.exe", "Inbox (3) - Gmail - Google Chrome");
        let mail = reg
            .match_command("search mail invoices from March", &gmail)
            .expect("search mail in Gmail");
        assert_eq!((mail.plugin_id.as_str(), mail.action_id.as_str()), ("gmail", "search_mail"));
        let plain = reg
            .match_command("search invoices from March", &gmail)
            .expect("search in Gmail");
        assert_eq!((plain.plugin_id.as_str(), plain.payload.as_str()), ("gmail", "invoices from March"));
        let yt = reg.match_command("search rust", &yt_ctx(false)).expect("search on YouTube");
        assert_eq!(yt.plugin_id, "youtube");
    }

    #[test]
    fn every_built_in_action_has_a_trigger_for_the_dictation_key() {
        // The dictation key only matches triggers of two or more words, so an action whose
        // every trigger is one word would be reachable from the command key alone.
        for (name, raw) in DEFAULT_PLUGINS {
            let spec: PluginSpec = toml::from_str(raw).expect("valid default pack");
            for action in &spec.actions {
                assert!(
                    action.triggers.iter().any(|t| trigger_words(t).len() > 1),
                    "{name}: action {:?} has only one-word triggers",
                    action.id
                );
            }
        }

        let reg = default_registry();
        let gmail = app_ctx("chrome.exe", "Inbox (3) - Gmail - Google Chrome");
        let reply = reg
            .match_intent("Reply with thanks, got it.", &gmail)
            .expect("reply with in Gmail");
        assert_eq!((reply.action_id.as_str(), reply.payload.as_str()), ("reply", "thanks, got it"));
        let spotify = app_ctx("Spotify.exe", "Spotify Premium");
        let pause = reg.match_intent("Pause song.", &spotify).expect("pause song in Spotify");
        assert_eq!((pause.plugin_id.as_str(), pause.action_id.as_str()), ("spotify", "play_pause"));
    }

    #[test]
    fn short_one_word_commands_on_the_dictation_key_get_a_hint() {
        let reg = default_registry();
        let yt = yt_ctx(false);
        let notepad = notepad_ctx(false);
        // Typed by the dictation key, but they would run on the command key.
        for (said, ctx) in [
            ("Pause.", &yt),
            ("Search rust async", &yt),
            ("Google rust async.", &notepad),
            ("youtube lofi beats", &notepad),
        ] {
            assert!(reg.match_intent(said, ctx).is_none(), "{said:?} should be typed");
            assert!(reg.looks_like_command_key_command(said, ctx), "{said:?} should get the hint");
        }

        // No hint: it already runs on the dictation key.
        assert!(!reg.looks_like_command_key_command("pause video", &yt));
        assert!(!reg.looks_like_command_key_command("search google rust", &notepad));
        // No hint: nothing would run on the command key either.
        assert!(!reg.looks_like_command_key_command("hello there", &notepad));
        assert!(!reg.looks_like_command_key_command("Pause.", &notepad));
        assert!(!reg.looks_like_command_key_command("", &notepad));
        assert!(!reg.looks_like_command_key_command("...", &notepad));
        // No hint: the command would stand down inside a text box anyway.
        assert!(!reg.looks_like_command_key_command("Pause.", &yt_ctx(true)));
        // No hint: too long to be a likely command, however it starts.
        assert!(!reg.looks_like_command_key_command(
            "Google is hiring again this quarter.",
            &notepad
        ));
        assert!(reg.looks_like_command_key_command("Google is hiring again", &notepad));
    }

    #[test]
    fn equal_triggers_keep_pack_order() {
        let pack = |id: &str| -> PluginSpec {
            toml::from_str(&format!(
                r#"
id = "{id}"
label = "{id}"
[[actions]]
id = "note"
label = "Note"
triggers = ["take note"]
require_payload = true
allow_in_editable = true
steps = [{{ kind = "paste_payload" }}]
"#
            ))
            .expect("valid spec")
        };
        // Loaded out of order; the registry sorts packs by id.
        let reg = PluginRegistry::from_specs(vec![pack("zz-late"), pack("early")]);
        let plan = reg
            .match_intent("take note buy milk", &notepad_ctx(true))
            .expect("take note");
        assert_eq!(plan.plugin_id, "early");
    }

    #[test]
    fn the_command_key_matches_one_word_triggers() {
        let reg = default_registry();
        let g = reg
            .match_command("google rust async", &notepad_ctx(false))
            .expect("google in Notepad");
        assert_eq!((g.action_id.as_str(), g.payload.as_str()), ("open_google", "rust async"));
        let p = reg.match_command("Pause.", &yt_ctx(false)).expect("pause on YouTube");
        assert_eq!((p.plugin_id.as_str(), p.action_id.as_str()), ("youtube", "play_pause"));
        let s = reg
            .match_command("Search rust async", &yt_ctx(false))
            .expect("search on YouTube");
        assert_eq!((s.plugin_id.as_str(), s.payload.as_str()), ("youtube", "rust async"));
        // Multi-word triggers work on the command key too.
        let e = reg
            .match_command("Make this formal.", &notepad_ctx(true))
            .expect("make this formal");
        assert_eq!(e.action_id, "make_formal");
    }

    #[test]
    fn command_key_allows_global_one_word_triggers_in_terminals() {
        let reg = default_registry();
        let term = terminal_ctx();
        assert!(reg.match_intent("google rust async", &term).is_none());
        let g = reg
            .match_command("Google rust async.", &term)
            .expect("google on the command key in a terminal");
        assert_eq!((g.action_id.as_str(), g.payload.as_str()), ("open_google", "rust async"));

        let mut unknown = terminal_ctx();
        unknown.kind = TargetKind::Unknown;
        unknown.process_name.clear();
        let y = reg
            .match_command("youtube lofi", &unknown)
            .expect("youtube on the command key in an unidentified window");
        assert_eq!(y.action_id, "open_youtube");

        // Words that are not a command match nothing, so the daemon can refuse to type them.
        assert!(reg.match_command("this is just a sentence", &term).is_none());
        assert!(reg.match_command("   ", &term).is_none());
    }

    #[test]
    fn command_key_keeps_the_guards_against_side_effects() {
        let reg = default_registry();
        // Selection actions still never run in a terminal: the copy would be Ctrl+C.
        for said in ["Make this concise.", "Explain this.", "Fix grammar."] {
            assert!(
                reg.match_command(said, &terminal_ctx()).is_none(),
                "{said:?} matched a selection action in a terminal on the command key"
            );
        }
        assert_eq!(
            reg.match_command("Make this concise.", &notepad_ctx(true))
                .expect("edit in Notepad")
                .plugin_id,
            "zz-edit"
        );

        // `allow_in_editable = false` still stands down inside a text box.
        let yt = yt_registry();
        assert!(yt.match_command("pause", &yt_ctx(true)).is_none());
        assert_eq!(
            yt.match_command("pause", &yt_ctx(false)).expect("pause on YouTube").action_id,
            "play_pause"
        );
    }

    #[test]
    fn app_specific_one_word_triggers_need_the_command_key() {
        let spec: PluginSpec = toml::from_str(
            r#"
id = "rex-tools"
label = "Rex tools"
[match]
processes = ["rex.exe"]
[[actions]]
id = "clear"
label = "Clear"
triggers = ["clear"]
safety = "read_only"
require_payload = false
steps = [{ kind = "send_keys", keys = "Ctrl+L" }]
"#,
        )
        .expect("valid spec");
        let reg = PluginRegistry::from_specs(vec![spec]);
        // Dictating "clear" must not send Ctrl+L, even though the pack is for this app.
        assert!(reg.match_intent("clear", &terminal_ctx()).is_none());
        assert!(reg.match_intent("Clear the cache first.", &terminal_ctx()).is_none());
        let plan = reg
            .match_command("clear", &terminal_ctx())
            .expect("an app-specific one-word trigger on the command key");
        assert_eq!(plan.action_id, "clear");
    }

    #[test]
    fn triggers_ignore_whisper_punctuation_and_case() {
        let reg = default_registry();
        // daemon.log: "Insert, To Do, Test the Card." was pasted as text.
        for ctx in [notepad_ctx(true), notepad_ctx(false), terminal_ctx()] {
            let plan = reg
                .match_intent("Insert, To Do, Test the Card.", &ctx)
                .expect("insert to do with commas");
            assert_eq!(plan.action_id, "snippet_todo");
            // The payload keeps its own capitalization.
            assert_eq!(plan.payload, "Test the Card");
        }
        // daemon.log: this one already matched; it still does.
        let plan = reg
            .match_intent("Insert to-do, tests.", &notepad_ctx(true))
            .expect("insert to-do");
        assert_eq!((plan.action_id.as_str(), plan.payload.as_str()), ("snippet_todo", "tests"));

        for said in [
            "insert to do: call Ravi",
            "INSERT TO-DO — call Ravi!",
            "Add; to do... call Ravi?",
            "Insert to-do; call Ravi.",
            "Insert to do… call Ravi…",
        ] {
            let plan = reg
                .match_intent(said, &notepad_ctx(true))
                .unwrap_or_else(|| panic!("{said:?} should insert a todo"));
            assert_eq!(plan.payload, "call Ravi", "{said:?}");
        }

        // Hyphens and punctuation inside the payload are the user's and stay.
        let plan = reg
            .match_intent("Insert todo, re-check the e-mail: v2.1 is out.", &notepad_ctx(true))
            .expect("insert todo");
        assert_eq!(plan.payload, "re-check the e-mail: v2.1 is out");

        // Multi-byte text right after the trigger is sliced on a char boundary.
        let plan = reg
            .match_intent("Insert to do—café menu für Jürgen.", &notepad_ctx(true))
            .expect("insert to do before non-ASCII text");
        assert_eq!(plan.payload, "café menu für Jürgen");

        // Global launchers and selection editing get the same tolerance.
        let g = reg
            .match_command("Google, Rust Async.", &notepad_ctx(false))
            .expect("google with a comma");
        assert_eq!((g.action_id.as_str(), g.payload.as_str()), ("open_google", "Rust Async"));
        let e = reg
            .match_intent("Make this, concise!", &notepad_ctx(true))
            .expect("make this concise with a comma");
        assert_eq!(e.action_id, "make_concise");
        let e = reg
            .match_intent("Make this concise…", &notepad_ctx(true))
            .expect("make this concise with an ellipsis");
        assert_eq!(e.action_id, "make_concise");
        let d = reg
            .match_intent("Docs.rs serde", &notepad_ctx(false))
            .expect("docs.rs");
        assert_eq!((d.action_id.as_str(), d.payload.as_str()), ("open_docs_rs", "serde"));
    }

    #[test]
    fn punctuation_tolerant_triggers_still_match_whole_words_only() {
        let reg = default_registry();
        let notepad = notepad_ctx(false);
        for said in [
            "insert told you so",
            "Insert to dolphins in the tank.",
            "Insert todos later.",
            "Made this decision yesterday.",
            "Googled it yesterday.",
            "Google's stock fell.",
            "Fixing grammar is hard.",
            "...",
            "",
            "-",
        ] {
            assert!(
                reg.match_intent(said, &notepad).is_none(),
                "{said:?} should be ordinary dictation"
            );
        }
        // One-word triggers stay off the dictation key with punctuation around them.
        assert!(reg.match_intent("Google, rust async.", &terminal_ctx()).is_none());
        assert!(reg.match_intent("YouTube: lofi beats", &notepad).is_none());

        // Longest trigger still wins: "search for" over "search".
        let yt = yt_registry();
        let plan = yt
            .match_intent("Search, for: rust async", &yt_ctx(false))
            .expect("search for");
        assert_eq!(plan.payload, "rust async");
    }

    #[test]
    fn known_whisper_mishearings_of_the_first_word_still_trigger() {
        let reg = default_registry();
        let notepad = notepad_ctx(true);
        // daemon.log: "Made this concise." was pasted as text. No pack lists "made".
        let plan = reg
            .match_intent("Made this concise.", &notepad)
            .expect("made this concise");
        assert_eq!((plan.action_id.as_str(), plan.payload.as_str()), ("make_concise", ""));
        for (said, action) in [
            ("Maid this formal.", "make_formal"),
            ("made this more formal", "make_formal"),
            ("Made this shorter!", "make_concise"),
            ("Fixed spelling.", "fix_grammar"),
            ("Summarise this.", "explain"),
        ] {
            let plan = reg
                .match_intent(said, &notepad)
                .unwrap_or_else(|| panic!("{said:?} should match {action}"));
            assert_eq!(plan.action_id, action, "{said:?}");
        }

        // Still never in a terminal: these read the selection.
        assert!(reg.match_intent("Made this concise.", &terminal_ctx()).is_none());

        // A pack without the "fixed grammar" variant (installed before it was added) still works.
        let mut old_edit = toml::from_str::<PluginSpec>(include_str!(
            "../../../defaults/plugins/zz-edit.toml"
        ))
        .expect("valid zz-edit.toml");
        for action in &mut old_edit.actions {
            action.triggers.retain(|t| t != "fixed grammar");
        }
        let old_reg = PluginRegistry::from_specs(vec![old_edit]);
        let plan = old_reg
            .match_intent("Fixed grammar.", &notepad)
            .expect("fixed grammar through the alias");
        assert_eq!(plan.action_id, "fix_grammar");
    }

    #[test]
    fn mishearing_aliases_never_turn_ordinary_sentences_into_commands() {
        let reg = default_registry();
        let notepad = notepad_ctx(false);
        for said in [
            // The rest of the trigger must match too.
            "Made this decision yesterday.",
            "Made the call.",
            "Fixed the bug in the parser.",
            // An alias only matches the whole utterance, never a trigger plus more words.
            "Made this concise for the client.",
            "Fixed spelling in the README.",
            "Summarise this paragraph for me.",
        ] {
            assert!(
                reg.match_intent(said, &notepad).is_none(),
                "{said:?} should be ordinary dictation"
            );
        }

        // One-word triggers never take an alias, and an alias is never a trigger on its own.
        let spec: PluginSpec = toml::from_str(
            r#"
id = "words"
label = "Words"
[[actions]]
id = "make"
label = "Make"
triggers = ["make", "fix"]
require_payload = false
allow_in_editable = true
steps = [{ kind = "paste_payload" }]
"#,
        )
        .expect("valid spec");
        let one_word = PluginRegistry::from_specs(vec![spec]);
        for said in ["Made.", "made a sandwich", "Fixed.", "Maid"] {
            assert!(one_word.match_command(said, &notepad).is_none(), "{said:?}");
        }
        assert!(one_word.match_command("Make.", &notepad).is_some());
    }

    #[test]
    fn a_literal_trigger_always_beats_an_alias() {
        let spec: PluginSpec = toml::from_str(
            r#"
id = "notes"
label = "Notes"
[[actions]]
id = "make_notes"
label = "Make notes"
triggers = ["make notes"]
require_payload = false
allow_in_editable = true
steps = [{ kind = "paste_payload" }]

[[actions]]
id = "made_notes"
label = "Made notes"
triggers = ["made notes"]
require_payload = false
allow_in_editable = true
steps = [{ kind = "paste_payload" }]
"#,
        )
        .expect("valid spec");
        let reg = PluginRegistry::from_specs(vec![spec]);
        let plan = reg.match_intent("Made notes.", &notepad_ctx(true)).expect("made notes");
        assert_eq!(plan.action_id, "made_notes");
        let plan = reg.match_intent("Make notes.", &notepad_ctx(true)).expect("make notes");
        assert_eq!(plan.action_id, "make_notes");
    }

    #[test]
    fn a_trigger_made_only_of_punctuation_never_matches() {
        let spec: PluginSpec = toml::from_str(
            r#"
id = "odd"
label = "Odd"
[[actions]]
id = "dash"
label = "Dash"
triggers = ["-", " , "]
require_payload = false
allow_in_editable = true
steps = [{ kind = "paste_payload" }]
"#,
        )
        .expect("valid spec");
        let reg = PluginRegistry::from_specs(vec![spec]);
        assert!(reg.match_intent("hello there", &notepad_ctx(true)).is_none());
        assert!(reg.match_intent("- hello", &notepad_ctx(true)).is_none());
    }

    /// A fresh, empty temp dir unique to this process and test; removed again when dropped.
    struct TestDir(std::path::PathBuf);

    impl TestDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("vaak_plugins_test_{}_{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("create test dir");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn file_names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .expect("read test dir")
            .map(|e| e.expect("dir entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn save_plugin_replaces_the_file_and_leaves_no_temp_file() {
        let dir = TestDir::new("atomic_save");
        let mut spec: PluginSpec = toml::from_str(YOUTUBE_TOML).expect("valid youtube.toml");
        save_plugin(dir.path(), &spec).expect("first save");
        spec.label = "YouTube (edited)".into();
        save_plugin(dir.path(), &spec).expect("save over an existing file");
        assert_eq!(file_names(dir.path()), vec!["youtube.toml".to_string()]);

        let reg = PluginRegistry::load_dir(dir.path()).expect("load");
        assert_eq!(reg.plugins().len(), 1);
        assert_eq!(reg.plugins()[0].label, "YouTube (edited)");

        // A temp file left by an interrupted save is never loaded as a pack.
        fs::write(dir.path().join("youtube.toml.tmp"), "id = \"youtube\"\nlabel = \"half")
            .expect("write leftover temp file");
        let reg = PluginRegistry::load_dir(dir.path()).expect("load with leftover");
        assert_eq!(reg.plugins().len(), 1);
        assert_eq!(reg.plugins()[0].label, "YouTube (edited)");
    }

    #[test]
    fn saving_a_pack_writes_back_to_the_file_it_was_loaded_from() {
        let dir = TestDir::new("source_path");
        // The file name differs from the pack id.
        fs::write(dir.path().join("my-tube.toml"), YOUTUBE_TOML).expect("write pack");

        let reg = PluginRegistry::load_dir(dir.path()).expect("load");
        let mut spec = reg.plugins()[0].clone();
        assert_eq!(spec.id, "youtube");
        assert_eq!(spec.source_path.as_deref(), Some(dir.path().join("my-tube.toml").as_path()));
        spec.enabled = false;
        save_plugin(dir.path(), &spec).expect("save");

        // No duplicate youtube.toml; the original file holds the change.
        assert_eq!(file_names(dir.path()), vec!["my-tube.toml".to_string()]);
        let reg = PluginRegistry::load_dir(dir.path()).expect("reload");
        assert_eq!(reg.plugins().len(), 1);
        assert!(!reg.plugins()[0].enabled);

        // The source path never leaks into the TOML (or the JSON sent to Settings).
        let raw = fs::read_to_string(dir.path().join("my-tube.toml")).expect("read back");
        assert!(!raw.contains("source_path"));
        assert!(!serde_json::to_string(&reg.plugins()[0]).unwrap().contains("source_path"));

        // A brand-new pack (no source file) still goes to <id>.toml.
        let mut fresh: PluginSpec = toml::from_str(YOUTUBE_TOML).expect("valid youtube.toml");
        fresh.id = "fresh".into();
        assert!(fresh.source_path.is_none());
        save_plugin(dir.path(), &fresh).expect("save new pack");
        assert_eq!(
            file_names(dir.path()),
            vec!["fresh.toml".to_string(), "my-tube.toml".to_string()]
        );
    }

    #[test]
    fn a_broken_pack_is_skipped_and_reported_without_disabling_the_others() {
        let dir = TestDir::new("broken_pack");
        fs::write(dir.path().join("youtube.toml"), YOUTUBE_TOML).expect("write youtube");
        // Not valid TOML.
        fs::write(dir.path().join("broken.toml"), "id = \"broken\"\nlabel = [unclosed\n")
            .expect("write broken");
        // Valid TOML, but missing the required `label`.
        fs::write(dir.path().join("no-label.toml"), "id = \"no-label\"\n").expect("write no-label");
        // Not UTF-8.
        fs::write(dir.path().join("binary.toml"), [0xffu8, 0xfe, 0x00]).expect("write binary");

        let reg = PluginRegistry::load_dir(dir.path()).expect("a broken pack is not a load failure");
        let ids: Vec<&str> = reg.plugins().iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["youtube"]);
        assert_eq!(reg.load_errors().len(), 3, "{:?}", reg.load_errors());
        for name in ["broken.toml", "no-label.toml", "binary.toml"] {
            assert!(
                reg.load_errors().iter().any(|e| e.contains(name)),
                "no error names {name}: {:?}",
                reg.load_errors()
            );
        }
        // The good pack still works.
        assert!(reg.match_command("search rust", &yt_ctx(false)).is_some());

        // Fixing the files clears the errors.
        for name in ["broken.toml", "no-label.toml", "binary.toml"] {
            fs::remove_file(dir.path().join(name)).expect("remove bad pack");
        }
        let reg = PluginRegistry::load_dir(dir.path()).expect("reload");
        assert!(reg.load_errors().is_empty());
        assert_eq!(reg.plugins().len(), 1);

        // A missing directory is still an empty registry with no errors.
        let missing = PluginRegistry::load_dir(&dir.path().join("missing")).expect("missing dir");
        assert!(missing.plugins().is_empty() && missing.load_errors().is_empty());
    }

    /// Loads the only pack in `dir`, flips `enabled` the way Settings does, and saves it.
    fn toggle_only_pack(dir: &Path, enabled: bool) {
        let reg = PluginRegistry::load_dir(dir).expect("load");
        assert!(reg.load_errors().is_empty(), "{:?}", reg.load_errors());
        let mut spec = reg.plugins()[0].clone();
        spec.enabled = enabled;
        save_plugin(dir, &spec).expect("save");
    }

    #[test]
    fn toggling_a_pack_keeps_comments_layout_and_line_endings() {
        let dir = TestDir::new("toggle_in_place");
        let original = [
            "# My notes pack — keep this comment",
            "id = \"notes\"",
            "label   = \"Notes\"",
            "enabled=true   # flipped from Settings",
            "",
            "[match]",
            "processes = [\"notepad.exe\"]  # just Notepad",
            "",
            "[[actions]]",
            "id = \"todo\"",
            "label = \"Todo\"",
            "enabled = true",
            "triggers = [\"todo\"]",
            "# Paste what was said",
            "steps = [{ kind = \"paste_payload\" }]",
            "",
        ]
        .join("\r\n");
        let path = dir.path().join("notes.toml");
        fs::write(&path, &original).expect("write pack");

        toggle_only_pack(dir.path(), false);
        let expected = original.replacen("enabled=true   #", "enabled=false   #", 1);
        assert_eq!(fs::read_to_string(&path).expect("read back"), expected);
        assert!(!PluginRegistry::load_dir(dir.path()).expect("reload").plugins()[0].enabled);

        toggle_only_pack(dir.path(), true);
        assert_eq!(fs::read_to_string(&path).expect("read back"), original);

        // A bundled pack changes by exactly one value, too.
        fs::remove_file(&path).expect("remove notes");
        let yt_path = dir.path().join("youtube.toml");
        fs::write(&yt_path, YOUTUBE_TOML).expect("write youtube");
        toggle_only_pack(dir.path(), false);
        assert_eq!(
            fs::read_to_string(&yt_path).expect("read back"),
            YOUTUBE_TOML.replacen("enabled = true", "enabled = false", 1)
        );
    }

    #[test]
    fn toggling_a_pack_without_an_enabled_line_adds_one_after_label() {
        let dir = TestDir::new("toggle_insert");
        let original = "# hand-written\nid = \"notes\"\nlabel = \"Notes\" # shown in Settings\n\n[match]\nprocesses = [\"notepad.exe\"]\n";
        let path = dir.path().join("notes.toml");
        fs::write(&path, original).expect("write pack");

        toggle_only_pack(dir.path(), false);
        assert_eq!(
            fs::read_to_string(&path).expect("read back"),
            "# hand-written\nid = \"notes\"\nlabel = \"Notes\" # shown in Settings\nenabled = false\n\n[match]\nprocesses = [\"notepad.exe\"]\n"
        );
        assert!(!PluginRegistry::load_dir(dir.path()).expect("reload").plugins()[0].enabled);
    }

    #[test]
    fn saves_that_cannot_be_patched_safely_rewrite_the_whole_file() {
        let dir = TestDir::new("toggle_fallback");

        // An `enabled = …` line inside a multi-line label makes the text edit ambiguous.
        let tricky = "id = \"tricky\"\nlabel = \"\"\"\nenabled = true\n\"\"\"\nenabled = true\n";
        let path = dir.path().join("tricky.toml");
        fs::write(&path, tricky).expect("write tricky");
        toggle_only_pack(dir.path(), false);
        let reg = PluginRegistry::load_dir(dir.path()).expect("reload tricky");
        assert!(reg.load_errors().is_empty(), "{:?}", reg.load_errors());
        assert!(!reg.plugins()[0].enabled);
        assert_eq!(reg.plugins()[0].label, "enabled = true\n");
        fs::remove_file(&path).expect("remove tricky");

        // A change to anything but `enabled` re-serialises the pack (comments are lost).
        let path = dir.path().join("notes.toml");
        fs::write(&path, "# comment\nid = \"notes\"\nlabel = \"Notes\"\nenabled = true\n")
            .expect("write notes");
        let mut spec = PluginRegistry::load_dir(dir.path()).expect("load").plugins()[0].clone();
        spec.label = "Renamed".into();
        spec.enabled = false;
        save_plugin(dir.path(), &spec).expect("save");
        assert!(!fs::read_to_string(&path).expect("read back").contains("# comment"));
        let reg = PluginRegistry::load_dir(dir.path()).expect("reload notes");
        assert_eq!(reg.plugins()[0].label, "Renamed");
        assert!(!reg.plugins()[0].enabled);
        assert_eq!(file_names(dir.path()), vec!["notes.toml".to_string()]);
    }

    #[test]
    fn longest_trigger_wins_across_actions_in_same_plugin() {
        let gh: PluginSpec =
            toml::from_str(include_str!("../../../defaults/plugins/github.toml"))
                .expect("valid github.toml");
        let reg = PluginRegistry::from_specs(vec![gh]);
        let ctx = TargetContext {
            kind: TargetKind::WindowsNative,
            process_name: "chrome.exe".into(),
            window_title: "amlan-pattnayak/vaak - GitHub - Google Chrome".into(),
            ..Default::default()
        };

        let find_file = reg
            .match_command("find file config.rs", &ctx)
            .expect("should match find_file");
        assert_eq!(find_file.action_id, "find_file");
        assert_eq!(find_file.payload, "config.rs");

        let search = reg
            .match_command("find retry logic", &ctx)
            .expect("should match search");
        assert_eq!(search.action_id, "search");
        assert_eq!(search.payload, "retry logic");
    }
}
