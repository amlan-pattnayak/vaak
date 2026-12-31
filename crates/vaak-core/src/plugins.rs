use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::command_list::{CommandList, SpokenCommand, SpokenPart};
use crate::ports::{TargetContext, TargetKind};

/// True unless the focused window is known to be an ordinary (non-terminal) app.
/// Unidentified windows count too: an elevated terminal hides its process name.
///
/// A console window that belongs to a shell itself (`powershell.exe` in the classic console
/// host, not in a terminal emulator) is an ordinary app by `kind`, which also decides the
/// paste chord and mode routing. It is still a terminal for this purpose: Ctrl+C there
/// interrupts whatever is running.
fn may_be_terminal(ctx: &TargetContext) -> bool {
    ctx.kind != TargetKind::WindowsNative
        || CONSOLE_SHELLS.contains(&crate::ports::normalize_process_name(&ctx.process_name).as_str())
}

/// Shells that own a console window when run outside a terminal emulator.
const CONSOLE_SHELLS: &[&str] = &["powershell", "pwsh", "cmd"];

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
    /// Bring an open window of another app to the front. The steps after it are meant for
    /// that app. Names the app the way a pack's `[match]` does; at least one of the two lists
    /// must be non-empty. Never starts an app that is not running.
    FocusApp {
        #[serde(default)]
        processes: Vec<String>,
        #[serde(default)]
        window_title_contains: Vec<String>,
    },
    /// Wait until a window of the named app is in front (at most `timeout_ms`, itself capped
    /// at [`crate::ports::WAIT_FOR_WINDOW_MAX_MS`]). The steps after it are meant for that
    /// app. The only way to send input after `open_url`.
    WaitForWindow {
        #[serde(default)]
        processes: Vec<String>,
        #[serde(default)]
        window_title_contains: Vec<String>,
        #[serde(default = "default_wait_for_window_ms")]
        timeout_ms: u64,
    },
    /// Bring back the window that was in front when the command started. Also attempted
    /// when a command that contains this step stops early after changing the window.
    RestoreFocus,
}

fn default_wait_for_window_ms() -> u64 {
    3000
}

/// The app a step of a plan is meant for, as far as the plan itself can say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepTarget {
    /// The app that was in front when the command was spoken.
    StartApp,
    /// The app named by the `focus_app` or `wait_for_window` step at this index.
    Named(usize),
    /// The window that was in front when the command started running, brought back by a
    /// `restore_focus` step.
    Origin,
    /// Nobody can say: a page was opened, which may or may not have brought a browser
    /// forward, and no `wait_for_window` has named the recipient since.
    Unknown,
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
    /// Where this pack's commands come in the "what can I say" list: lower numbers first.
    /// Unset means [`list_order`]'s default. It never affects which command an utterance
    /// runs; that is decided by trigger length and then pack order (see `match_pass`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    // Before `matcher`: TOML wants plain values ahead of tables when a pack is saved.
    pub order: Option<i32>,
    #[serde(default, rename = "match")]
    pub matcher: PluginMatch,
    #[serde(default)]
    pub actions: Vec<PluginAction>,
    /// The file this pack was loaded from, so a save goes back to it even when its name is
    /// not `<id>.toml`. Never read from or written to TOML; `None` for a brand-new pack.
    #[serde(skip)]
    pub source_path: Option<PathBuf>,
}

/// Where a pack with no `order` of its own comes in the list.
pub const DEFAULT_LIST_ORDER: i32 = 50;

/// A pack's place in the "what can I say" list: its `order`, or a default.
///
/// The built-in packs for every app have their defaults here and not in their files, because
/// a pack file already on disk is never rewritten: an `order` added to the shipped files
/// would reach new installs only. The launcher (web searches, media, snippets) leads, since
/// it works in the most places; meetings follow; selection editing comes last, since it
/// only does something with text selected. Everything else sits between, in pack order.
fn list_order(spec: &PluginSpec) -> i32 {
    spec.order.unwrap_or(match spec.id.as_str() {
        "zz-global" => 10,
        "zz-meetings" => 20,
        "zz-edit" => 90,
        _ => DEFAULT_LIST_ORDER,
    })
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

    /// True if step `index` sends input (keys, a paste, an Enter that will be pressed) to
    /// whatever is in front.
    pub fn step_sends_input(&self, index: usize) -> bool {
        step_sends_input(self.steps.get(index), self.effective_auto_submit)
    }

    /// The app step `index` is meant for: what the steps before it have established.
    /// Executors hold every step that sends input to this, checking just before the step.
    ///
    /// It starts as the app the command was spoken in. `focus_app` and `wait_for_window`
    /// name another; `restore_focus` goes back to where the command started; `open_url`
    /// makes it unknown, because starting a browser is not proof that it came forward.
    pub fn step_target(&self, index: usize) -> StepTarget {
        step_target(&self.steps, index)
    }

    /// True if the command needs the window it was spoken in to still be in front when it
    /// starts: some step sends input to the start app. A plan that only opens a page, or
    /// that first switches to an app it names ("mute Teams" said from anywhere), does not,
    /// and runs wherever the user is now.
    pub fn needs_start_app_at_entry(&self) -> bool {
        (0..self.steps.len())
            .any(|i| self.step_sends_input(i) && self.step_target(i) == StepTarget::StartApp)
    }

    /// True if the plan has a `restore_focus` step, which executors also honour when the
    /// plan stops early.
    pub fn restores_focus(&self) -> bool {
        self.steps
            .iter()
            .any(|s| matches!(s, ActionStep::RestoreFocus))
    }

    /// The text worth copying for the user when the plan stops before step `index`: the
    /// spoken payload, if a step still to run would have pasted it. `None` when there is
    /// nothing to hand over (a command with no payload, or one whose paste already ran), so
    /// that an executor never empties the clipboard or claims a copy it did not make.
    ///
    /// A paste step that stops itself copies the text it had rendered instead, which may be
    /// more than the payload (a slot value, a template around it).
    pub fn text_to_recover(&self, index: usize) -> Option<&str> {
        let paste_to_come = self.steps.iter().skip(index).any(|s| {
            matches!(
                s,
                ActionStep::PastePayload | ActionStep::PasteTemplate { .. }
            )
        });
        (paste_to_come && !self.payload.trim().is_empty()).then_some(self.payload.as_str())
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
    ("zz-meetings.toml", include_str!("../../../defaults/plugins/zz-meetings.toml")),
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
    problems: Vec<PackProblem>,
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
        let problems = plugins.iter().flat_map(spec_problems).collect();
        Self {
            plugins,
            load_errors: Vec::new(),
            problems,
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
        let mut unread: Vec<PackProblem> = Vec::new();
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
            // Only regular files are opened. A pipe or a device named `x.toml` would hold the
            // reader until something wrote to it, and this is read at a key press.
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            match fs::metadata(&path) {
                Ok(meta) if !meta.is_file() => continue,
                Ok(_) => {}
                // A link to nothing, or a file that may not be looked at: said, not skipped.
                Err(e) => {
                    let why = format!("cannot read this file: {e}");
                    load_errors.push(format!("{why} (in {})", path.display()));
                    unread.push(PackProblem {
                        file: file_name_of(&path),
                        pack_id: None,
                        action_id: None,
                        trigger: None,
                        why,
                    });
                    continue;
                }
            }
            match load_plugin_file(&path) {
                Ok(spec) => {
                    // The pack loads; a trigger with a slot mistake is left out of matching.
                    for problem in trigger_problems(&spec).into_iter().chain(step_problems(&spec)) {
                        load_errors.push(format!("{problem} (in {})", path.display()));
                    }
                    plugins.push(spec)
                }
                Err(e) => {
                    unread.push(PackProblem {
                        file: file_name_of(&path),
                        pack_id: None,
                        action_id: None,
                        trigger: None,
                        // The innermost cause: the parser's own words, with the line.
                        why: e.root_cause().to_string().trim().to_string(),
                    });
                    load_errors.push(format!("{e:#}"))
                }
            }
        }
        load_errors.sort();
        let mut reg = Self::from_specs(plugins);
        reg.load_errors = load_errors;
        reg.problems.extend(unread);
        reg.problems.sort_by(|a, b| a.file.cmp(&b.file));
        Ok(reg)
    }

    /// One message per pack file that `load_dir` skipped because it couldn't be read or parsed,
    /// and one per trigger it left out because of a slot mistake (each names the file). Empty
    /// when every pack and trigger loaded.
    pub fn load_errors(&self) -> &[String] {
        &self.load_errors
    }

    /// Everything [`load_errors`](Self::load_errors) says, in parts, so Settings can put each
    /// problem beside the pack, action or trigger it is about. A file that could not be read
    /// has no pack id.
    pub fn problems(&self) -> &[PackProblem] {
        &self.problems
    }

    pub fn plugins(&self) -> &[PluginSpec] {
        &self.plugins
    }

    /// The packs as Settings lists them: each action with the way to say it that runs, the
    /// other ways, and what is wrong with it if anything. Files that could not be read are
    /// listed apart, since they have no pack to show.
    ///
    /// "The way to say it" is chosen as the "what can I say" list chooses it
    /// ([`commands_for`](Self::commands_for)), so Settings never offers a trigger that is
    /// left out of matching.
    pub fn report(&self) -> PacksReport {
        let packs = self
            .plugins
            .iter()
            .map(|spec| {
                let file = spec_file(spec);
                let actions = spec
                    .actions
                    .iter()
                    .map(|action| {
                        let mut problems: Vec<String> = self
                            .problems
                            .iter()
                            .filter(|p| {
                                p.file == file
                                    && p.pack_id.as_deref() == Some(spec.id.as_str())
                                    && p.action_id.as_deref() == Some(action.id.as_str())
                            })
                            .map(|p| match &p.trigger {
                                Some(trigger) => format!("\"{trigger}\" is left out: {}", p.why),
                                None => p.why.clone(),
                            })
                            .collect();
                        problems.dedup();
                        let ways: Vec<Vec<TriggerPart>> = if step_problem(action).is_some() {
                            Vec::new()
                        } else {
                            runnable_triggers(action)
                        };
                        let mut said: Vec<String> = Vec::new();
                        for parts in &ways {
                            let form = spoken_command(action, &sendable_form(action, parts)).spoken();
                            if !said.contains(&form) {
                                said.push(form);
                            }
                        }
                        let mut said = said.into_iter();
                        ActionView {
                            id: action.id.clone(),
                            label: action.label.clone(),
                            say: said.next(),
                            also: said.collect(),
                            on_dictation_key: ways.iter().any(|parts| literal_words(parts) >= 2),
                            review_first: action.safety == ActionSafety::Mutating,
                            problems,
                        }
                    })
                    .collect();
                PackView {
                    id: spec.id.clone(),
                    label: spec.label.clone(),
                    enabled: spec.enabled,
                    file,
                    processes: spec.matcher.processes.clone(),
                    window_titles: spec.matcher.window_title_contains.clone(),
                    actions,
                }
            })
            .collect();
        PacksReport {
            packs,
            unread_files: self
                .problems
                .iter()
                .filter(|p| p.pack_id.is_none())
                .cloned()
                .collect(),
        }
    }

    /// What `words` would do in `window` on each key, without doing it: the command, what it
    /// takes from the words, and its steps in plain language. Nothing is sent anywhere.
    ///
    /// The answer comes from [`match_command`](Self::match_command) and
    /// [`match_intent`](Self::match_intent) themselves, so it is what the daemon would do with
    /// the same words in the same window. The window is described by the caller, never
    /// detected: while someone tries a command in Settings, Settings is the window in front.
    pub fn try_words(&self, words: &str, window: &TryWindow) -> TryOutcome {
        let ctx = window.target_context();
        let on_command_key = self.match_command(words, &ctx);
        let on_dictation_key = self.match_intent(words, &ctx);
        let why_not = if on_command_key.is_none() {
            self.why_nothing_runs(words, &ctx)
        } else {
            Vec::new()
        };
        let dictation_why = if on_dictation_key.is_some() {
            Vec::new()
        } else if on_command_key.is_some() {
            vec!["On the dictation key alone, only commands of two or more words run. This one needs the command key.".to_string()]
        } else {
            why_not.clone()
        };
        TryOutcome {
            matched_words: words.trim().to_string(),
            command_key: TryKey {
                plan: on_command_key.map(|plan| self.plan_in_words(plan)),
                why_not,
            },
            dictation_key: TryKey {
                plan: on_dictation_key.map(|plan| self.plan_in_words(plan)),
                why_not: dictation_why,
            },
        }
    }

    /// Like [`try_words`](Self::try_words), after running Tier 0 clean-up
    /// ([`crate::pipeline::prepare_cleanup_stage`]: filler words removed, dictionary
    /// corrections applied, no model) with the mode resolved for `window`, matching what the
    /// daemon feeds the matcher.
    pub fn try_words_with_tier0(
        &self,
        words: &str,
        window: &TryWindow,
        cfg: &crate::config::VaakConfig,
        dict: &crate::config::DictionaryConfig,
        modes: &[crate::config::ModeProfile],
    ) -> TryOutcome {
        let ctx = window.target_context();
        let fallback = crate::config::ModeProfile {
            id: cfg.general.default_mode.clone(),
            label: "PROSE".to_string(),
            model_tier: crate::config::ModelTier::None,
            never_auto_execute: false,
            matcher: crate::config::ModeMatch::default(),
            prompt: crate::config::ModePrompt {
                system: String::new(),
            },
        };
        let mode = crate::config::resolve_mode(modes, &cfg.general.default_mode, &ctx, false)
            .unwrap_or(&fallback);
        let cleaned = crate::pipeline::prepare_cleanup_stage(words, cfg, dict, mode)
            .map(|(text, _)| text)
            .unwrap_or_else(|_| words.trim().to_string());
        if !words.trim().is_empty() && cleaned.is_empty() {
            let why = vec!["Nothing was left after clean-up.".to_string()];
            return TryOutcome {
                matched_words: cleaned,
                command_key: TryKey {
                    plan: None,
                    why_not: why.clone(),
                },
                dictation_key: TryKey {
                    plan: None,
                    why_not: why,
                },
            };
        }
        self.try_words(&cleaned, window)
    }

    /// Why the command key runs nothing for `words` in this window.
    ///
    /// The words are matched again with every condition about the surroundings lifted: every
    /// pack on, every pack for every app, no text field, no terminal. If a command matches
    /// then, the conditions it fails here are the reasons. This asks the matcher itself, so
    /// it cannot disagree with it about what the words mean.
    fn why_nothing_runs(&self, words: &str, ctx: &TargetContext) -> Vec<String> {
        let lifted = PluginRegistry::from_specs(
            self.plugins
                .iter()
                .cloned()
                .map(|mut spec| {
                    spec.enabled = true;
                    spec.matcher = PluginMatch::default();
                    spec
                })
                .collect(),
        );
        // Every guard lifted, to find what the words would have been: an ordinary app (its
        // name blanked, since a shell's own name is a guard too) with the cursor out of a
        // text field. The reasons below are judged against `ctx` as it really is.
        let anywhere = TargetContext {
            kind: TargetKind::WindowsNative,
            process_name: String::new(),
            focus_editable: false,
            ..ctx.clone()
        };
        let Some(plan) = lifted.match_command(words, &anywhere) else {
            // Perhaps the words are a command with nothing after it.
            let with_more = format!("{} something", words.trim());
            return match lifted.match_command(&with_more, &anywhere) {
                Some(plan) if !words.trim().is_empty() => vec![format!(
                    "\"{}\" needs words after it.",
                    plan.action_label
                )],
                _ => vec!["No command matches these words.".to_string()],
            };
        };
        let found = self.plugins.iter().find_map(|spec| {
            (spec.id == plan.plugin_id)
                .then(|| spec.actions.iter().find(|a| a.id == plan.action_id))
                .flatten()
                .map(|action| (spec, action))
        });
        let Some((spec, action)) = found else {
            return vec!["No command matches these words.".to_string()];
        };
        let mut why = Vec::new();
        if !spec.enabled {
            why.push(format!("The pack \"{}\" is switched off.", spec.label));
        }
        if !context_matches(&spec.matcher, ctx) {
            why.push(format!(
                "\"{}\" belongs to {}, which needs {} in front.",
                action.label,
                spec.label,
                app_in_words(&spec.matcher.processes, &spec.matcher.window_title_contains)
            ));
        }
        if ctx.focus_editable && !action.allow_in_editable {
            why.push(format!(
                "\"{}\" stands down while the cursor is in a text field.",
                action.label
            ));
        }
        if may_be_terminal(ctx)
            && action
                .steps
                .iter()
                .any(|s| matches!(s, ActionStep::ReadSelection))
        {
            why.push("Commands that read the selection do not run in a terminal.".to_string());
        }
        if why.is_empty() {
            // It matches with the conditions lifted, and none of them fails here: a longer
            // command of another pack took the words there. Nothing more exact can be said.
            why.push("No command matches these words in this window.".to_string());
        }
        why
    }

    fn plan_in_words(&self, plan: ExecutionPlan) -> TryPlan {
        let review_first = self
            .plugins
            .iter()
            .filter(|spec| spec.id == plan.plugin_id)
            .flat_map(|spec| &spec.actions)
            .find(|a| a.id == plan.action_id)
            .is_some_and(|a| a.safety == ActionSafety::Mutating);
        // Enter is sent only where a step asks for it, and only when the action submits
        // (the executors skip the step otherwise), so the same holds for what is shown.
        //
        // A plan that rewrites the selection runs only the copy and the rewrite: the daemon
        // takes that path and never reaches the executor, so its other steps are not sent.
        let rewrites = plan.llm_transform_step().is_some();
        let steps: Vec<String> = plan
            .steps
            .iter()
            .filter(|step| {
                if rewrites {
                    matches!(step, ActionStep::ReadSelection | ActionStep::LlmTransform { .. })
                } else {
                    plan.effective_auto_submit || !matches!(step, ActionStep::PressEnter)
                }
            })
            .map(|step| step_in_words(step, &plan.payload))
            .collect();
        TryPlan {
            pack_id: plan.plugin_id,
            pack_label: plan.plugin_label,
            action_id: plan.action_id,
            action_label: plan.action_label,
            payload: plan.payload,
            steps,
            review_first,
        }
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
    /// Triggers ignore case and punctuation (see `match_trigger`). Only if nothing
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

    /// Every action that may run in this window, with its pack, in pack order: from enabled
    /// packs that match the window, less the actions the guards rule out.
    ///
    /// Matching and the "what can I say" list both start here, so the list cannot offer a
    /// command the matcher would refuse for the window.
    fn eligible_actions<'a>(
        &'a self,
        ctx: &TargetContext,
    ) -> Vec<(&'a PluginSpec, &'a PluginAction)> {
        let terminal = may_be_terminal(ctx);
        let mut eligible = Vec::new();
        for plugin in &self.plugins {
            if !plugin.enabled || !context_matches(&plugin.matcher, ctx) {
                continue;
            }
            for action in &plugin.actions {
                if ctx.focus_editable && !action.allow_in_editable {
                    continue;
                }
                // Steps that cannot be run as written; `load_dir` reports the action.
                if step_problem(action).is_some() {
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
                eligible.push((plugin, action));
            }
        }
        eligible
    }

    /// The commands the command key would run in this window, for the "what can I say" list:
    /// one line per action, split into the app's own and those that work anywhere.
    ///
    /// Each action is shown by its first trigger that can run: a trigger with a slot mistake,
    /// or one that lacks a slot the steps use, never matches and so is passed over. An action
    /// with no such trigger is left out. `app` is the name to head the app's group with.
    ///
    /// Two actions with the same spoken form show once, as the first in pack order, which is
    /// the one the matcher runs (equal triggers keep pack order).
    ///
    /// Each group is in the packs' list order ([`list_order`]), which changes what is shown
    /// first and nothing about what runs.
    pub fn commands_for(&self, ctx: &TargetContext, app: &str) -> CommandList {
        let mut here: Vec<(i32, SpokenCommand)> = Vec::new();
        let mut anywhere: Vec<(i32, SpokenCommand)> = Vec::new();
        let eligible = self.eligible_actions(ctx);
        let probes = ListProbes::of(&eligible);
        for (plugin, action) in &eligible {
            // The first trigger that the matcher itself runs this action for.
            let command = action
                .triggers
                .iter()
                .filter(|t| !t.trim().is_empty())
                .filter_map(|t| parse_trigger(t).ok())
                .filter(|parts| !parts.is_empty() && trigger_can_run(action, parts))
                .find_map(|parts| self.row_that_runs(ctx, plugin, action, &parts, &probes));
            let Some(command) = command else {
                continue;
            };
            // Blank entries ask nothing (see `ports::window_matches`), so they name no app.
            let for_every_app = !crate::ports::names_an_app(
                &plugin.matcher.processes,
                &plugin.matcher.window_title_contains,
            );
            if for_every_app {
                anywhere.push((list_order(plugin), command));
            } else {
                here.push((list_order(plugin), command));
            }
        }
        // Duplicates were dropped above in the matcher's order, so the row kept is the
        // command that runs. Only then is the list put in display order; the sort is
        // stable, so packs of equal order stay in pack order, and actions in theirs.
        here.sort_by_key(|(order, _)| *order);
        anywhere.sort_by_key(|(order, _)| *order);
        CommandList {
            app: app.to_string(),
            here: here.into_iter().map(|(_, c)| c).collect(),
            anywhere: anywhere.into_iter().map(|(_, c)| c).collect(),
        }
    }

    /// How a trigger is shown in the list, or `None` if saying it does not run its action.
    ///
    /// The matcher is asked, not reasoned about: the trigger is said with values in its slots
    /// and `match_command` must answer with this action. So whatever decides what runs
    /// (which trigger is tried first, a payload that is wanted, a keystroke that cannot be
    /// sent, the case of a word) decides what is listed, by the same code.
    ///
    /// - A choice is shown with the words that run this action; the others are left out.
    /// - A number is shown only if both ends of its range run this action, and so does
    ///   every number in it that another trigger here names. (With no upper limit, the
    ///   lowest number stands for the far end.)
    /// - Slots are tried together, up to [`Self::MOST_TRIED`] combinations, to find values
    ///   that work; a trigger with none among those is not shown.
    /// - Every combination of what the row shows is then said. If one runs something else,
    ///   each choice is cut down to the word that was found to work.
    /// - Words after a trigger are tried as a word no trigger here has.
    fn row_that_runs(
        &self,
        ctx: &TargetContext,
        plugin: &PluginSpec,
        action: &PluginAction,
        parts: &[TriggerPart],
        probes: &ListProbes,
    ) -> Option<SpokenCommand> {
        let runs = |values: &[String]| -> bool {
            let mut values = values.iter();
            let said: Vec<String> = parts
                .iter()
                .map(|p| match p {
                    TriggerPart::Word(w) => w.clone(),
                    TriggerPart::Slot(_) => values.next().cloned().unwrap_or_default(),
                })
                .collect();
            let is_this = |said: &str| {
                self.match_command(said, ctx)
                    .is_some_and(|plan| plan.plugin_id == plugin.id && plan.action_id == action.id)
            };
            if !action.require_payload {
                return is_this(&said.join(" "));
            }
            // Words after the trigger can be anything. The one tried is in no trigger here,
            // so it cannot complete a longer one ("note notes") and hide this action.
            is_this(&format!("{} {}", said.join(" "), probes.payload))
        };
        let slots: Vec<&Slot> = parts
            .iter()
            .filter_map(|p| match p {
                TriggerPart::Slot(slot) => Some(slot),
                TriggerPart::Word(_) => None,
            })
            .collect();
        let slot_probes = probes.numbers_for(&plugin.id, &action.id, action.require_payload, parts);
        let options: Vec<Vec<String>> = slots
            .iter()
            .enumerate()
            .map(|(i, slot)| match &slot.kind {
                SlotKind::Number { min, max } => {
                    // No upper limit: there is no far end to try. Inside the range, another
                    // trigger can only take over at a number a competing trigger names, so
                    // those are tried too (in the form that trigger spells them): `tab
                    // <number 1-8>` is not all this action's if `tab 3` or `tab five` is not.
                    let top = if *max == u64::MAX { *min } else { *max };
                    let mut tried = vec![(*min, min.to_string()), (top, top.to_string())];
                    tried.extend(slot_probes[i].iter().cloned());
                    tried.sort();
                    tried.dedup();
                    tried.into_iter().map(|(_, spoken)| spoken).collect()
                }
                SlotKind::Choice(words) => words.clone(),
            })
            .collect();
        // Values that work together: the first combination that runs this action.
        let combinations = options
            .iter()
            .try_fold(1usize, |n, o| n.checked_mul(o.len()))
            .unwrap_or(usize::MAX)
            .min(Self::MOST_TRIED);
        let base = (0..combinations)
            .map(|mut n| {
                options
                    .iter()
                    .map(|o| {
                        let value = o[n % o.len()].clone();
                        n /= o.len();
                        value
                    })
                    .collect::<Vec<String>>()
            })
            .find(|values| runs(values))?;
        // Then each slot on its own, the others held at those values.
        let mut kept: Vec<SlotKind> = Vec::with_capacity(slots.len());
        for (i, slot) in slots.iter().enumerate() {
            let works = |value: &String| {
                let mut values = base.clone();
                values[i] = value.clone();
                runs(&values)
            };
            match &slot.kind {
                SlotKind::Number { .. } => {
                    if !options[i].iter().all(works) {
                        return None;
                    }
                    kept.push(slot.kind.clone());
                }
                SlotKind::Choice(words) => {
                    kept.push(SlotKind::Choice(words.iter().filter(|w| works(w)).cloned().collect()));
                }
            }
        }
        // A row offers every combination of what it shows, so every one must run this
        // action: "down right" may belong to a literal trigger though "down" and "right"
        // each work beside the first values. If one does not, the row keeps to the values
        // that were found to work together.
        let all_run = |kept: &[SlotKind]| -> bool {
            let lists: Vec<Vec<String>> = kept
                .iter()
                .zip(&options)
                .map(|(kind, ends)| match kind {
                    SlotKind::Number { .. } => ends.clone(),
                    SlotKind::Choice(words) => words.clone(),
                })
                .collect();
            let count = lists
                .iter()
                .try_fold(1usize, |n, l| n.checked_mul(l.len()))
                .unwrap_or(usize::MAX);
            count > 0
                && count <= Self::MOST_TRIED
                && (0..count).all(|mut n| {
                    let values: Vec<String> = lists
                        .iter()
                        .map(|l| {
                            let value = l[n % l.len()].clone();
                            n /= l.len();
                            value
                        })
                        .collect();
                    runs(&values)
                })
        };
        if !all_run(&kept) {
            for (i, kind) in kept.iter_mut().enumerate() {
                if let SlotKind::Choice(words) = kind {
                    *words = vec![base[i].clone()];
                }
            }
            if !all_run(&kept) {
                return None;
            }
        }
        let mut kept = kept.into_iter();
        let shown: Vec<TriggerPart> = parts
            .iter()
            .map(|p| match p {
                TriggerPart::Word(w) => TriggerPart::Word(w.clone()),
                TriggerPart::Slot(slot) => TriggerPart::Slot(Slot {
                    name: slot.name.clone(),
                    kind: kept.next().unwrap_or_else(|| slot.kind.clone()),
                }),
            })
            .collect();
        Some(spoken_command(action, &shown))
    }

    /// The most combinations of slot values tried for one trigger.
    const MOST_TRIED: usize = 256;

    fn match_pass(
        &self,
        trimmed: &str,
        ctx: &TargetContext,
        allow_alias: bool,
        explicit_command: bool,
    ) -> Option<ExecutionPlan> {
        // Every eligible (pack, action, trigger) for this window, from every pack that
        // matches it.
        let mut candidates: Vec<(&PluginSpec, &PluginAction, Vec<TriggerPart>)> = Vec::new();
        for (plugin, action) in self.eligible_actions(ctx) {
            for trigger in action
                .triggers
                .iter()
                .map(String::as_str)
                .filter(|t| !t.trim().is_empty())
            {
                // A trigger whose slots are malformed never matches; `load_dir` reports it.
                let Ok(parts) = parse_trigger(trigger) else {
                    continue;
                };
                // One-word triggers are for the command key only (see `match_intent`).
                // Words are counted the way triggers are matched, so "pause-video" is
                // two words and "pause !" is one. Slots are not words: "tab {n:number}"
                // is a one-word trigger.
                if !explicit_command && literal_words(&parts) < 2 {
                    continue;
                }
                candidates.push((plugin, action, parts));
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
        // A slot counts as one word and no letters, so "go to line {n:number}" outranks
        // "go to", and a fully literal trigger outranks a slotted one of the same length.
        candidates.sort_by_cached_key(|(_, _, parts)| trigger_rank(parts));

        for (plugin, action, parts) in &candidates {
            if let Some(found) = match_trigger(trimmed, parts, allow_alias) {
                let rest = found.rest;
                // A misheard first word only counts when the utterance is the whole trigger,
                // so "Made this concise for the client." stays dictation. The one exception is
                // an action that cannot run without a payload: there the words after the
                // trigger are what it is for (OI-23).
                if found.via_alias && !rest.is_empty() && !action.require_payload {
                    continue;
                }
                let has_slots = !found.slots.is_empty();
                // A slotted trigger must account for the whole utterance: "go to line 240" is
                // a command, "go to line 240 of the contract and check it" is a sentence.
                // Only an action that asks for a payload may have words after its slots.
                //
                // The same holds for an action that acts on another app, whether it switches
                // to it or waits for it: it acts somewhere the user is not looking, so a sentence that merely starts with
                // its trigger ("Teams video call moved to Friday") must stay a sentence.
                let whole_utterance = has_slots || action.steps.iter().any(changes_the_app);
                if whole_utterance
                    && !action.require_payload
                    && !rest.trim_matches(is_word_separator).is_empty()
                {
                    continue;
                }
                // Slot values go into the steps here, so the plan the executors get is fully
                // resolved. `None`: a keystroke built from a slot is not a real chord.
                let Some(steps) = resolve_slots(&action.steps, &found.slots) else {
                    continue;
                };
                // A trigger that lacks a slot the steps use would type `{{n}}` out as it
                // stands. `load_dir` reports such a trigger; here it simply does not match.
                if leaves_a_slot_unfilled(action, &steps) {
                    continue;
                }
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
                    steps,
                });
            }
        }

        None
    }
}

fn step_sends_input(step: Option<&ActionStep>, auto_submit: bool) -> bool {
    match step {
        Some(
            ActionStep::SendKeys { .. } | ActionStep::PastePayload | ActionStep::PasteTemplate { .. },
        ) => true,
        Some(ActionStep::PressEnter) => auto_submit,
        Some(
            ActionStep::WaitMs { .. }
            | ActionStep::OpenUrl { .. }
            | ActionStep::ReadSelection
            | ActionStep::LlmTransform { .. }
            | ActionStep::FocusApp { .. }
            | ActionStep::WaitForWindow { .. }
            | ActionStep::RestoreFocus,
        )
        | None => false,
    }
}

fn step_target(steps: &[ActionStep], index: usize) -> StepTarget {
    let mut target = StepTarget::StartApp;
    for (i, step) in steps.iter().enumerate().take(index) {
        match step {
            ActionStep::FocusApp { .. } | ActionStep::WaitForWindow { .. } => {
                target = StepTarget::Named(i)
            }
            ActionStep::RestoreFocus => target = StepTarget::Origin,
            ActionStep::OpenUrl { .. } => target = StepTarget::Unknown,
            ActionStep::SendKeys { .. }
            | ActionStep::WaitMs { .. }
            | ActionStep::PastePayload
            | ActionStep::PasteTemplate { .. }
            | ActionStep::ReadSelection
            | ActionStep::LlmTransform { .. }
            | ActionStep::PressEnter => {}
        }
    }
    target
}

/// True for a step that puts, or expects, a different app in front.
fn changes_the_app(step: &ActionStep) -> bool {
    matches!(
        step,
        ActionStep::FocusApp { .. } | ActionStep::WaitForWindow { .. } | ActionStep::RestoreFocus
    )
}

/// Why an action's steps cannot be run as written, if they cannot. Such an action never
/// matches, and `load_dir` reports it; the rest of the pack works.
///
/// - A `focus_app` or `wait_for_window` step must name an app, or it would mean "whatever
///   is on top".
/// - Selection editing cannot be combined with the steps that change the app.
/// - No step may send input while the recipient is unknown, which is the case after
///   `open_url` until a `wait_for_window` names it. (Enter counts even when the action
///   does not submit by default, since the user can turn that on.)
fn step_problem(action: &PluginAction) -> Option<String> {
    // Selection editing is run by the daemon, which reads and replaces the selection in the
    // window the command was spoken in and never runs the other steps. Combined with a step
    // that changes the app, it would edit the wrong window.
    if action.steps.iter().any(changes_the_app)
        && action.steps.iter().any(|s| {
            matches!(
                s,
                ActionStep::ReadSelection | ActionStep::LlmTransform { .. }
            )
        })
    {
        return Some(
            "`read_selection` and `llm_transform` work in the app you are in, and cannot be combined with `focus_app`, `wait_for_window` or `restore_focus`".to_string(),
        );
    }
    for (i, step) in action.steps.iter().enumerate() {
        let n = i + 1;
        match step {
            ActionStep::FocusApp {
                processes,
                window_title_contains,
            }
            | ActionStep::WaitForWindow {
                processes,
                window_title_contains,
                ..
            } if !crate::ports::names_an_app(processes, window_title_contains) => {
                return Some(format!(
                    "step {n} names no app: give it `processes` or `window_title_contains` (blank entries do not count)"
                ));
            }
            _ => {}
        }
        if step_sends_input(Some(step), true) && step_target(&action.steps, i) == StepTarget::Unknown
        {
            return Some(format!(
                "step {n} sends input after `open_url` without saying where: put a `wait_for_window` step before it"
            ));
        }
    }
    None
}

/// [`step_problem`] for every action of a pack, as messages naming the pack and action.
fn step_problems(spec: &PluginSpec) -> Vec<String> {
    spec.actions
        .iter()
        .filter_map(|action| {
            step_problem(action)
                .map(|why| format!("action {}.{} left out: {why}", spec.id, action.id))
        })
        .collect()
}

fn context_matches(matcher: &PluginMatch, ctx: &TargetContext) -> bool {
    crate::ports::window_matches(
        &matcher.processes,
        &matcher.window_title_contains,
        &ctx.process_name,
        &ctx.window_title,
    )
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

/// One element of a trigger: a word to be said, or a slot that takes a value from what is
/// said. `"go to line {n:number}"` is three words and a slot.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TriggerPart {
    /// Lowercased, as [`trigger_words`] gives it.
    Word(String),
    Slot(Slot),
}

/// A named value in a trigger, written `{name:type}`. Its value replaces `{{name}}` in the
/// action's `send_keys`, `paste_template` and `open_url` steps.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Slot {
    name: String,
    kind: SlotKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SlotKind {
    /// `{n:number}` or `{n:number:1-9}`: a whole number, said as digits ("240", "1,240") or
    /// in words ("two hundred and forty"), optionally limited to a range.
    Number { min: u64, max: u64 },
    /// `{way:up|down}`: one word from a fixed list. The value is the word as the pack
    /// spells it.
    Choice(Vec<String>),
}

/// Names a slot may not take, because steps already give them a meaning.
const RESERVED_SLOT_NAMES: &[&str] = &["payload", "query", "clipboard", "date", "time"];

/// Splits a trigger into words and slots. A trigger with no `{` or `}` is just its words, as
/// before slots existed. `Err` describes a slot mistake; such a trigger never matches.
fn parse_trigger(trigger: &str) -> std::result::Result<Vec<TriggerPart>, String> {
    let mut parts = Vec::new();
    let mut names: Vec<&str> = Vec::new();
    for token in trigger.split_whitespace() {
        if !token.contains(['{', '}']) {
            parts.extend(trigger_words(token).into_iter().map(TriggerPart::Word));
            continue;
        }
        let inner = token
            .strip_prefix('{')
            .and_then(|t| t.strip_suffix('}'))
            .filter(|t| !t.contains(['{', '}']))
            .ok_or_else(|| {
                format!("`{token}` is not a slot: write `{{name:number}}` or `{{name:a|b}}` with spaces around it")
            })?;
        let (name, spec) = inner
            .split_once(':')
            .ok_or_else(|| format!("slot `{token}` needs a type: `{{name:number}}` or `{{name:a|b}}`"))?;
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!("slot `{token}`: the name may only use letters, digits and `_`"));
        }
        if RESERVED_SLOT_NAMES.contains(&name) {
            return Err(format!("slot `{token}`: `{name}` already has a meaning in steps; pick another name"));
        }
        if names.contains(&name) {
            return Err(format!("slot name `{name}` is used twice"));
        }
        names.push(name);
        let kind = parse_slot_kind(spec).map_err(|why| format!("slot `{token}`: {why}"))?;
        parts.push(TriggerPart::Slot(Slot {
            name: name.to_string(),
            kind,
        }));
    }
    Ok(parts)
}

/// The part of a slot after `name:`.
fn parse_slot_kind(spec: &str) -> std::result::Result<SlotKind, String> {
    if spec == "number" {
        return Ok(SlotKind::Number {
            min: 0,
            max: u64::MAX,
        });
    }
    if let Some(range) = spec.strip_prefix("number:") {
        let bounds = range
            .split_once('-')
            .and_then(|(lo, hi)| Some((lo.parse::<u64>().ok()?, hi.parse::<u64>().ok()?)))
            .filter(|(lo, hi)| lo <= hi);
        let (min, max) =
            bounds.ok_or_else(|| format!("`{range}` is not a range; write it like `1-9`"))?;
        return Ok(SlotKind::Number { min, max });
    }
    let options: Vec<String> = spec.split('|').map(str::to_string).collect();
    if options.len() < 2 {
        return Err(format!(
            "unknown type `{spec}`; use `number`, `number:1-9`, or a list like `up|down`"
        ));
    }
    for o in &options {
        // One spoken word each, so it lines up with one word of the utterance.
        if o.is_empty() || trigger_words(o) != [o.to_lowercase()] {
            return Err(format!("`{o}` is not a single word"));
        }
    }
    Ok(SlotKind::Choice(options))
}

/// True if any trigger of `action` is written with a slot, well-formed or not. Brace text is
/// what [`parse_trigger`] takes for a slot attempt, so an action whose slotted triggers are
/// all malformed still counts: its other triggers must not run with `{{n}}` unfilled.
fn action_uses_slots(action: &PluginAction) -> bool {
    action.triggers.iter().any(|t| t.contains(['{', '}']))
}

/// How many of a trigger's parts are words to be said.
fn literal_words(parts: &[TriggerPart]) -> usize {
    parts
        .iter()
        .filter(|p| matches!(p, TriggerPart::Word(_)))
        .count()
}

/// The names in `{{name}}` placeholders in `text`.
fn placeholder_names(text: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("{{") {
        let after = &rest[open + 2..];
        let Some(close) = after.find("}}") else { break };
        let name = &after[..close];
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            names.push(name);
        }
        rest = &after[close + 2..];
    }
    names
}

/// The text of a step that slot values are put into.
fn step_template(step: &ActionStep) -> Option<&str> {
    match step {
        ActionStep::SendKeys { keys } => Some(keys),
        ActionStep::PasteTemplate { template } | ActionStep::OpenUrl { template } => Some(template),
        _ => None,
    }
}

/// Slot mistakes in a pack, one message per trigger, each naming the pack and action. These
/// triggers never match; the rest of the pack works.
///
/// Besides malformed slots, in an action that uses slots every trigger must supply each slot
/// its steps ask for. Otherwise `{{n}}` would be typed out literally by the trigger that lacks
/// it. (Actions with no slots are not checked, so a template may still contain a literal
/// `{{something}}` as before.)
fn trigger_problems(spec: &PluginSpec) -> Vec<String> {
    trigger_issues(spec)
        .into_iter()
        .map(|(action_id, trigger, why)| {
            format!("trigger \"{trigger}\" of {}.{action_id} left out: {why}", spec.id)
        })
        .collect()
}

/// [`trigger_problems`] in parts: the action's id, the trigger as written, and why.
fn trigger_issues(spec: &PluginSpec) -> Vec<(String, String, String)> {
    let mut problems = Vec::new();
    for action in &spec.actions {
        let parsed: Vec<(&str, std::result::Result<Vec<TriggerPart>, String>)> = action
            .triggers
            .iter()
            .map(|t| (t.as_str(), parse_trigger(t)))
            .collect();
        let uses_slots = action_uses_slots(action);
        let wanted: Vec<&str> = action
            .steps
            .iter()
            .filter_map(step_template)
            .flat_map(placeholder_names)
            .filter(|n| !RESERVED_SLOT_NAMES.contains(n))
            .collect();
        for (trigger, result) in &parsed {
            let why = match result {
                Err(why) => why.clone(),
                Ok(parts) if uses_slots => {
                    let missing = wanted.iter().find(|n| !slot_names(parts).contains(*n));
                    match missing {
                        Some(n) => format!("the steps use `{{{{{n}}}}}`, which this trigger has no slot for"),
                        None if !trigger_can_run(action, parts) => {
                            "no value its slots take makes a keystroke that can be sent".to_string()
                        }
                        None => continue,
                    }
                }
                Ok(_) => continue,
            };
            problems.push((action.id.clone(), trigger.to_string(), why));
        }
    }
    problems
}

/// The triggers of an action that can match, parsed, in the pack's order: not blank, no slot
/// mistake, and a slot for every value the steps use. (Whether the action's steps can run at
/// all is [`step_problem`]'s question.)
fn runnable_triggers(action: &PluginAction) -> Vec<Vec<TriggerPart>> {
    action
        .triggers
        .iter()
        .filter(|t| !t.trim().is_empty())
        .filter_map(|t| parse_trigger(t).ok())
        .filter(|parts| !parts.is_empty() && trigger_can_run(action, parts))
        .collect()
}

/// A trigger with each choice cut down to the words that can be sent: `pick {key:up|foo}`
/// with `send_keys = "{{key}}"` is said as `pick <up>`, since "foo" is not a key and "pick
/// foo" runs nothing. A choice is tried word by word beside values of the other slots that
/// work. A trigger with nothing to cut, or too many combinations to try, is returned as it is.
fn sendable_form(action: &PluginAction, parts: &[TriggerPart]) -> Vec<TriggerPart> {
    let slots: Vec<&Slot> = parts
        .iter()
        .filter_map(|p| match p {
            TriggerPart::Slot(slot) => Some(slot),
            TriggerPart::Word(_) => None,
        })
        .collect();
    let values: Vec<Vec<String>> = slots
        .iter()
        .map(|slot| match &slot.kind {
            SlotKind::Number { min, .. } => vec![min.to_string()],
            SlotKind::Choice(options) => options.clone(),
        })
        .collect();
    let combinations = values
        .iter()
        .try_fold(1usize, |n, v| n.checked_mul(v.len()))
        .unwrap_or(usize::MAX);
    if slots.is_empty() || combinations == 0 || combinations > PluginRegistry::MOST_TRIED {
        return parts.to_vec();
    }
    let sends = |chosen: &[String]| {
        let filled: Vec<(String, String)> = slots
            .iter()
            .zip(chosen)
            .map(|(slot, value)| (slot.name.clone(), value.clone()))
            .collect();
        resolve_slots(&action.steps, &filled).is_some()
    };
    let base = (0..combinations)
        .map(|mut n| {
            values
                .iter()
                .map(|options| {
                    let value = options[n % options.len()].clone();
                    n /= options.len();
                    value
                })
                .collect::<Vec<String>>()
        })
        .find(|chosen| sends(chosen));
    let Some(base) = base else {
        return parts.to_vec();
    };
    let mut at = 0;
    parts
        .iter()
        .map(|p| match p {
            TriggerPart::Word(w) => TriggerPart::Word(w.clone()),
            TriggerPart::Slot(slot) => {
                let i = at;
                at += 1;
                let kind = match &slot.kind {
                    SlotKind::Choice(options) => SlotKind::Choice(
                        options
                            .iter()
                            .filter(|option| {
                                let mut chosen = base.clone();
                                chosen[i] = (*option).clone();
                                sends(&chosen)
                            })
                            .cloned()
                            .collect(),
                    ),
                    number => number.clone(),
                };
                TriggerPart::Slot(Slot {
                    name: slot.name.clone(),
                    kind,
                })
            }
        })
        .collect()
}

/// Something wrong in a pack file: a trigger left out, an action left out, or (with no pack
/// id) a file that could not be read at all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PackProblem {
    /// The file's name, such as `vscode.toml`.
    pub file: String,
    pub pack_id: Option<String>,
    pub action_id: Option<String>,
    /// The trigger as the pack writes it, when the problem is one trigger's.
    pub trigger: Option<String>,
    /// The reason, without the names above.
    pub why: String,
}

/// One action as Settings lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActionView {
    pub id: String,
    pub label: String,
    /// How to say it: the first trigger that runs, as `go to line <number>`. `None` when no
    /// trigger of the action runs.
    pub say: Option<String>,
    /// The other ways to say it that run.
    pub also: Vec<String>,
    /// Some way of saying it has two words or more, so the dictation key runs it too.
    pub on_dictation_key: bool,
    pub review_first: bool,
    /// What is left out of this action and why. Empty when nothing is.
    pub problems: Vec<String>,
}

/// One pack as Settings lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PackView {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    pub file: String,
    pub processes: Vec<String>,
    pub window_titles: Vec<String>,
    pub actions: Vec<ActionView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PacksReport {
    pub packs: Vec<PackView>,
    /// Files in the packs folder that are not packs yet: not TOML, or missing a required
    /// line. Each `why` is the parser's message.
    pub unread_files: Vec<PackProblem>,
}

/// The window a command is tried in, as the person trying it describes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct TryWindow {
    /// The program, such as `Code.exe` or `chrome`.
    #[serde(default)]
    pub process: String,
    #[serde(default)]
    pub title: String,
    /// The cursor is in a text field.
    #[serde(default)]
    pub text_field: bool,
    #[serde(default)]
    pub terminal: bool,
}

impl TryWindow {
    /// The foreground context the daemon would see for this described window.
    pub fn target_context(&self) -> TargetContext {
        TargetContext {
            kind: if self.terminal {
                TargetKind::TerminalWsl
            } else {
                // Not the default, `Unknown`: that is treated as a possible terminal, which
                // would rule out every selection command.
                TargetKind::WindowsNative
            },
            process_name: self.process.clone(),
            window_title: self.title.clone(),
            focus_editable: self.text_field,
            ..TargetContext::default()
        }
    }
}

/// A command that would run, in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TryPlan {
    pub pack_id: String,
    pub pack_label: String,
    pub action_id: String,
    pub action_label: String,
    /// The words after the trigger, which the steps use.
    pub payload: String,
    pub steps: Vec<String>,
    pub review_first: bool,
}

/// What one key would do with the words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TryKey {
    pub plan: Option<TryPlan>,
    /// When nothing runs: why, as far as it can be told. Empty when a command runs.
    pub why_not: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TryOutcome {
    /// The words as matched (after Tier 0 clean-up when tried through Settings).
    pub matched_words: String,
    pub command_key: TryKey,
    pub dictation_key: TryKey,
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// The file a pack came from, or the name it would be saved under.
fn spec_file(spec: &PluginSpec) -> String {
    match &spec.source_path {
        Some(path) => file_name_of(path),
        None => format!("{}.toml", spec.id),
    }
}

/// The triggers and actions of one pack that are left out of matching, and why.
fn spec_problems(spec: &PluginSpec) -> Vec<PackProblem> {
    let file = spec_file(spec);
    let mut problems: Vec<PackProblem> = trigger_issues(spec)
        .into_iter()
        .map(|(action_id, trigger, why)| PackProblem {
            file: file.clone(),
            pack_id: Some(spec.id.clone()),
            action_id: Some(action_id),
            trigger: Some(trigger),
            why,
        })
        .collect();
    for action in &spec.actions {
        if let Some(why) = step_problem(action) {
            problems.push(PackProblem {
                file: file.clone(),
                pack_id: Some(spec.id.clone()),
                action_id: Some(action.id.clone()),
                trigger: None,
                why,
            });
        }
    }
    problems
}

/// An app as a pack names it, for a sentence: "Code or Cursor", "a window titled Gmail".
fn app_in_words(processes: &[String], window_title_contains: &[String]) -> String {
    let named = |entries: &[String]| -> Vec<String> {
        entries
            .iter()
            .map(|e| e.trim())
            .filter(|e| !e.is_empty())
            .map(|e| e.trim_end_matches(".exe").trim_end_matches(".EXE").to_string())
            .collect()
    };
    let titles = named(window_title_contains);
    let programs = named(processes);
    match (titles.is_empty(), programs.is_empty()) {
        (false, _) => format!("a window titled {}", titles.join(" or ")),
        (true, false) => programs.join(" or "),
        (true, true) => "any app".to_string(),
    }
}

/// One step of a resolved plan, as a person would say it.
fn step_in_words(step: &ActionStep, payload: &str) -> String {
    match step {
        ActionStep::SendKeys { keys } => format!("Press {keys}"),
        ActionStep::WaitMs { ms } => format!("Wait {ms} ms"),
        ActionStep::PastePayload => format!("Paste \"{payload}\""),
        ActionStep::PasteTemplate { template } => format!(
            "Paste \"{}\"",
            expand_paste_template(template, payload, "(what is on the clipboard)")
        ),
        ActionStep::OpenUrl { template } => match expand_url_template(template, payload) {
            Some(url) => format!("Open {url}"),
            None => "Open a page: its address is not a web address, so nothing would open".to_string(),
        },
        ActionStep::ReadSelection => "Copy the selected text".to_string(),
        ActionStep::LlmTransform { output, .. } => match output {
            TransformOutput::Replace => {
                "Rewrite it with the Clean-up model and put the result in its place".to_string()
            }
            TransformOutput::Clipboard => {
                "Send it to the Clean-up model and show the answer".to_string()
            }
        },
        ActionStep::PressEnter => "Press Enter".to_string(),
        ActionStep::FocusApp {
            processes,
            window_title_contains,
        } => format!(
            "Bring {} to the front",
            app_in_words(processes, window_title_contains)
        ),
        ActionStep::WaitForWindow {
            processes,
            window_title_contains,
            timeout_ms,
        } => format!(
            "Wait for {} to be in front (up to {} ms)",
            app_in_words(processes, window_title_contains),
            (*timeout_ms).min(crate::ports::WAIT_FOR_WINDOW_MAX_MS)
        ),
        ActionStep::RestoreFocus => "Return to the window you were in".to_string(),
    }
}

/// A value that changes whenever a pack file in `dir` is added, removed or saved: each
/// `.toml` file's name, size and time of last change. The daemon compares it at the start of
/// a recording, so a pack edited by hand takes effect on the next key press.
pub fn packs_fingerprint(dir: &Path) -> Vec<(String, u64, Option<std::time::SystemTime>)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut seen: Vec<_> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("toml"))
        .map(|p| {
            let meta = fs::metadata(&p).ok();
            (
                file_name_of(&p),
                meta.as_ref().map_or(0, |m| m.len()),
                meta.and_then(|m| m.modified().ok()),
            )
        })
        .collect();
    seen.sort();
    seen
}

/// True if a trigger (already parsed) gives the action's steps every slot they use: the
/// condition [`trigger_problems`] reports the lack of, asked before anything is said.
fn supplies_every_slot(action: &PluginAction, parts: &[TriggerPart]) -> bool {
    if !action_uses_slots(action) {
        return true;
    }
    let supplied = slot_names(parts);
    action
        .steps
        .iter()
        .filter_map(step_template)
        .flat_map(placeholder_names)
        .filter(|n| !RESERVED_SLOT_NAMES.contains(n))
        .all(|n| supplied.contains(&n))
}

/// True if a trigger can run its action: it supplies every slot the steps use, and some value
/// its slots accept gives steps that can be sent. A choice whose every word makes a keystroke
/// `parse_chord` refuses (`{key:foo|bar}` in `send_keys`) matches nothing when said.
fn trigger_can_run(action: &PluginAction, parts: &[TriggerPart]) -> bool {
    if !supplies_every_slot(action, parts) {
        return false;
    }
    let slots: Vec<&Slot> = parts
        .iter()
        .filter_map(|p| match p {
            TriggerPart::Slot(slot) => Some(slot),
            TriggerPart::Word(_) => None,
        })
        .collect();
    if slots.is_empty() {
        return true;
    }
    let values: Vec<Vec<String>> = slots
        .iter()
        .map(|slot| match &slot.kind {
            SlotKind::Number { min, .. } => vec![min.to_string()],
            SlotKind::Choice(options) => options.clone(),
        })
        .collect();
    // The slots are tried together: `{a:foo|up} {b:bar|down}` runs as "up down", though
    // neither slot's first word is a key. A trigger with more combinations than are tried is
    // not searched here; the list asks the matcher about it (`row_that_runs`).
    // Too many to multiply is more than are tried.
    let combinations = values
        .iter()
        .try_fold(1usize, |n, v| n.checked_mul(v.len()))
        .unwrap_or(usize::MAX);
    if combinations == 0 {
        return false;
    }
    if combinations > PluginRegistry::MOST_TRIED {
        return true;
    }
    (0..combinations).any(|mut n| {
        let filled: Vec<(String, String)> = slots
            .iter()
            .zip(&values)
            .map(|(slot, options)| {
                let value = options[n % options.len()].clone();
                n /= options.len();
                (slot.name.clone(), value)
            })
            .collect();
        resolve_slots(&action.steps, &filled).is_some()
    })
}


struct ProbeTrigger {
    plugin_id: String,
    action_id: String,
    require_payload: bool,
    parts: Vec<TriggerPart>,
}

/// What the list says to the matcher in the places a trigger leaves open, worked out from
/// every trigger that could match in the window.
struct ListProbes {
    /// Words to follow a trigger that takes some: a word that is in no trigger.
    payload: String,
    /// Every parsed trigger that could match in this window, with its owning action and
    /// payload requirement, used to find numbers named by triggers of other actions that can
    /// compete with the one being checked.
    triggers: Vec<ProbeTrigger>,
}

impl ListProbes {
    fn of(eligible: &[(&PluginSpec, &PluginAction)]) -> Self {
        let mut words: Vec<String> = Vec::new();
        let triggers: Vec<ProbeTrigger> = eligible
            .iter()
            .flat_map(|(plugin, action)| {
                action.triggers.iter().filter_map(move |t| {
                    parse_trigger(t)
                        .ok()
                        .filter(|parts| !parts.is_empty())
                        .map(|parts| ProbeTrigger {
                            plugin_id: plugin.id.clone(),
                            action_id: action.id.clone(),
                            require_payload: action.require_payload,
                            parts,
                        })
                })
            })
            .collect();
        for trigger in &triggers {
            for part in &trigger.parts {
                match part {
                    TriggerPart::Word(w) => words.push(w.to_lowercase()),
                    TriggerPart::Slot(slot) => {
                        if let SlotKind::Choice(options) = &slot.kind {
                            words.extend(options.iter().map(|o| o.to_lowercase()));
                        }
                    }
                }
            }
        }
        let payload = (0u32..)
            .map(|i| format!("zq{i}"))
            .find(|w| !words.contains(w))
            .unwrap_or_default();
        Self { payload, triggers }
    }

    /// For each slot of `parts`, the numeric probes `(value, spoken)` named by eligible
    /// triggers of other actions that can compete with `parts`.
    fn numbers_for(
        &self,
        plugin_id: &str,
        action_id: &str,
        require_payload: bool,
        parts: &[TriggerPart],
    ) -> Vec<Vec<(u64, String)>> {
        let slot_count = parts
            .iter()
            .filter(|p| matches!(p, TriggerPart::Slot(_)))
            .count();
        let mut per_slot: Vec<Vec<(u64, String)>> = vec![Vec::new(); slot_count];
        for other in &self.triggers {
            // Another trigger on the same action still runs this action, so it cannot shadow
            // `parts` and must not inflate its probe combinations.
            if other.plugin_id == plugin_id && other.action_id == action_id {
                continue;
            }
            if let Some(found) = competing_number_probes(
                parts,
                require_payload,
                &other.parts,
                other.require_payload,
            ) {
                for (slot_idx, probe) in found {
                    per_slot[slot_idx].push(probe);
                }
            }
        }
        per_slot
    }
}

/// Parses a non-empty ASCII-digit token as `u64`, matching [`spoken_number`] (which rejects
/// signed forms such as `"+5"`).
fn ascii_digits_u64(word: &str) -> Option<u64> {
    (!word.is_empty() && word.bytes().all(|b| b.is_ascii_digit()))
        .then(|| word.parse::<u64>().ok())
        .flatten()
}

/// Reads a whole number from a run of literal trigger words at the start of `parts`: either
/// digits (`"25"`) or English words (`"five"`, `"twenty five"`), as the matcher does. Returns
/// `(value, words_used, spoken_text)`.
fn leading_literal_number(parts: &[TriggerPart]) -> Option<(u64, usize, String)> {
    let TriggerPart::Word(first) = parts.first()? else {
        return None;
    };
    if let Some(v) = ascii_digits_u64(first) {
        return Some((v, 1, first.clone()));
    }
    let run: Vec<&str> = parts
        .iter()
        .map_while(|p| match p {
            TriggerPart::Word(w) => Some(w.as_str()),
            TriggerPart::Slot(_) => None,
        })
        .collect();
    let (v, used) = number_from_words(run.iter().copied())?;
    Some((v, used, run[..used].join(" ")))
}

fn single_word_number(word: &str) -> Option<u64> {
    ascii_digits_u64(word)
        .or_else(|| number_from_words(std::iter::once(word)).map(|(v, _)| v))
}

/// If `other` can match an utterance generated from `parts`, returns the numeric probes
/// `(slot_index, (value, spoken))` that `other` contributes to `parts`'s number slots.
///
/// `other` must use up all of its parts. It may end inside `parts`, where it matches the
/// start of the utterance and takes the remaining words, so it competes only when it has at
/// least as many parts (see [`trigger_rank`]). A longer trigger cannot match the unused
/// payload word `row_that_runs` appends.
fn competing_number_probes(
    parts: &[TriggerPart],
    require_payload: bool,
    other: &[TriggerPart],
    other_require_payload: bool,
) -> Option<Vec<(usize, (u64, String))>> {
    let mut pi = 0;
    let mut oi = 0;
    let mut slot_idx = 0;
    let mut found: Vec<(usize, (u64, String))> = Vec::new();

    while pi < parts.len() && oi < other.len() {
        match (&parts[pi], &other[oi]) {
            (TriggerPart::Word(w), TriggerPart::Word(ow)) => {
                if w != ow {
                    return None;
                }
                pi += 1;
                oi += 1;
            }
            (TriggerPart::Word(w), TriggerPart::Slot(oslot)) => match &oslot.kind {
                SlotKind::Choice(opts) => {
                    if !opts.iter().any(|o| o.to_lowercase() == *w) {
                        return None;
                    }
                    pi += 1;
                    oi += 1;
                }
                SlotKind::Number { min, max } => {
                    let (val, used, _) = leading_literal_number(&parts[pi..])?;
                    if !(*min..=*max).contains(&val) {
                        return None;
                    }
                    pi += used;
                    oi += 1;
                }
            },
            (TriggerPart::Slot(slot), other_part) => {
                match (&slot.kind, other_part) {
                    (SlotKind::Choice(opts), TriggerPart::Word(ow)) => {
                        if !opts.iter().any(|o| o.to_lowercase() == *ow) {
                            return None;
                        }
                        pi += 1;
                        oi += 1;
                    }
                    (SlotKind::Choice(opts), TriggerPart::Slot(oslot)) => match &oslot.kind {
                        SlotKind::Choice(oopts) => {
                            if !opts
                                .iter()
                                .any(|o| oopts.iter().any(|oo| o.to_lowercase() == oo.to_lowercase()))
                            {
                                return None;
                            }
                            pi += 1;
                            oi += 1;
                        }
                        SlotKind::Number { min, max } => {
                            let overlaps = opts.iter().any(|o| {
                                single_word_number(o)
                                    .is_some_and(|v| (*min..=*max).contains(&v))
                            });
                            if !overlaps {
                                return None;
                            }
                            pi += 1;
                            oi += 1;
                        }
                    },
                    (SlotKind::Number { min, max }, TriggerPart::Word(_)) => {
                        let (val, used, spoken) = leading_literal_number(&other[oi..])?;
                        if !(*min..=*max).contains(&val) {
                            return None;
                        }
                        found.push((slot_idx, (val, spoken)));
                        pi += 1;
                        oi += used;
                    }
                    (SlotKind::Number { min, max }, TriggerPart::Slot(oslot)) => match &oslot.kind {
                        SlotKind::Number {
                            min: omin,
                            max: omax,
                        } => {
                            if *min > *omax || *omin > *max {
                                return None;
                            }
                            if (*min..=*max).contains(omin) {
                                found.push((slot_idx, (*omin, omin.to_string())));
                            }
                            if *omax != u64::MAX && (*min..=*max).contains(omax) {
                                found.push((slot_idx, (*omax, omax.to_string())));
                            }
                            pi += 1;
                            oi += 1;
                        }
                        SlotKind::Choice(oopts) => {
                            let mut any = false;
                            for o in oopts {
                                if let Some(val) = single_word_number(o) {
                                    if (*min..=*max).contains(&val) {
                                        found.push((slot_idx, (val, o.to_lowercase())));
                                        any = true;
                                    }
                                }
                            }
                            if !any {
                                return None;
                            }
                            pi += 1;
                            oi += 1;
                        }
                    },
                }
                slot_idx += 1;
            }
        }
    }

    if oi != other.len() {
        return None;
    }
    // When `other` uses up all of `parts`, trailing words exist for its payload only if the
    // listed action itself takes a payload.
    if pi == parts.len() {
        return (!other_require_payload || require_payload).then_some(found);
    }
    // `other` ended inside `parts`, so `parts[pi..]` supplies trailing words; `other` can
    // only outrank `parts` when it has at least as many parts (`trigger_rank`).
    (other.len() >= parts.len()).then_some(found)
}

/// Where a trigger stands among the matcher's candidates: longest first (most words, then
/// most letters), a slot counting as one word and no letters. Sorting by it is stable, so
/// equal triggers keep pack order and then action order.
fn trigger_rank(parts: &[TriggerPart]) -> std::cmp::Reverse<(usize, usize)> {
    let letters: usize = parts
        .iter()
        .map(|p| match p {
            TriggerPart::Word(w) => w.len(),
            TriggerPart::Slot(_) => 0,
        })
        .sum();
    std::cmp::Reverse((parts.len(), letters))
}

/// How a trigger of `action` is said, for the list: its words, with what the speaker supplies
/// as values. A number slot with a range says the range, since a number outside it runs
/// nothing.
fn spoken_command(action: &PluginAction, parts: &[TriggerPart]) -> SpokenCommand {
    let mut spoken: Vec<SpokenPart> = parts
        .iter()
        .map(|p| match p {
            TriggerPart::Word(w) => SpokenPart::Word(w.clone()),
            TriggerPart::Slot(slot) => SpokenPart::Value(match &slot.kind {
                SlotKind::Number { min: 0, max: u64::MAX } => "number".to_string(),
                SlotKind::Number { min, max } => format!("number {min}-{max}"),
                SlotKind::Choice(options) => options.join("|"),
            }),
        })
        .collect();
    if action.require_payload {
        spoken.push(SpokenPart::Value("text".to_string()));
    }
    SpokenCommand {
        parts: spoken,
        does: action.label.clone(),
    }
}

/// True if the action uses slots and `steps` (already resolved for one trigger) still hold a
/// `{{name}}` that is not one of the executors' own placeholders. That is the same condition
/// [`trigger_problems`] reports, so a trigger it calls "left out" really is: whether the
/// name is a slot of another trigger or of none (`{{line}}` where the slot is `n`).
///
/// An action with no slots is not checked: its templates may hold a literal `{{something}}`.
fn leaves_a_slot_unfilled(action: &PluginAction, steps: &[ActionStep]) -> bool {
    let unfilled = steps
        .iter()
        .filter_map(step_template)
        .flat_map(placeholder_names)
        .any(|n| !RESERVED_SLOT_NAMES.contains(&n));
    unfilled && action_uses_slots(action)
}

fn slot_names(parts: &[TriggerPart]) -> Vec<&str> {
    parts
        .iter()
        .filter_map(|p| match p {
            TriggerPart::Slot(s) => Some(s.name.as_str()),
            TriggerPart::Word(_) => None,
        })
        .collect()
}

/// A trigger matched against an utterance.
struct TriggerMatch<'a> {
    /// What was said after the trigger.
    rest: &'a str,
    /// Each slot's name and value, in trigger order.
    slots: Vec<(String, String)>,
    /// The first word was heard as one of its [`FIRST_WORD_ALIASES`].
    via_alias: bool,
}

/// Matches a parsed trigger against the first words of `input`, ignoring case and the
/// punctuation in [`is_word_separator`], whole words only ("googled" never matches "google").
/// A slot takes the word or words its type accepts. The rest of the original `input` after the
/// trigger is returned with leading separators trimmed and its own capitalization kept:
/// `("Insert, To Do, Test the Card.", "insert to-do")` → `"Test the Card."`.
///
/// With `allow_alias`, the first word of a trigger of two or more parts may also be heard as
/// one of its [`FIRST_WORD_ALIASES`]. `via_alias` says whether that happened; `match_pass` then
/// decides if words after the trigger are allowed (only for an action that requires a
/// payload). "Made this concise." matches "make this concise"; "Made this concise for the
/// client." does not.
fn match_trigger<'a>(
    input: &'a str,
    parts: &[TriggerPart],
    allow_alias: bool,
) -> Option<TriggerMatch<'a>> {
    if parts.is_empty() {
        return None; // a trigger of only punctuation would match everything
    }
    let said = words_with_ends(input);
    let mut at = 0; // index into `said`
    let mut via_alias = false;
    let mut slots = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let (heard, _) = *said.get(at)?;
        match part {
            TriggerPart::Word(want) => {
                let heard = heard.to_lowercase();
                if heard != *want {
                    let alias = allow_alias
                        && i == 0
                        && parts.len() >= 2
                        && first_word_alias(&heard) == Some(want.as_str());
                    if !alias {
                        return None;
                    }
                    via_alias = true;
                }
                at += 1;
            }
            TriggerPart::Slot(slot) => match &slot.kind {
                SlotKind::Number { min, max } => {
                    let (value, used) = spoken_number(input, &said[at..])?;
                    if value < *min || value > *max {
                        return None;
                    }
                    slots.push((slot.name.clone(), value.to_string()));
                    at += used;
                }
                SlotKind::Choice(options) => {
                    let heard = heard.to_lowercase();
                    let option = options.iter().find(|o| o.to_lowercase() == heard)?;
                    slots.push((slot.name.clone(), option.clone()));
                    at += 1;
                }
            },
        }
    }
    let end = said[at - 1].1;
    let rest = input[end..].trim_start_matches(is_word_separator);
    Some(TriggerMatch {
        rest,
        slots,
        via_alias,
    })
}

/// Reads a whole number from the start of `words` (the words of `input`, with their end
/// offsets). Returns the value and how many words it took.
///
/// Two forms, never mixed:
/// - digits: "240". Whisper writes thousands with a comma, and the comma splits words, so
///   "1,240" arrives as "1" and "240"; a three-digit word straight after a comma is joined on.
/// - English words: "seven", "twenty three", "two hundred and forty", "three thousand".
///
/// Decimals are not numbers here: "1.5" is the words "1" and "5" and reads as 1, leaving "5"
/// for the caller to reject, and ".5" reads as nothing. Nor are digit-by-digit readings
/// ("two four zero") or ordinals ("third").
fn spoken_number(input: &str, words: &[(&str, usize)]) -> Option<(u64, usize)> {
    let (first, first_end) = *words.first()?;
    if first.bytes().all(|b| b.is_ascii_digit()) {
        // ".5" is a decimal, not the number 5: the point is a word separator, so only the
        // original text shows it. ("240." and "1,240" are unaffected: the point there
        // follows the digits.)
        if input[..first_end - first.len()].ends_with('.') {
            return None;
        }
        let mut digits = first.to_string();
        let mut used = 1;
        let mut prev_end = first_end;
        // "1,240" and "1,240,000": only groups of exactly three digits, only after a comma.
        if first.len() <= 3 {
            while let Some(&(next, next_end)) = words.get(used) {
                let gap = &input[prev_end..next_end - next.len()];
                if gap != "," || next.len() != 3 || !next.bytes().all(|b| b.is_ascii_digit()) {
                    break;
                }
                digits.push_str(next);
                used += 1;
                prev_end = next_end;
            }
        }
        return digits.parse::<u64>().ok().map(|v| (v, used));
    }
    number_from_words(words.iter().map(|(w, _)| *w))
}

/// What a number word contributes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NumberWord {
    /// 1 to 9.
    Unit(u64),
    /// 10 to 19.
    Teen(u64),
    /// 20, 30, … 90.
    Tens(u64),
    Hundred,
    Thousand,
    And,
}

fn number_word(word: &str) -> Option<NumberWord> {
    use NumberWord::*;
    Some(match word {
        "one" => Unit(1),
        "two" => Unit(2),
        "three" => Unit(3),
        "four" => Unit(4),
        "five" => Unit(5),
        "six" => Unit(6),
        "seven" => Unit(7),
        "eight" => Unit(8),
        "nine" => Unit(9),
        "ten" => Teen(10),
        "eleven" => Teen(11),
        "twelve" => Teen(12),
        "thirteen" => Teen(13),
        "fourteen" => Teen(14),
        "fifteen" => Teen(15),
        "sixteen" => Teen(16),
        "seventeen" => Teen(17),
        "eighteen" => Teen(18),
        "nineteen" => Teen(19),
        "twenty" => Tens(20),
        "thirty" => Tens(30),
        "forty" => Tens(40),
        "fifty" => Tens(50),
        "sixty" => Tens(60),
        "seventy" => Tens(70),
        "eighty" => Tens(80),
        "ninety" => Tens(90),
        "hundred" => Hundred,
        "thousand" => Thousand,
        "and" => And,
        _ => return None,
    })
}

/// Reads an English cardinal below one million from the start of `words`, taking as many
/// words as form one number: "twenty three files" is 23 from two words. Returns the value and
/// the number of words taken, or `None` if the first word starts no number.
fn number_from_words<'a>(words: impl Iterator<Item = &'a str>) -> Option<(u64, usize)> {
    use NumberWord::*;
    let words: Vec<String> = words.map(str::to_lowercase).collect();
    if words.first().map(String::as_str) == Some("zero") {
        return Some((0, 1));
    }
    let mut total = 0u64; // thousands already closed off
    let mut group = 0u64; // the hundreds, tens and units being built
    let mut used = 0;
    let mut last: Option<NumberWord> = None;
    let mut had_thousand = false;
    for (i, word) in words.iter().enumerate() {
        let Some(kind) = number_word(word) else { break };
        // Each word must be able to follow the one before it.
        let fresh = matches!(last, None | Some(Hundred) | Some(Thousand) | Some(And));
        let ok = match kind {
            Unit(_) => fresh || matches!(last, Some(Tens(_))),
            Teen(_) | Tens(_) => fresh,
            Hundred => matches!(last, Some(Unit(_))) && group < 10,
            Thousand => group > 0 && !had_thousand && !matches!(last, Some(And)),
            // "and" only joins: after "hundred" or "thousand", before more of the number.
            And => {
                matches!(last, Some(Hundred) | Some(Thousand))
                    && words.get(i + 1).and_then(|w| number_word(w)).is_some_and(|next| {
                        matches!(next, Unit(_) | Teen(_) | Tens(_))
                    })
            }
        };
        if !ok {
            break;
        }
        match kind {
            Unit(v) | Teen(v) | Tens(v) => group += v,
            Hundred => group *= 100,
            Thousand => {
                total = group * 1000;
                group = 0;
                had_thousand = true;
            }
            And => {}
        }
        last = Some(kind);
        used = i + 1;
    }
    (used > 0).then_some((total + group, used))
}

/// Puts slot values into the steps that take them: `{{name}}` in `send_keys`, `paste_template`
/// and `open_url` (percent-encoded there). Other placeholders are left for the executors.
///
/// Returns `None` if a keystroke built from a slot is not a chord `parse_chord` accepts, so
/// the trigger does not match: the executors skip an unparseable chord silently, and the
/// action would otherwise run without it.
fn resolve_slots(steps: &[ActionStep], slots: &[(String, String)]) -> Option<Vec<ActionStep>> {
    if slots.is_empty() {
        return Some(steps.to_vec());
    }
    let fill = |text: &str, encode: bool| {
        let mut out = text.to_string();
        for (name, value) in slots {
            let value = if encode { percent_encode_query(value) } else { value.clone() };
            out = out.replace(&format!("{{{{{name}}}}}"), &value);
        }
        out
    };
    steps
        .iter()
        .map(|step| {
            Some(match step {
                ActionStep::SendKeys { keys } => {
                    let filled = fill(keys, false);
                    if filled != *keys && crate::ports::parse_chord(&filled).is_none() {
                        return None;
                    }
                    ActionStep::SendKeys { keys: filled }
                }
                ActionStep::PasteTemplate { template } => ActionStep::PasteTemplate {
                    template: fill(template, false),
                },
                ActionStep::OpenUrl { template } => ActionStep::OpenUrl {
                    template: fill(template, true),
                },
                other => other.clone(),
            })
        })
        .collect()
}

/// Words Whisper writes for the first word of a spoken command, as `(heard, meant)`. Kept short
/// and explicit on purpose (no fuzzy matching); see `match_trigger` for where they apply.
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
    fn selection_actions_never_match_in_a_shell_window_of_its_own() {
        let reg = default_registry();
        for process in ["powershell.exe", "pwsh.exe", "cmd.exe", "PowerShell.exe"] {
            // The classic console host: an ordinary app by kind, a terminal for Ctrl+C.
            let mut shell = notepad_ctx(false);
            shell.process_name = process.into();
            shell.window_title = "Windows PowerShell".into();
            assert!(reg.match_intent("Fix grammar.", &shell).is_none(), "{process}");
            assert!(reg.match_command("Fix grammar.", &shell).is_none(), "{process}");
            // Commands that do not read the selection still run there.
            assert!(reg.match_command("google rust traits", &shell).is_some(), "{process}");
        }
        // An ordinary app is not caught by the name check.
        assert!(reg.match_intent("Fix grammar.", &notepad_ctx(false)).is_some());

        // Trying it in Settings gives the terminal reason, not "no command matches".
        let window = TryWindow {
            process: "powershell.exe".to_string(),
            title: String::new(),
            text_field: false,
            terminal: false,
        };
        let tried = reg.try_words("fix grammar", &window).command_key;
        assert!(tried.plan.is_none());
        assert!(
            tried.why_not.iter().any(|w| w.contains("do not run in a terminal")),
            "{:?}",
            tried.why_not
        );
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
    fn a_misheard_first_word_takes_a_payload_only_when_the_action_requires_one() {
        let spec: PluginSpec = toml::from_str(
            r#"
id = "notes"
label = "Notes"
[[actions]]
id = "make_note"
label = "Make Note"
triggers = ["make note"]
require_payload = true
allow_in_editable = true
steps = [{ kind = "paste_payload" }]
[[actions]]
id = "fix_list"
label = "Fix List"
triggers = ["fix list"]
require_payload = false
allow_in_editable = true
steps = [{ kind = "paste_payload" }]
"#,
        )
        .expect("valid spec");
        let reg = PluginRegistry::from_specs(vec![spec]);
        let notepad = notepad_ctx(false);

        // Requires a payload: the alias may be followed by one, capitals kept. Both keys agree.
        for plan in [
            reg.match_intent("Made note, call Priya on Monday.", &notepad),
            reg.match_command("Made note, call Priya on Monday.", &notepad),
        ] {
            let plan = plan.expect("made note + payload");
            assert_eq!(plan.action_id, "make_note");
            assert_eq!(plan.payload, "call Priya on Monday");
        }
        // ...but still never without one, and the rest of the trigger must still match.
        assert!(reg.match_intent("Made note.", &notepad).is_none());
        assert!(reg.match_intent("Made notes on the call.", &notepad).is_none());

        // Does not require a payload: whole utterance only, as before, on both keys.
        assert_eq!(
            reg.match_intent("Fixed list.", &notepad).map(|p| p.action_id),
            Some("fix_list".to_string())
        );
        assert!(reg.match_intent("Fixed list of open bugs.", &notepad).is_none());
        assert!(reg.match_command("Fixed list of open bugs.", &notepad).is_none());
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

    fn parts(trigger: &str) -> Vec<TriggerPart> {
        parse_trigger(trigger).unwrap_or_else(|e| panic!("{trigger}: {e}"))
    }

    fn word(w: &str) -> TriggerPart {
        TriggerPart::Word(w.to_string())
    }

    #[test]
    fn a_plan_says_which_steps_need_the_app_in_front_and_what_text_can_be_recovered() {
        let reg = default_registry();
        let needs = |p: &ExecutionPlan| -> Vec<bool> {
            (0..p.steps.len())
                .map(|i| p.step_sends_input(i))
                .collect()
        };

        // Go to Line: keys, wait, paste, Enter. Every input step is guarded, the wait is not.
        // It has no payload (the number is a slot), so there is nothing to copy at any point.
        let goto = reg
            .match_command("go to line 240", &vscode_ctx())
            .expect("go to line");
        assert_eq!(needs(&goto), [true, false, true, true]);
        for i in 0..=goto.steps.len() {
            assert_eq!(goto.text_to_recover(i), None, "step {i}");
        }

        // A search with a payload: the payload can be handed over until its paste has run.
        let search = reg
            .match_command("search workspace retry backoff", &vscode_ctx())
            .expect("search workspace");
        let paste_at = search
            .steps
            .iter()
            .position(|s| {
                matches!(
                    s,
                    ActionStep::PastePayload | ActionStep::PasteTemplate { .. }
                )
            })
            .expect("a paste step");
        assert_eq!(search.text_to_recover(0), Some("retry backoff"));
        assert_eq!(search.text_to_recover(paste_at), Some("retry backoff"));
        assert_eq!(search.text_to_recover(paste_at + 1), None);
        assert!(search.step_sends_input(0));
        assert_eq!(search.step_target(0), StepTarget::StartApp);
        assert!(search.needs_start_app_at_entry());

        // A one-key command has nothing to copy.
        let pause = reg
            .match_command("pause", &yt_ctx(false))
            .expect("pause");
        assert_eq!(needs(&pause), [true]);
        assert_eq!(pause.text_to_recover(0), None);

        // Enter that will not be pressed needs nothing; steps after a page is opened are
        // meant for the page, so they are not held to the app the command started in.
        let plan = |steps: Vec<ActionStep>, auto: bool| ExecutionPlan {
            plugin_id: "p".into(),
            plugin_label: "P".into(),
            action_id: "a".into(),
            action_label: "A".into(),
            payload: "words".into(),
            effective_auto_submit: auto,
            steps,
        };
        let keys = || ActionStep::SendKeys { keys: "/".into() };
        let open = || ActionStep::OpenUrl {
            template: "https://example.com/?q={{query}}".into(),
        };
        assert_eq!(needs(&plan(vec![ActionStep::PressEnter], false)), [false]);
        assert_eq!(needs(&plan(vec![ActionStep::PressEnter], true)), [true]);
        assert_eq!(
            needs(&plan(
                vec![keys(), open(), keys(), ActionStep::PastePayload],
                true
            )),
            [true, false, true, true]
        );
        // Out of range is simply "no".
        assert!(!plan(vec![keys()], true).step_sends_input(5));
        // No paste step at all: nothing would have used the payload.
        assert_eq!(plan(vec![keys(), open()], true).text_to_recover(0), None);
    }

    #[test]
    fn each_step_knows_which_app_it_is_meant_for() {
        let keys = || ActionStep::SendKeys { keys: "k".into() };
        let open = || ActionStep::OpenUrl {
            template: "https://example.com/".into(),
        };
        let focus = || ActionStep::FocusApp {
            processes: vec!["ms-teams.exe".into()],
            window_title_contains: vec![],
        };
        let wait_for = || ActionStep::WaitForWindow {
            processes: vec!["chrome.exe".into()],
            window_title_contains: vec![],
            timeout_ms: 3000,
        };
        let plan = |steps: Vec<ActionStep>| ExecutionPlan {
            plugin_id: "p".into(),
            plugin_label: "P".into(),
            action_id: "a".into(),
            action_label: "A".into(),
            payload: String::new(),
            effective_auto_submit: true,
            steps,
        };
        let targets = |p: &ExecutionPlan| -> Vec<StepTarget> {
            (0..p.steps.len()).map(|i| p.step_target(i)).collect()
        };
        use StepTarget::*;

        // Switch to the app, press its key, come back, then a key for where we started.
        let p = plan(vec![focus(), keys(), ActionStep::RestoreFocus, keys()]);
        assert_eq!(targets(&p), [StartApp, Named(0), Named(0), Origin]);
        // Nothing is sent to the app the command was spoken in, so the command does not
        // need that app still in front when it starts...
        let mute = plan(vec![focus(), keys(), ActionStep::RestoreFocus]);
        assert!(!mute.needs_start_app_at_entry());
        assert!(mute.restores_focus());
        // ...unlike one that types there first.
        assert!(plan(vec![keys(), focus(), keys()]).needs_start_app_at_entry());
        // A page opener sends no input at all.
        assert!(!plan(vec![open()]).needs_start_app_at_entry());
        assert!(!plan(vec![open()]).restores_focus());

        // After a page is opened nobody knows who is in front, until a step says.
        let p = plan(vec![keys(), open(), keys(), wait_for(), keys()]);
        assert_eq!(targets(&p), [StartApp, StartApp, Unknown, Unknown, Named(3)]);
    }

    #[test]
    fn steps_that_cannot_run_as_written_leave_the_action_out() {
        let pack = |steps: &str| -> PluginSpec {
            toml::from_str(&format!(
                r#"
id = "t"
label = "T"

[[actions]]
id = "a"
label = "A"
triggers = ["do the thing"]
allow_in_editable = true
require_payload = false
steps = [{steps}]
"#
            ))
            .expect("valid pack")
        };
        let problem = |steps: &str| step_problems(&pack(steps)).pop();
        let runs = |steps: &str| {
            PluginRegistry::from_specs(vec![pack(steps)])
                .match_command("do the thing", &vscode_ctx())
                .is_some()
        };

        // The pack itself is fine: with ordinary steps it runs. (So a "does not run"
        // below is down to the steps.)
        assert!(runs(r#"{ kind = "send_keys", keys = "/" }"#));

        // Input after a page is opened has no known recipient.
        let typed_after_open = r#"{ kind = "open_url", template = "https://example.com/" }, { kind = "wait_ms", ms = 500 }, { kind = "send_keys", keys = "/" }"#;
        let why = problem(typed_after_open).expect("a problem");
        assert!(why.contains("action t.a left out"), "{why}");
        assert!(why.contains("step 3") && why.contains("wait_for_window"), "{why}");
        assert!(!runs(typed_after_open));
        // Enter counts even though this action does not submit by default.
        let enter_after_open = r#"{ kind = "open_url", template = "https://example.com/" }, { kind = "press_enter" }"#;
        assert!(problem(enter_after_open).is_some());
        // Naming the recipient makes it runnable.
        let waited = r#"{ kind = "open_url", template = "https://example.com/" }, { kind = "wait_for_window", processes = ["chrome.exe"] }, { kind = "send_keys", keys = "/" }"#;
        assert_eq!(problem(waited), None);
        assert!(runs(waited));
        // The default timeout applies when none is given.
        assert!(matches!(
            pack(waited).actions[0].steps[1],
            ActionStep::WaitForWindow { timeout_ms: 3000, .. }
        ));

        // A focus step that names nothing would mean "whatever is on top".
        let nameless = r#"{ kind = "focus_app" }, { kind = "send_keys", keys = "k" }"#;
        let why = problem(nameless).expect("a problem");
        assert!(why.contains("step 1 names no app"), "{why}");
        assert!(!runs(nameless));
        assert!(problem(r#"{ kind = "wait_for_window", timeout_ms = 100 }"#).is_some());
        // A blank entry names nothing: every title contains "".
        assert!(problem(r#"{ kind = "focus_app", window_title_contains = [""] }"#).is_some());
        let blank_wait = r#"{ kind = "open_url", template = "https://example.com/" }, { kind = "wait_for_window", processes = [" "], window_title_contains = [""] }, { kind = "send_keys", keys = "/" }"#;
        assert!(problem(blank_wait).expect("a problem").contains("names no app"));
        assert!(!runs(blank_wait));

        // Selection editing happens in the app you are in; the daemon never runs the
        // other steps of such an action, so it cannot be aimed at another app.
        let cross_app_edit = r#"{ kind = "focus_app", processes = ["notepad.exe"] }, { kind = "read_selection" }, { kind = "llm_transform", system_prompt = "Shorten." }"#;
        let why = problem(cross_app_edit).expect("a problem");
        assert!(why.contains("cannot be combined"), "{why}");
        assert!(!runs(cross_app_edit));

        // A command that waits for another app is whole-utterance too, like one that
        // switches to it.
        let reg = PluginRegistry::from_specs(vec![pack(waited)]);
        assert!(reg.match_command("do the thing", &vscode_ctx()).is_some());
        assert!(reg.match_command("do the thing tomorrow", &vscode_ctx()).is_none());
        assert!(reg.match_intent("do the thing tomorrow", &vscode_ctx()).is_none());

        // By title alone is a name.
        assert_eq!(
            problem(r#"{ kind = "focus_app", window_title_contains = ["Meeting"] }"#),
            None
        );
    }

    #[test]
    fn the_built_in_meeting_commands_run_from_any_app() {
        let reg = default_registry();
        for ctx in [vscode_ctx(), yt_ctx(false), yt_ctx(true)] {
            let plan = reg
                .match_intent("Mute Teams.", &ctx)
                .expect("mute teams on the dictation key");
            assert_eq!(plan.method_name(), "plugin:zz-meetings:teams_mute");
            assert_eq!(
                plan.steps.first(),
                Some(&ActionStep::FocusApp {
                    processes: vec!["ms-teams.exe".into(), "Teams.exe".into()],
                    window_title_contains: vec![],
                })
            );
            // It sends nothing to the app it was spoken in, and comes back afterwards.
            assert!(!plan.needs_start_app_at_entry());
            assert!(plan.restores_focus());
            assert_eq!(plan.step_target(2), StepTarget::Named(0));
            assert_eq!(plan.text_to_recover(0), None);
        }
        // A sentence that only starts with a trigger is not the command, on either key:
        // these act in an app the user is not looking at.
        for said in [
            "Teams video call moved to Friday",
            "Mute Teams notifications for me",
            "Teams camera is broken again",
            "Zoom video quality was poor today",
            "Mute zoom when the dog barks",
        ] {
            for ctx in [vscode_ctx(), yt_ctx(false)] {
                assert!(reg.match_intent(said, &ctx).is_none(), "{said:?}");
                assert!(
                    reg.match_command(said, &ctx)
                        .is_none_or(|p| p.plugin_id != "zz-meetings"),
                    "{said:?}"
                );
            }
        }
        // Every action of the pack switches apps, so the rule covers all of them.
        let pack = reg
            .plugins()
            .iter()
            .find(|p| p.id == "zz-meetings")
            .expect("the meetings pack");
        assert!(pack.actions.iter().all(|a| !a.require_payload
            && matches!(a.steps.first(), Some(ActionStep::FocusApp { .. }))));

        let zoom = reg
            .match_command("zoom mute", &vscode_ctx())
            .expect("zoom mute");
        assert_eq!(zoom.method_name(), "plugin:zz-meetings:zoom_mute");
        // YouTube's own one-word "mute" is untouched.
        let yt = reg.match_command("mute", &yt_ctx(false)).expect("mute");
        assert_eq!(yt.plugin_id, "youtube");
    }

    #[test]
    fn triggers_parse_into_words_and_slots() {
        // No braces: exactly the words, as before slots existed.
        assert_eq!(parts("Insert To-Do"), vec![word("insert"), word("to"), word("do")]);
        assert!(parts("...").is_empty());

        assert_eq!(
            parts("go to line {n:number}"),
            vec![
                word("go"),
                word("to"),
                word("line"),
                TriggerPart::Slot(Slot {
                    name: "n".into(),
                    kind: SlotKind::Number { min: 0, max: u64::MAX },
                }),
            ]
        );
        assert_eq!(
            parts("tab {n:number:1-8}")[1],
            TriggerPart::Slot(Slot {
                name: "n".into(),
                kind: SlotKind::Number { min: 1, max: 8 },
            })
        );
        assert_eq!(
            parts("scroll {way:Up|down}")[1],
            TriggerPart::Slot(Slot {
                name: "way".into(),
                kind: SlotKind::Choice(vec!["Up".into(), "down".into()]),
            })
        );
        // A slot is not a word to be said.
        assert_eq!(literal_words(&parts("tab {n:number}")), 1);
        assert_eq!(literal_words(&parts("go to line {n:number}")), 3);

        for bad in [
            "line {n}",                  // no type
            "line {n:numbr}",            // unknown type
            "line {n:number:9-1}",       // empty range
            "line {n:number:a-b}",       // not a range
            "line {:number}",            // no name
            "line {my-n:number}",        // bad name
            "line {payload:number}",     // name already means something in steps
            "from {n:number} to {n:number}", // same name twice
            "line{n:number}",            // not on its own
            "line {n:number}.",          // not on its own
            "turn {way:up|}",            // empty option
            "turn {way:up|far-down}",    // an option of two words
            "line {n:number",            // unclosed
        ] {
            assert!(parse_trigger(bad).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn numbers_are_read_as_digits_or_as_words() {
        let read = |text: &str| spoken_number(text, &words_with_ends(text));
        // Digits, and Whisper's comma for thousands (which the tokenizer splits).
        assert_eq!(read("240"), Some((240, 1)));
        assert_eq!(read("240."), Some((240, 1)));
        assert_eq!(read("1,240"), Some((1240, 2)));
        assert_eq!(read("1,240,000 rows"), Some((1_240_000, 3)));
        assert_eq!(read("7 files"), Some((7, 1)));
        // Only a comma joins, and only groups of three digits.
        assert_eq!(read("1, 240"), Some((1, 1)));
        assert_eq!(read("1 240"), Some((1, 1)));
        assert_eq!(read("12,34"), Some((12, 1)));
        assert_eq!(read("1240,500"), Some((1240, 1)));
        // A decimal is not a number here: only its whole part is read, and the rest is left.
        assert_eq!(read("1.5"), Some((1, 1)));
        // A leading point is a decimal too, however much space surrounds it.
        assert_eq!(read(".5"), None);
        let after_line = |text: &str| spoken_number(text, &words_with_ends(text)[1..]);
        assert_eq!(after_line("line .5"), None);
        assert_eq!(after_line("line 0.5"), Some((0, 1)));
        assert_eq!(after_line("line. 5"), Some((5, 1)));
        assert_eq!(after_line("line 240."), Some((240, 1)));

        // Words.
        assert_eq!(read("zero"), Some((0, 1)));
        assert_eq!(read("Seven"), Some((7, 1)));
        assert_eq!(read("nineteen"), Some((19, 1)));
        assert_eq!(read("twenty"), Some((20, 1)));
        assert_eq!(read("twenty-three"), Some((23, 2)));
        assert_eq!(read("two hundred"), Some((200, 2)));
        assert_eq!(read("two hundred and forty"), Some((240, 4)));
        assert_eq!(read("two hundred forty one"), Some((241, 4)));
        assert_eq!(read("three thousand"), Some((3000, 2)));
        assert_eq!(read("one thousand two hundred and forty"), Some((1240, 6)));
        assert_eq!(read("twelve thousand and five"), Some((12_005, 4)));
        assert_eq!(
            read("nine hundred ninety nine thousand nine hundred ninety nine"),
            Some((999_999, 9))
        );

        // It stops where the number stops.
        assert_eq!(read("twenty three files"), Some((23, 2)));
        assert_eq!(read("two hundred and done"), Some((200, 2)));
        assert_eq!(read("five and six"), Some((5, 1)));
        // Digit-by-digit readings and odd orders are not joined up.
        assert_eq!(read("two four zero"), Some((2, 1)));
        assert_eq!(read("twenty thirty"), Some((20, 1)));
        assert_eq!(read("nineteen two"), Some((19, 1)));
        assert_eq!(read("twenty one hundred"), Some((21, 2)));
        assert_eq!(read("two thousand three thousand"), Some((2003, 3)));

        // Not numbers.
        for text in ["", "line", "hundred", "thousand", "and five", "third", "2nd", "30%", "x2"] {
            assert_eq!(read(text), None, "{text:?}");
        }
    }

    fn vscode_ctx() -> TargetContext {
        TargetContext {
            // The editor has focus, so only `allow_in_editable` actions can run.
            focus_editable: true,
            ..app_ctx("Code.exe", "main.rs - vaak - Visual Studio Code")
        }
    }

    #[test]
    fn the_built_in_go_to_line_takes_a_number_and_nothing_else() {
        let reg = default_registry();
        let ctx = vscode_ctx();

        for (said, line) in [
            ("Go to line 240.", "240"),
            ("go to line 1,240", "1240"),
            ("Go to line two hundred and forty.", "240"),
            ("Jump to line seven", "7"),
            ("Go to, line 12!", "12"),
        ] {
            // Three words are said, so the dictation key takes it too.
            for plan in [reg.match_intent(said, &ctx), reg.match_command(said, &ctx)] {
                let plan = plan.unwrap_or_else(|| panic!("{said:?} should match"));
                assert_eq!((plan.plugin_id.as_str(), plan.action_id.as_str()), ("vscode", "goto_line"));
                assert_eq!(plan.payload, "", "{said:?}");
                assert!(plan.effective_auto_submit);
                // The plan is fully resolved: the executors see the number, not `{{n}}`.
                assert_eq!(
                    plan.steps,
                    vec![
                        ActionStep::SendKeys { keys: "Ctrl+G".into() },
                        ActionStep::WaitMs { ms: 90 },
                        ActionStep::PasteTemplate { template: line.into() },
                        ActionStep::PressEnter,
                    ],
                    "{said:?}"
                );
            }
        }

        // The whole utterance must be the command: anything after the number makes it a
        // sentence, and it is typed.
        for said in [
            "Go to line 240 of the contract and check it.",
            "Go to line 240 please",
            "Go to line 1.5", // a decimal leaves "5" over
            "Go to line .5",  // a decimal with no whole part
            "Go to line 0.5",
            "Go to line",
            "Go to line forty-ish",
            "Go to line number 240",
            "Go to the line 240",
        ] {
            let plan = reg.match_intent(said, &ctx);
            assert!(
                plan.as_ref().map_or(true, |p| p.action_id != "goto_line"),
                "{said:?} should not go to a line"
            );
            let plan = reg.match_command(said, &ctx);
            assert!(
                plan.as_ref().map_or(true, |p| p.action_id != "goto_line"),
                "{said:?} should not go to a line on the command key"
            );
        }

        // Only in VS Code.
        assert!(reg
            .match_command("go to line 240", &app_ctx("WINWORD.EXE", "Report - Word"))
            .is_none());
    }

    const SLOT_PACK: &str = r#"
id = "slots"
label = "Slots"

[[actions]]
id = "tab"
label = "Tab"
triggers = ["tab {n:number:1-8}"]
require_payload = false
steps = [{ kind = "send_keys", keys = "Ctrl+{{n}}" }]

[[actions]]
id = "scroll"
label = "Scroll"
triggers = ["scroll page {way:Up|down}"]
require_payload = false
steps = [{ kind = "send_keys", keys = "{{way}}" }]

[[actions]]
id = "zoom"
label = "Zoom"
triggers = ["set zoom {pct:number} {unit:percent|times}"]
require_payload = false
steps = [{ kind = "send_keys", keys = "Ctrl+{{pct}}" }]

[[actions]]
id = "issue"
label = "Open issue"
triggers = ["open issue {id:number} in {repo:core|docs}"]
require_payload = false
steps = [{ kind = "open_url", template = "https://example.com/{{repo}}/issues/{{id}}?q={{query}}" }]

[[actions]]
id = "note"
label = "Note on line"
triggers = ["note on line {n:number}"]
steps = [{ kind = "paste_template", template = "L{{n}}: {{payload}}" }]
"#;

    fn slot_registry() -> PluginRegistry {
        PluginRegistry::from_specs(vec![toml::from_str(SLOT_PACK).expect("valid slot pack")])
    }

    #[test]
    fn slot_values_are_resolved_into_the_plan() {
        let reg = slot_registry();
        let ctx = app_ctx("chrome.exe", "Example - Google Chrome");
        let keys = |said: &str| {
            reg.match_command(said, &ctx).map(|p| match &p.steps[0] {
                ActionStep::SendKeys { keys } => keys.clone(),
                other => panic!("unexpected step {other:?}"),
            })
        };

        // A number inside a chord, within its range, said either way.
        assert_eq!(keys("tab 3").as_deref(), Some("Ctrl+3"));
        assert_eq!(keys("Tab three.").as_deref(), Some("Ctrl+3"));
        assert_eq!(keys("tab 0"), None);
        assert_eq!(keys("tab 9"), None);
        assert_eq!(keys("tab twelve"), None);
        assert_eq!(keys("tab 3 please"), None);

        // A choice gives the word as the pack spells it, whatever case was heard.
        assert_eq!(keys("scroll page up").as_deref(), Some("Up"));
        assert_eq!(keys("Scroll page DOWN.").as_deref(), Some("down"));
        assert_eq!(keys("scroll page sideways"), None);
        assert_eq!(keys("scroll page"), None);

        // A keystroke built from a slot that is not a real chord is not sent as nothing:
        // the trigger does not match. ("Ctrl+150" is not a key; "Ctrl+5" is.)
        assert_eq!(keys("set zoom 150 percent"), None);
        assert_eq!(keys("set zoom 5 times").as_deref(), Some("Ctrl+5"));

        // Slots in a URL; `{{query}}` is still the executor's to fill.
        let plan = reg.match_command("open issue 1,204 in docs", &ctx).expect("issue");
        assert_eq!(
            plan.steps,
            vec![ActionStep::OpenUrl {
                template: "https://example.com/docs/issues/1204?q={{query}}".into()
            }]
        );

        // An action that asks for a payload keeps the words after its slots.
        let plan = reg.match_command("Note on line 12: check the retry.", &ctx).expect("note");
        assert_eq!(plan.payload, "check the retry");
        assert_eq!(
            plan.steps,
            vec![ActionStep::PasteTemplate { template: "L12: {{payload}}".into() }]
        );
        assert!(reg.match_command("note on line 12", &ctx).is_none());
    }

    #[test]
    fn a_slot_is_not_a_word_for_the_dictation_key() {
        let reg = slot_registry();
        let ctx = app_ctx("chrome.exe", "Example - Google Chrome");
        // "tab {n}" has one word to say, so like "pause" it needs the command key.
        assert!(reg.match_intent("tab 3", &ctx).is_none());
        assert!(reg.match_command("tab 3", &ctx).is_some());
        assert!(reg.looks_like_command_key_command("tab 3", &ctx));
        // Two words or more work on both.
        assert!(reg.match_intent("scroll page up", &ctx).is_some());
    }

    #[test]
    fn slot_mistakes_are_reported_and_only_that_trigger_is_left_out() {
        let spec: PluginSpec = toml::from_str(
            r#"
id = "p"
label = "P"

[[actions]]
id = "goto"
label = "Go to"
triggers = ["go to line {n:number}", "line {n:numbr}", "go to line"]
require_payload = false
steps = [{ kind = "paste_template", template = "{{n}}" }]

[[actions]]
id = "snippet"
label = "Snippet"
triggers = ["insert greeting"]
require_payload = false
steps = [{ kind = "paste_template", template = "Hello {{name}}, today is {{date}}" }]
"#,
        )
        .expect("valid pack");

        let problems = trigger_problems(&spec);
        assert_eq!(problems.len(), 2, "{problems:?}");
        // A malformed slot.
        assert!(problems[0].contains("\"line {n:numbr}\" of p.goto"), "{problems:?}");
        assert!(problems[0].contains("unknown type"), "{problems:?}");
        // A trigger that would leave `{{n}}` to be typed out.
        assert!(problems[1].contains("\"go to line\" of p.goto"), "{problems:?}");
        assert!(problems[1].contains("`{{n}}`"), "{problems:?}");
        // An action without slots may keep a literal `{{name}}` in its template, as before.

        let reg = PluginRegistry::from_specs(vec![spec]);
        let ctx = app_ctx("notepad.exe", "Notes - Notepad");
        assert!(reg.match_command("go to line 5", &ctx).is_some());
        assert!(reg.match_command("line 5", &ctx).is_none());
        assert!(reg.match_command("go to line", &ctx).is_none());

        // A placeholder that no trigger declares (`{{line}}` where the slot is `n`) is
        // reported the same way, and that trigger does not run either.
        let typo: PluginSpec = toml::from_str(
            r#"
id = "t"
label = "T"

[[actions]]
id = "goto"
label = "Go to"
triggers = ["go to line {n:number}"]
require_payload = false
steps = [{ kind = "paste_template", template = "{{line}}" }]
"#,
        )
        .expect("valid pack");
        let problems = trigger_problems(&typo);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("`{{line}}`"), "{problems:?}");
        assert!(PluginRegistry::from_specs(vec![typo])
            .match_command("go to line 5", &ctx)
            .is_none());

        // The literal `{{name}}` of the slot-free action is left for the executor.
        assert_eq!(
            reg.match_command("insert greeting", &ctx).expect("snippet").steps,
            vec![ActionStep::PasteTemplate {
                template: "Hello {{name}}, today is {{date}}".into()
            }]
        );
        // When every slotted trigger of an action is malformed, the action still uses slots:
        // its plain trigger is reported and does not run with `{{n}}` unfilled.
        let all_bad: PluginSpec = toml::from_str(
            r#"
id = "b"
label = "B"

[[actions]]
id = "goto"
label = "Go to"
triggers = ["go to line {n:numbr}", "jump to line n}", "go to line"]
require_payload = false
steps = [{ kind = "paste_template", template = "{{n}}" }]
"#,
        )
        .expect("valid pack");
        let problems = trigger_problems(&all_bad);
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[2].contains("\"go to line\" of b.goto"), "{problems:?}");
        let reg = PluginRegistry::from_specs(vec![all_bad]);
        for said in ["go to line", "go to line 5", "jump to line 5"] {
            assert!(reg.match_command(said, &ctx).is_none(), "{said:?}");
        }

        // The built-in packs have no such mistakes.
        for plugin in default_registry().plugins() {
            assert_eq!(trigger_problems(plugin), Vec::<String>::new());
            assert_eq!(step_problems(plugin), Vec::<String>::new());
        }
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

    fn said(commands: &[SpokenCommand]) -> Vec<String> {
        commands.iter().map(SpokenCommand::spoken).collect()
    }

    /// A listed command, said with a value in each place that takes one.
    fn sample_utterance(command: &SpokenCommand) -> String {
        command
            .parts
            .iter()
            .map(|p| match p {
                SpokenPart::Word(w) => w.clone(),
                SpokenPart::Value(v) if v == "number" => "12".to_string(),
                // `number 1-8`: the lowest number the range takes.
                SpokenPart::Value(v) if v.starts_with("number ") => v["number ".len()..]
                    .split('-')
                    .next()
                    .unwrap_or_default()
                    .to_string(),
                SpokenPart::Value(v) if v == "text" => "notes".to_string(),
                SpokenPart::Value(v) => v.split('|').next().unwrap_or_default().to_string(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn the_list_names_the_apps_commands_and_the_ones_for_every_app() {
        let reg = default_registry();
        let list = reg.commands_for(&vscode_ctx(), "VS Code");
        assert_eq!(list.app, "VS Code");
        assert_eq!(
            said(&list.here),
            [
                "open file <text>",
                "run command <text>",
                "search workspace <text>",
                "go to line <number>",
            ]
        );
        assert_eq!(list.here[3].does, "Go to Line");
        let anywhere = said(&list.anywhere);
        assert!(anywhere.contains(&"rewrite this".to_string()), "{anywhere:?}");
        assert!(anywhere.contains(&"mute teams".to_string()), "{anywhere:?}");
        // The editor has focus, and the web searches do not run in a text field. A list
        // that offered them would be offering commands that do nothing.
        assert!(!anywhere.iter().any(|c| c.starts_with("google")), "{anywhere:?}");
        assert!(reg.match_command("google rust lifetimes", &vscode_ctx()).is_none());
    }

    #[test]
    fn every_listed_command_runs_when_said() {
        let reg = default_registry();
        let windows = [
            vscode_ctx(),
            yt_ctx(false),
            yt_ctx(true),
            terminal_ctx(),
            notepad_ctx(false),
            notepad_ctx(true),
            app_ctx("chrome.exe", "Inbox - Gmail - Google Chrome"),
            app_ctx("chrome.exe", "vaak - GitHub - Google Chrome"),
            app_ctx("Spotify.exe", "Spotify"),
        ];
        for ctx in &windows {
            let list = reg.commands_for(ctx, "App");
            assert!(!list.is_empty(), "nothing listed for {:?}", ctx.window_title);
            for command in list.here.iter().chain(&list.anywhere) {
                let utterance = sample_utterance(command);
                let plan = reg.match_command(&utterance, ctx).unwrap_or_else(|| {
                    panic!("{utterance:?} is listed for {:?} but runs nothing", ctx.window_title)
                });
                assert_eq!(
                    plan.action_label, command.does,
                    "{utterance:?} in {:?}",
                    ctx.window_title
                );
            }
        }
    }

    #[test]
    fn the_list_follows_the_window_like_the_matcher_does() {
        let reg = default_registry();

        // YouTube with the page focused: its six commands, and everything global.
        let youtube = reg.commands_for(&yt_ctx(false), "YouTube");
        assert_eq!(
            said(&youtube.here),
            ["search <text>", "pause", "mute", "fullscreen", "captions", "theater"]
        );
        assert!(said(&youtube.anywhere).contains(&"google <text>".to_string()));

        // With its search box focused, the page shortcuts would type letters: none listed.
        assert!(reg.commands_for(&yt_ctx(true), "YouTube").here.is_empty());

        // A terminal: no app pack, and no selection commands (the copy there is Ctrl+C).
        let terminal = reg.commands_for(&terminal_ctx(), "Terminal");
        assert!(terminal.here.is_empty());
        let anywhere = said(&terminal.anywhere);
        assert!(anywhere.contains(&"google <text>".to_string()), "{anywhere:?}");
        assert!(!anywhere.contains(&"rewrite this".to_string()), "{anywhere:?}");

        // A switched-off pack is not listed.
        let mut specs = reg.plugins().to_vec();
        for spec in &mut specs {
            if spec.id == "vscode" {
                spec.enabled = false;
            }
        }
        let off = PluginRegistry::from_specs(specs);
        assert!(off.commands_for(&vscode_ctx(), "VS Code").here.is_empty());
    }

    #[test]
    fn the_list_shows_a_trigger_that_runs_and_each_spoken_form_once() {
        let app: PluginSpec = toml::from_str(
            r#"
id = "a-app"
label = "App"

[match]
processes = ["Code.exe"]

[[actions]]
id = "jump"
label = "Jump"
triggers = ["jump {n:number", "hop", "line {n:number}"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "send_keys", keys = "Ctrl+{{n}}" }]

[[actions]]
id = "broken"
label = "Broken"
triggers = ["broken"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "open_url", template = "https://example.com/" }, { kind = "send_keys", keys = "/" }]

[[actions]]
id = "scroll"
label = "Scroll"
triggers = ["scroll {way:up|down}"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "send_keys", keys = "{{way}}" }]

[[actions]]
id = "note"
label = "Note"
triggers = ["note"]
allow_in_editable = true
steps = [{ kind = "paste_payload" }]
"#,
        )
        .expect("valid pack");
        let global: PluginSpec = toml::from_str(
            r#"
id = "zz-all"
label = "All"

[match]
processes = [""]

[[actions]]
id = "note"
label = "Global note"
triggers = ["note"]
allow_in_editable = true
steps = [{ kind = "paste_payload" }]

[[actions]]
id = "stamp"
label = "Stamp"
triggers = ["  ", "stamp"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "send_keys", keys = "F5" }]
"#,
        )
        .expect("valid pack");
        let reg = PluginRegistry::from_specs(vec![app, global]);
        let list = reg.commands_for(&vscode_ctx(), "App");

        // "jump {n:number" is malformed and "hop" has no slot for `{{n}}`: neither runs, so
        // the action is shown by "line". "broken" types after opening a page, which has no
        // known recipient, so it is not shown at all.
        assert_eq!(
            said(&list.here),
            ["line <number>", "scroll <up|down>", "note <text>"]
        );
        assert!(reg.match_command("hop", &vscode_ctx()).is_none());
        assert!(reg.match_command("broken", &vscode_ctx()).is_none());

        // The global "note" is said the same way; the app's runs, so only that one shows.
        // A pack whose matcher is only blank entries is for every app.
        assert_eq!(said(&list.anywhere), ["stamp"]);
        assert_eq!(
            reg.match_command("note buy milk", &vscode_ctx()).map(|p| p.action_label),
            Some("Note".to_string())
        );
    }

    #[test]
    fn the_anywhere_group_leads_with_what_works_in_most_places() {
        let reg = default_registry();
        let anywhere = said(&reg.commands_for(&notepad_ctx(false), "Notepad").anywhere);
        let at = |c: &str| {
            anywhere
                .iter()
                .position(|a| a == c)
                .unwrap_or_else(|| panic!("{c:?} not in {anywhere:?}"))
        };
        // The launcher first, in its own order; then meetings; selection editing last.
        assert_eq!(anywhere[0], "youtube <text>");
        assert_eq!(anywhere[1], "google <text>");
        assert!(at("insert todo <text>") < at("mute teams"));
        assert!(at("zoom camera") < at("rewrite this"));
        assert_eq!(anywhere.last().map(String::as_str), Some("explain this"));
        // So the short list's example is not a command that needs a selection. With the
        // editor focused the searches do not run and the launcher's first is the snippet,
        // which is too long to show whole; the example is the next that fits.
        let vscode = reg.commands_for(&vscode_ctx(), "VS Code").short();
        assert_eq!(
            vscode.example.as_ref().map(SpokenCommand::spoken).as_deref(),
            Some("mute teams")
        );
    }

    /// A pack for every app with one action per `(id, triggers, keys)`.
    fn pack_of(actions: &[(&str, &[&str], &str)]) -> PluginRegistry {
        let actions: String = actions
            .iter()
            .map(|(id, triggers, keys)| {
                format!(
                    r#"
[[actions]]
id = "{id}"
label = "{id}"
triggers = [{}]
allow_in_editable = true
require_payload = false
steps = [{{ kind = "send_keys", keys = "{keys}" }}]
"#,
                    triggers.iter().map(|t| format!("\"{t}\"")).collect::<Vec<_>>().join(", ")
                )
            })
            .collect();
        let spec: PluginSpec =
            toml::from_str(&format!("id = \"p\"\nlabel = \"P\"\n{actions}")).expect("valid pack");
        PluginRegistry::from_specs(vec![spec])
    }

    /// Every row of the list, said to the matcher, runs the action the row names.
    fn every_row_runs_its_action(reg: &PluginRegistry) -> Vec<String> {
        let ctx = notepad_ctx(false);
        let list = reg.commands_for(&ctx, "Notepad");
        for command in &list.anywhere {
            let said = sample_utterance(command);
            assert_eq!(
                reg.match_command(&said, &ctx).map(|p| p.action_label),
                Some(command.does.clone()),
                "{said:?}"
            );
        }
        said(&list.anywhere)
    }

    #[test]
    fn a_row_is_never_a_form_that_an_earlier_action_takes() {
        // "shared" is the second way to say `a`, and the only way to say `b`. Said, it runs
        // `a`, so `b` has no row; `c` is shown by the form that is its own.
        let reg = pack_of(&[
            ("a", &["alpha", "shared"], "F5"),
            ("b", &["shared"], "F6"),
            ("c", &["shared", "gamma"], "F7"),
        ]);
        assert_eq!(every_row_runs_its_action(&reg), ["alpha", "gamma"]);
    }

    #[test]
    fn a_row_is_a_trigger_whose_values_can_be_sent() {
        // Neither "foo" nor "bar" is a key, so the first trigger matches nothing when said.
        let reg = pack_of(&[(
            "choose",
            &["choose {key:foo|bar}", "choose {key:up|down}"],
            "{{key}}",
        )]);
        assert_eq!(every_row_runs_its_action(&reg), ["choose <up|down>"]);
        // With no way of saying it that can be sent, the action has no row.
        let reg = pack_of(&[("choose", &["choose {key:foo|bar}"], "{{key}}")]);
        assert!(every_row_runs_its_action(&reg).is_empty());
    }

    #[test]
    fn a_row_is_never_a_range_that_an_earlier_action_takes() {
        // "tab 3" to "tab 8" run `first`, whatever `second` reads as. `second` is shown by
        // the form that is its own.
        let reg = pack_of(&[
            ("first", &["tab {n:number:1-8}"], "Ctrl+{{n}}"),
            ("second", &["tab {n:number:3-8}", "second {n:number:3-8}"], "Alt+{{n}}"),
            ("third", &["tab {n:number:3-8}"], "Alt+{{n}}"),
            // Not taken: 9 runs this one.
            ("fourth", &["tab {n:number:9-9}"], "Alt+{{n}}"),
        ]);
        assert_eq!(
            every_row_runs_its_action(&reg),
            ["tab <number 1-8>", "second <number 3-8>", "tab <number 9-9>"]
        );
    }

    #[test]
    fn a_trigger_runs_if_its_slots_have_values_that_work_together() {
        let spec: PluginSpec = toml::from_str(
            r#"
id = "p"
label = "P"

[[actions]]
id = "choose"
label = "choose"
triggers = ["choose {a:foo|up} {b:bar|down}"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "send_keys", keys = "{{a}}" }, { kind = "send_keys", keys = "{{b}}" }]
"#,
        )
        .expect("valid pack");
        let reg = PluginRegistry::from_specs(vec![spec]);
        let ctx = notepad_ctx(false);
        // Neither "foo" nor "bar" is a key, but "up down" is two that are.
        assert!(reg.match_command("choose up down", &ctx).is_some());
        // The row offers the words that run it, and no others.
        assert_eq!(every_row_runs_its_action(&reg), ["choose <up> <down>"]);
    }

    #[test]
    fn the_list_is_what_the_matcher_runs_in_the_awkward_cases() {
        // A choice partly taken: "up" is a key and runs `a`; "foo" and "bar" are not, so the
        // matcher passes `a` over and runs `b`.
        let reg = pack_of(&[
            ("a", &["choose {key:up|foo|bar}"], "{{key}}"),
            ("b", &["choose {key:foo|bar}"], "F6"),
        ]);
        assert_eq!(every_row_runs_its_action(&reg), ["choose <up>", "choose <foo|bar>"]);
        let ctx = notepad_ctx(false);
        assert_eq!(reg.match_command("choose bar", &ctx).map(|p| p.action_id), Some("b".into()));

        // A range taken by two earlier ones between them: `c` never runs.
        let reg = pack_of(&[
            ("a", &["tab {n:number:1-4}"], "Ctrl+{{n}}"),
            ("b", &["tab {n:number:5-8}"], "Ctrl+{{n}}"),
            ("c", &["tab {n:number:3-6}"], "Alt+{{n}}"),
            // Partly taken: 9 runs `d`, 3 does not, so the row would mislead.
            ("d", &["tab {n:number:3-9}"], "Alt+{{n}}"),
        ]);
        assert_eq!(
            every_row_runs_its_action(&reg),
            ["tab <number 1-4>", "tab <number 5-8>"]
        );

        // The case of a choice is not what is said.
        let reg = pack_of(&[
            ("a", &["choose {w:Up|down}"], "F5"),
            ("b", &["choose {w:up|down}"], "F6"),
        ]);
        assert_eq!(every_row_runs_its_action(&reg), ["choose <Up|down>"]);

        // More slots than can be multiplied, let alone tried: no row, and no overflow.
        let many: String = (0..70).map(|i| format!(" {{s{i}:foo|bar}}")).collect();
        let reg = pack_of(&[("a", &[&format!("choose{many}")], "{{s0}}")]);
        assert!(every_row_runs_its_action(&reg).is_empty());
    }

    #[test]
    fn a_row_offers_only_values_that_run_it_in_every_combination() {
        // "choose down right" is `a`'s, word for word, though "down" and "right" each run
        // `b` beside another word.
        let reg = pack_of(&[
            ("a", &["choose down right"], "F5"),
            ("b", &["choose {x:up|down} {y:left|right}"], "F6"),
        ]);
        let rows = every_row_runs_its_action(&reg);
        assert_eq!(rows, ["choose down right", "choose <up> <left>"]);
        let ctx = notepad_ctx(false);
        assert_eq!(
            reg.match_command("choose down right", &ctx).map(|p| p.action_id),
            Some("a".into())
        );
    }

    #[test]
    fn words_that_complete_a_longer_trigger_do_not_hide_an_action() {
        // `a` takes several things that could be said after "note"; "note zebra" is still
        // `b`, which keeps its row.
        let spec: PluginSpec = toml::from_str(
            r#"
id = "p"
label = "P"

[[actions]]
id = "a"
label = "a"
triggers = ["note notes", "note milk", "note a b c", "note zq0"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "send_keys", keys = "F6" }]

[[actions]]
id = "b"
label = "b"
triggers = ["note"]
allow_in_editable = true
require_payload = true
steps = [{ kind = "paste_payload" }]
"#,
        )
        .expect("valid pack");
        let reg = PluginRegistry::from_specs(vec![spec]);
        let ctx = notepad_ctx(false);
        assert_eq!(
            said(&reg.commands_for(&ctx, "Notepad").anywhere),
            ["note notes", "note <text>"]
        );
        assert_eq!(reg.match_command("note zebra", &ctx).map(|p| p.action_id), Some("b".into()));
    }

    #[test]
    fn a_range_is_not_shown_whole_if_a_number_inside_it_runs_something_else() {
        // "tab 3" and "tab 4" run `a`, so `b`'s row would mislead; its ends alone do not
        // show that. The same goes for a number named as a word.
        let reg = pack_of(&[
            ("a", &["tab {n:number:3-4}"], "Ctrl+{{n}}"),
            ("b", &["tab {n:number:1-8}"], "Alt+{{n}}"),
        ]);
        assert_eq!(every_row_runs_its_action(&reg), ["tab <number 3-4>"]);
        let reg = pack_of(&[
            ("a", &["tab 5"], "F5"),
            ("b", &["tab {n:number:1-8}"], "Alt+{{n}}"),
        ]);
        assert_eq!(every_row_runs_its_action(&reg), ["tab 5"]);
        // ...and for numbers given as a choice.
        let reg = pack_of(&[
            ("a", &["tab {n:3|4}"], "Ctrl+{{n}}"),
            ("b", &["tab {n:number:1-8}"], "Alt+{{n}}"),
        ]);
        assert_eq!(every_row_runs_its_action(&reg), ["tab <3|4>"]);
    }

    #[test]
    fn unrelated_numeric_triggers_do_not_crowd_out_a_ranged_row() {
        // `preset 1`..`preset 5` cannot match `color ...`, so their numbers must not inflate
        // `color`'s three ranged slots past `MOST_TRIED` (7^3 = 343 > 256).
        let spec: PluginSpec = toml::from_str(
            r#"
id = "p"
label = "P"

[[actions]]
id = "color"
label = "Color"
triggers = ["color {r:number:0-255} {g:number:0-255} {b:number:0-255}"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "paste_template", template = "rgb({{r}},{{g}},{{b}})" }]

[[actions]]
id = "preset"
label = "Preset"
triggers = ["preset 1", "preset 2", "preset 3", "preset 4", "preset 5"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "send_keys", keys = "F5" }]
"#,
        )
        .expect("valid pack");
        let reg = PluginRegistry::from_specs(vec![spec]);
        assert_eq!(
            every_row_runs_its_action(&reg),
            ["color <number 0-255> <number 0-255> <number 0-255>", "preset 1"]
        );

        // A trigger that really does compete with `color` still removes its ranged row.
        let conflict: PluginSpec = toml::from_str(
            r#"
id = "p"
label = "P"

[[actions]]
id = "special"
label = "Special"
triggers = ["color 10 20 30"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "send_keys", keys = "F6" }]

[[actions]]
id = "color"
label = "Color"
triggers = ["color {r:number:0-255} {g:number:0-255} {b:number:0-255}"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "paste_template", template = "rgb({{r}},{{g}},{{b}})" }]
"#,
        )
        .expect("valid pack");
        let reg = PluginRegistry::from_specs(vec![conflict]);
        assert_eq!(every_row_runs_its_action(&reg), ["color 10 20 30"]);
    }

    #[test]
    fn spelled_out_numbers_in_literal_triggers_probe_ranged_slots() {
        // Single-word spelled-out number: "tab five" claims 5 from `tab {n:number:1-8}`.
        let reg = pack_of(&[
            ("a", &["tab five"], "F5"),
            ("b", &["tab {n:number:1-8}"], "Alt+{{n}}"),
        ]);
        assert_eq!(every_row_runs_its_action(&reg), ["tab five"]);

        // Multi-word spelled-out number: "tab twenty five" claims 25 from `tab {n:number:1-30}`.
        let spec: PluginSpec = toml::from_str(
            r#"
id = "p"
label = "P"

[[actions]]
id = "a"
label = "a"
triggers = ["tab twenty five"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "send_keys", keys = "F5" }]

[[actions]]
id = "b"
label = "b"
triggers = ["tab {n:number:1-30}"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "paste_template", template = "{{n}}" }]
"#,
        )
        .expect("valid pack");
        let reg = PluginRegistry::from_specs(vec![spec]);
        assert_eq!(every_row_runs_its_action(&reg), ["tab twenty five"]);

        // Spelled-out number in a choice slot also probes the overlapping range.
        let reg = pack_of(&[
            ("a", &["tab {n:five|six}"], "F5"),
            ("b", &["tab {n:number:1-8}"], "Alt+{{n}}"),
        ]);
        assert_eq!(every_row_runs_its_action(&reg), ["tab <five|six>"]);

        // A multi-word spelled-out literal trigger that ends inside a multi-slot trigger
        // still overrides it when it has at least as many parts and accepts trailing words.
        let spec: PluginSpec = toml::from_str(
            r#"
id = "p"
label = "P"

[[actions]]
id = "a"
label = "a"
triggers = ["tab twenty five"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "send_keys", keys = "F5" }]

[[actions]]
id = "b"
label = "b"
triggers = ["tab {n:number:1-30} {m:number:1-8}"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "paste_template", template = "{{n}}:{{m}}" }]
"#,
        )
        .expect("valid pack");
        let reg = PluginRegistry::from_specs(vec![spec]);
        assert_eq!(every_row_runs_its_action(&reg), ["tab twenty five"]);

        // Signed numeric tokens like `+5` are rejected by `spoken_number`, so they do not
        // shadow a numeric range (either as a literal word or inside a choice slot).
        let reg = pack_of(&[
            ("a", &["tab +5"], "F5"),
            ("b", &["tab {n:number:1-8}"], "Alt+{{n}}"),
        ]);
        assert_eq!(every_row_runs_its_action(&reg), ["tab +5", "tab <number 1-8>"]);
        let reg = pack_of(&[
            ("a", &["tab {x:+5|+6}"], "F5"),
            ("b", &["tab {n:number:1-8}"], "Alt+{{n}}"),
        ]);
        assert_eq!(every_row_runs_its_action(&reg), ["tab <+5|+6>", "tab <number 1-8>"]);

        // Same-action aliases cannot run a different action, so they do not inflate a ranged
        // trigger's probe count past `MOST_TRIED`.
        let reg = pack_of(&[(
            "color",
            &[
                "color {r:number:0-255} {g:number:0-255} {b:number:0-255}",
                "color one one one",
                "color two two two",
                "color three three three",
                "color four four four",
                "color five five five",
            ],
            "F5",
        )]);
        assert_eq!(
            every_row_runs_its_action(&reg),
            ["color <number 0-255> <number 0-255> <number 0-255>"]
        );

        // A competing trigger that requires a payload cannot match a complete utterance of a
        // payload-free action, so its choices must not inflate the ranged row past `MOST_TRIED`.
        let spec: PluginSpec = toml::from_str(
            r#"
id = "p"
label = "P"

[[actions]]
id = "color"
label = "Color"
triggers = ["color {r:number:0-9} {g:number:0-9} {b:number:0-9}"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "send_keys", keys = "F5" }]

[[actions]]
id = "named"
label = "Named"
triggers = ["color {r:one|two|three|four|five} {g:one|two|three|four|five} {b:one|two|three|four|five}"]
allow_in_editable = true
require_payload = true
steps = [{ kind = "send_keys", keys = "F5" }]
"#,
        )
        .expect("valid pack");
        let reg = PluginRegistry::from_specs(vec![spec]);
        assert_eq!(
            every_row_runs_its_action(&reg),
            [
                "color <number 0-9> <number 0-9> <number 0-9>",
                "color <one|two|three|four|five> <one|two|three|four|five> <one|two|three|four|five> <text>",
            ]
        );

        // When the ranged action also takes a payload, a payload-requiring competitor still
        // shadows the overlap.
        let spec: PluginSpec = toml::from_str(
            r#"
id = "p"
label = "P"

[[actions]]
id = "a"
label = "a"
triggers = ["tab {n:five|six}"]
allow_in_editable = true
require_payload = true
steps = [{ kind = "paste_payload" }]

[[actions]]
id = "b"
label = "b"
triggers = ["tab {n:number:1-8}"]
allow_in_editable = true
require_payload = true
steps = [{ kind = "paste_payload" }]
"#,
        )
        .expect("valid pack");
        let reg = PluginRegistry::from_specs(vec![spec]);
        assert_eq!(every_row_runs_its_action(&reg), ["tab <five|six> <text>"]);
    }

    #[test]
    fn an_action_that_wants_words_does_not_take_the_bare_trigger() {
        // "note" alone runs `b`: `a` wants words after it. Both have a row.
        let spec: PluginSpec = toml::from_str(
            r#"
id = "p"
label = "P"

[[actions]]
id = "a"
label = "a"
triggers = ["note"]
allow_in_editable = true
require_payload = true
steps = [{ kind = "paste_payload" }]

[[actions]]
id = "b"
label = "b"
triggers = ["note"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "send_keys", keys = "F6" }]
"#,
        )
        .expect("valid pack");
        let reg = PluginRegistry::from_specs(vec![spec]);
        assert_eq!(every_row_runs_its_action(&reg), ["note <text>", "note"]);
    }

    #[test]
    fn a_number_with_a_range_says_the_range() {
        let reg = pack_of(&[("tab", &["tab {n:number:3-8}"], "Ctrl+{{n}}")]);
        assert_eq!(every_row_runs_its_action(&reg), ["tab <number 3-8>"]);
        let ctx = notepad_ctx(false);
        assert!(reg.match_command("tab 9", &ctx).is_none());
    }

    #[test]
    fn a_pack_can_choose_its_place_in_the_list_without_changing_what_runs() {
        let pack = |id: &str, order: &str, label: &str| -> PluginSpec {
            toml::from_str(&format!(
                r#"
id = "{id}"
label = "{label}"
{order}

[[actions]]
id = "a"
label = "{label}"
triggers = ["shared", "{id} only"]
allow_in_editable = true
require_payload = false
steps = [{{ kind = "send_keys", keys = "F5" }}]
"#
            ))
            .expect("valid pack")
        };
        // "b" asks to be listed first; "a" and "c" say nothing.
        let reg = PluginRegistry::from_specs(vec![
            pack("a", "", "A"),
            pack("b", "order = 1", "B"),
            pack("c", "", "C"),
        ]);
        let ctx = notepad_ctx(false);
        let list = reg.commands_for(&ctx, "Notepad");
        // All three say "shared"; "a" is first in pack order, so it is the one that runs
        // and the one shown by it. "b" and "c" are shown by the form that is theirs alone,
        // and "b" leads because it asked to.
        assert_eq!(said(&list.anywhere), ["b only", "shared", "c only"]);
        assert_eq!(list.anywhere[1].does, "A");
        assert_eq!(
            reg.match_command("shared", &ctx).map(|p| p.plugin_id),
            Some("a".to_string())
        );

        // With distinct commands, the order shows: "b" leads, then pack order.
        let distinct = |id: &str, order: &str| -> PluginSpec {
            let mut spec = pack(id, order, id);
            spec.actions[0].triggers.remove(0);
            spec
        };
        let reg = PluginRegistry::from_specs(vec![
            distinct("a", ""),
            distinct("b", "order = 1"),
            distinct("c", "order = 50"),
        ]);
        assert_eq!(
            said(&reg.commands_for(&ctx, "Notepad").anywhere),
            ["b only", "a only", "c only"]
        );
        // Saving a pack that states no order does not write one.
        let saved = toml::to_string(&distinct("a", "")).expect("serialises");
        assert!(!saved.contains("order"), "{saved}");
    }

    const FAULTY_TOML: &str = r#"
id = "faulty"
label = "Faulty"

[match]
processes = ["Code.exe"]

[[actions]]
id = "jump"
label = "Jump"
triggers = ["jump {n:number", "hop", "line {n:number}", "to line {n:number}"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "send_keys", keys = "Ctrl+{{n}}" }]

[[actions]]
id = "typed"
label = "Typed after open"
triggers = ["typed"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "open_url", template = "https://example.com/" }, { kind = "send_keys", keys = "/" }]
"#;

    #[test]
    fn settings_shows_only_the_values_that_can_be_sent_and_enter_only_where_it_is() {
        let spec: PluginSpec = toml::from_str(
            r#"
id = "p"
label = "P"

[[actions]]
id = "choose"
label = "Choose"
triggers = ["choose {key:up|down}", "pick {key:up|foo}"]
allow_in_editable = true
require_payload = false
steps = [{ kind = "send_keys", keys = "{{key}}" }]

[[actions]]
id = "find"
label = "Find"
triggers = ["find"]
safety = "read_only"
allow_in_editable = true
auto_submit = true
steps = [{ kind = "paste_payload" }, { kind = "press_enter" }]

[[actions]]
id = "draft"
label = "Draft"
triggers = ["draft"]
allow_in_editable = true
auto_submit = false
steps = [{ kind = "paste_payload" }, { kind = "press_enter" }]
"#,
        )
        .expect("valid pack");
        let reg = PluginRegistry::from_specs(vec![spec]);

        // "pick foo" runs nothing, so it is not offered as a way to say it.
        let report = reg.report();
        let choose = &report.packs[0].actions[0];
        assert_eq!(choose.say.as_deref(), Some("choose <up|down>"));
        assert_eq!(choose.also, ["pick <up>"]);

        // Enter is listed once where the action sends it, and not at all where it does not.
        let window = TryWindow {
            process: "notepad.exe".to_string(),
            title: String::new(),
            text_field: false,
            terminal: false,
        };
        let steps = |words: &str| {
            reg.try_words(words, &window)
                .command_key
                .plan
                .expect("runs")
                .steps
        };
        let sent = steps("find rust");
        assert_eq!(sent.iter().filter(|s| s.contains("Enter")).count(), 1, "{sent:?}");
        let kept = steps("draft rust");
        assert_eq!(kept.iter().filter(|s| s.contains("Enter")).count(), 0, "{kept:?}");
    }

    #[test]
    fn a_rewrite_is_shown_as_the_copy_and_the_rewrite_alone() {
        let spec: PluginSpec = toml::from_str(
            r#"
id = "p"
label = "P"

[[actions]]
id = "tidy"
label = "Tidy"
triggers = ["tidy this"]
allow_in_editable = true
require_payload = false
steps = [
  { kind = "read_selection" },
  { kind = "llm_transform", system_prompt = "Tidy it.", output = "replace" },
  { kind = "send_keys", keys = "Ctrl+S" },
]
"#,
        )
        .expect("valid pack");
        let reg = PluginRegistry::from_specs(vec![spec]);
        let window = TryWindow {
            process: "notepad.exe".to_string(),
            title: String::new(),
            text_field: false,
            terminal: false,
        };
        let steps = reg.try_words("tidy this", &window).command_key.plan.expect("runs").steps;
        assert_eq!(steps.len(), 2, "{steps:?}");
        assert!(!steps.iter().any(|s| s.contains("Ctrl+S")), "{steps:?}");
    }

    #[test]
    fn a_pack_folder_entry_that_is_not_a_file_is_not_opened() {
        let dir = TestDir::new("pack_not_a_file");
        fs::write(dir.path().join("real.toml"), FAULTY_TOML).expect("write pack");
        // A directory named like a pack: reading it as a file would fail (a pipe would hang).
        fs::create_dir(dir.path().join("folder.toml")).expect("make dir");
        let reg = PluginRegistry::load_dir(dir.path()).expect("loads");
        assert_eq!(reg.report().packs.len(), 1);
        assert!(reg.report().unread_files.is_empty());
    }

    #[test]
    fn problems_say_which_file_action_and_trigger() {
        let dir = TestDir::new("pack_problems");
        fs::write(dir.path().join("my-pack.toml"), FAULTY_TOML).expect("write pack");
        fs::write(dir.path().join("broken.toml"), "id = \"broken\"\nlabel = [unclosed\n")
            .expect("write broken");
        let reg = PluginRegistry::load_dir(dir.path()).expect("loads");

        let about = |action: &str, trigger: Option<&str>| {
            reg.problems()
                .iter()
                .find(|p| p.action_id.as_deref() == Some(action) && p.trigger.as_deref() == trigger)
                .unwrap_or_else(|| panic!("no problem for {action} {trigger:?}: {:?}", reg.problems()))
        };
        // The file is named as it is on disk, not after the pack's id.
        let malformed = about("jump", Some("jump {n:number"));
        assert_eq!(malformed.file, "my-pack.toml");
        assert_eq!(malformed.pack_id.as_deref(), Some("faulty"));
        assert!(about("jump", Some("hop")).why.contains("no slot for"));
        assert!(about("typed", None).why.contains("wait_for_window"));
        // A file that is not a pack has a problem of its own, with no pack to name.
        let unread: Vec<_> = reg.problems().iter().filter(|p| p.pack_id.is_none()).collect();
        assert_eq!(unread.len(), 1, "{unread:?}");
        assert_eq!(unread[0].file, "broken.toml");
        assert!(!unread[0].why.is_empty());
        // One problem for each line the log prints.
        assert_eq!(reg.problems().len(), reg.load_errors().len());
    }

    #[test]
    fn settings_is_told_how_each_action_is_said_and_what_is_left_out() {
        let dir = TestDir::new("pack_report");
        fs::write(dir.path().join("my-pack.toml"), FAULTY_TOML).expect("write pack");
        fs::write(dir.path().join("broken.toml"), "not a pack").expect("write broken");
        let report = PluginRegistry::load_dir(dir.path()).expect("loads").report();

        assert_eq!(report.unread_files.len(), 1);
        assert_eq!(report.unread_files[0].file, "broken.toml");
        assert_eq!(report.packs.len(), 1);
        let pack = &report.packs[0];
        assert_eq!((pack.id.as_str(), pack.file.as_str()), ("faulty", "my-pack.toml"));

        // "jump" is shown by the first trigger that runs, with the other that runs beside
        // it; the two that do not run are explained, not offered.
        let jump = &pack.actions[0];
        assert_eq!(jump.say.as_deref(), Some("line <number>"));
        assert_eq!(jump.also, ["to line <number>"]);
        assert!(jump.on_dictation_key, "\"to line\" is two words");
        assert_eq!(jump.problems.len(), 2, "{:?}", jump.problems);
        assert!(jump.problems[0].starts_with("\"jump {n:number\" is left out: "));
        assert!(jump.problems[1].starts_with("\"hop\" is left out: "));

        // "typed" cannot run at all: nothing to say, and the reason.
        let typed = &pack.actions[1];
        assert_eq!(typed.say, None);
        assert!(typed.also.is_empty() && !typed.on_dictation_key);
        assert_eq!(typed.problems.len(), 1);
    }

    #[test]
    fn the_built_in_packs_have_nothing_left_out() {
        let reg = default_registry();
        assert!(reg.problems().is_empty(), "{:?}", reg.problems());
        let report = reg.report();
        assert_eq!(report.packs.len(), DEFAULT_PLUGINS.len());
        for pack in &report.packs {
            for action in &pack.actions {
                assert!(action.say.is_some(), "{}.{} has no way to say it", pack.id, action.id);
                assert!(action.problems.is_empty(), "{}.{}", pack.id, action.id);
                assert!(action.on_dictation_key, "{}.{}", pack.id, action.id);
            }
        }
        let vscode = report.packs.iter().find(|p| p.id == "vscode").expect("vscode");
        let goto = vscode.actions.iter().find(|a| a.id == "goto_line").expect("goto_line");
        assert_eq!(goto.say.as_deref(), Some("go to line <number>"));
        assert_eq!(vscode.file, "vscode.toml");
    }

    fn window(process: &str, title: &str, text_field: bool) -> TryWindow {
        TryWindow {
            process: process.to_string(),
            title: title.to_string(),
            text_field,
            terminal: false,
        }
    }

    #[test]
    fn trying_words_says_what_each_key_would_do() {
        let reg = default_registry();
        let editor = window("Code.exe", "main.rs - vaak - Visual Studio Code", true);
        let notepad = window("notepad.exe", "Notes - Notepad", false);
        let youtube = window("chrome.exe", "Rust Async - YouTube - Google Chrome", false);

        // Both keys run a command of several words, and the number reaches a step.
        let goto = reg.try_words("go to line 240", &editor);
        let plan = goto.command_key.plan.as_ref().expect("runs on the command key");
        assert_eq!((plan.pack_id.as_str(), plan.action_label.as_str()), ("vscode", "Go to Line"));
        assert!(plan.steps.iter().any(|s| s.contains("240")), "{:?}", plan.steps);
        assert!(goto.command_key.why_not.is_empty());
        assert_eq!(goto.dictation_key.plan, goto.command_key.plan);

        // A one-word command runs on the command key only, and the other key says why.
        let pause = reg.try_words("pause", &youtube);
        assert!(pause.command_key.plan.is_some());
        assert_eq!(pause.dictation_key.plan, None);
        assert!(pause.dictation_key.why_not[0].contains("needs the command key"));

        // The words after the trigger are shown as what the steps use.
        let search = reg.try_words("search google rust async", &notepad);
        let plan = search.command_key.plan.expect("runs");
        assert_eq!(plan.payload, "rust async");
        assert!(plan.steps.iter().any(|s| s.starts_with("Open https://")), "{:?}", plan.steps);

        // An ordinary window is not taken for a terminal: selection commands run in it.
        let formal = reg.try_words("make this formal", &notepad);
        let plan = formal.command_key.plan.expect("runs in an ordinary window");
        assert_eq!(plan.steps[0], "Copy the selected text");
    }

    #[test]
    fn trying_words_that_run_nothing_says_why() {
        let reg = default_registry();
        let editor = window("Code.exe", "main.rs - vaak - Visual Studio Code", true);
        let notepad = window("notepad.exe", "Notes - Notepad", false);
        let youtube = window("chrome.exe", "Rust Async - YouTube - Google Chrome", false);
        let why = |words: &str, window: &TryWindow, reg: &PluginRegistry| -> Vec<String> {
            let tried = reg.try_words(words, window);
            assert_eq!(tried.command_key.plan, None, "{words:?} runs");
            // With nothing on the command key, the dictation key gives the same reasons.
            assert_eq!(tried.dictation_key.why_not, tried.command_key.why_not);
            tried.command_key.why_not
        };

        // The cursor is in the editor, where the web searches stand down.
        let in_field = why("google rust lifetimes", &editor, &reg);
        assert_eq!(in_field.len(), 1, "{in_field:?}");
        assert!(in_field[0].contains("text field"), "{in_field:?}");

        // A YouTube command said in Notepad.
        let wrong_app = why("captions", &notepad, &reg);
        assert!(wrong_app[0].contains("YouTube") && wrong_app[0].contains("in front"), "{wrong_app:?}");

        // The same command in YouTube, with its pack switched off.
        let mut specs = reg.plugins().to_vec();
        specs.iter_mut().filter(|s| s.id == "youtube").for_each(|s| s.enabled = false);
        let off = PluginRegistry::from_specs(specs);
        let switched_off = why("captions", &youtube, &off);
        assert_eq!(switched_off.len(), 1, "{switched_off:?}");
        assert!(switched_off[0].contains("switched off"), "{switched_off:?}");

        // A selection command in a terminal.
        let terminal = TryWindow { terminal: true, ..window("rex.exe", "wsl - Rex", false) };
        let in_terminal = why("make this formal", &terminal, &reg);
        assert!(in_terminal.iter().any(|w| w.contains("terminal")), "{in_terminal:?}");

        // A command that takes words, said with none.
        let bare = why("open file", &editor, &reg);
        assert!(bare[0].contains("needs words after it"), "{bare:?}");

        // Words that are no command anywhere.
        assert_eq!(why("xyzzy plugh", &notepad, &reg), ["No command matches these words."]);
        assert_eq!(why("   ", &notepad, &reg), ["No command matches these words."]);
    }

    #[test]
    fn trying_words_with_tier0_removes_fillers_and_applies_dictionary() {
        let reg = default_registry();
        let cfg = crate::config::VaakConfig::from_embedded_defaults().expect("default config");
        let mut dict = crate::config::DictionaryConfig::default();
        dict.phonetic_map.insert("paws".into(), "pause".into());
        let prose: crate::config::ModeProfile =
            toml::from_str(include_str!("../../../defaults/modes/prose.toml")).expect("prose");
        let modes = vec![prose];
        let youtube = window("chrome.exe", "Rust Async - YouTube - Google Chrome", false);

        // Filler words are stripped before matching, as in the daemon.
        let filler = reg.try_words_with_tier0("um pause video", &youtube, &cfg, &dict, &modes);
        assert_eq!(filler.matched_words, "pause video");
        assert_eq!(
            filler.command_key.plan.as_ref().map(|p| p.action_label.as_str()),
            Some("Play / Pause")
        );
        assert_eq!(filler.dictation_key.plan, filler.command_key.plan);

        // Dictionary corrections apply before matching, turning a mishearing into a trigger.
        let corrected = reg.try_words_with_tier0("paws video", &youtube, &cfg, &dict, &modes);
        assert_eq!(corrected.matched_words, "pause video");
        assert_eq!(
            corrected.command_key.plan.as_ref().map(|p| p.action_label.as_str()),
            Some("Play / Pause")
        );

        // Words dropped completely by Tier 0 (fillers or silence hallucinations) say why.
        let empty = reg.try_words_with_tier0("um", &youtube, &cfg, &dict, &modes);
        assert_eq!(empty.matched_words, "");
        assert_eq!(empty.command_key.plan, None);
        assert!(empty.command_key.why_not[0].contains("clean-up"));
    }

    #[test]
    fn the_packs_folder_is_seen_to_change_when_a_pack_is_saved() {
        let dir = TestDir::new("packs_fingerprint");
        assert!(packs_fingerprint(&dir.path().join("missing")).is_empty());
        fs::write(dir.path().join("a.toml"), "id = \"a\"\nlabel = \"A\"\n").expect("write");
        let first = packs_fingerprint(dir.path());
        assert_eq!(first.len(), 1);
        assert_eq!(packs_fingerprint(dir.path()), first, "nothing changed");

        // Files that are not packs (an editor's backup) do not count.
        fs::write(dir.path().join("a.toml.bak"), "x").expect("write");
        assert_eq!(packs_fingerprint(dir.path()), first);

        // A save that changes the size shows whatever the clock's resolution.
        fs::write(dir.path().join("a.toml"), "id = \"a\"\nlabel = \"A longer label\"\n").expect("write");
        let saved = packs_fingerprint(dir.path());
        assert_ne!(saved, first);

        fs::write(dir.path().join("b.toml"), "id = \"b\"\nlabel = \"B\"\n").expect("write");
        assert_eq!(packs_fingerprint(dir.path()).len(), 2);
        fs::remove_file(dir.path().join("b.toml")).expect("remove");
        assert_eq!(packs_fingerprint(dir.path()), saved);
    }
}
