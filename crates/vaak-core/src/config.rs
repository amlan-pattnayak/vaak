use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::ports::TargetContext;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaakConfig {
    pub general: GeneralConfig,
    #[serde(default)]
    pub hud: HudConfig,
    pub hotkeys: HotkeysConfig,
    pub audio: AudioConfig,
    pub stt: SttConfig,
    pub llm: LlmConfig,
    pub byok: ByokConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneralConfig {
    pub default_mode: String,
    pub history_limit: usize,
    pub audio_ring_buffer: usize,
    pub idle_unload_minutes: u64,
    #[serde(default)]
    pub sounds: bool,
    #[serde(default)]
    pub dictate_and_send: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HudConfig {
    #[serde(default = "default_hud_backend")]
    pub backend: String, // "rune" | "gdi"
    #[serde(default = "default_hud_position")]
    pub position: String, // "bottom" | "top"
    #[serde(default = "default_hud_screen")]
    pub screen: String, // "typing" | "main"
    #[serde(default = "default_true")]
    pub show_app: bool,
    #[serde(default = "default_true")]
    pub show_mode: bool,
}

fn default_hud_backend() -> String {
    "rune".to_string()
}

fn default_hud_position() -> String {
    "bottom".to_string()
}

fn default_hud_screen() -> String {
    "typing".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for HudConfig {
    fn default() -> Self {
        Self {
            backend: default_hud_backend(),
            position: default_hud_position(),
            screen: default_hud_screen(),
            show_app: true,
            show_mode: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotkeysConfig {
    pub primary: String,
    pub double_tap_ms: u64,
    pub structured_modifier: String,
    pub cancel_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioConfig {
    pub device: String,
    pub lazy_open: bool,
    pub vad_threshold: f32,
    pub vad_min_silence_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttConfig {
    pub provider: String, // "local" | "groq"
    pub local_bin: PathBuf,
    pub local_model: PathBuf,
    pub language: String,
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmConfig {
    pub provider: String, // "local" | "groq" | "none"
    pub local_bin: PathBuf,
    pub local_model: PathBuf,
    pub ctx_size: u32,
    pub port: u16,
    pub bypass_max_words: usize,
    /// When false (default), everyday dictation (prose / agent-light) uses pure Whisper + Tier-0
    /// for maximum fidelity & speed, while on-demand AI actions (selection editing, Structured Prompt,
    /// shell-translate) still use the configured LLM.
    #[serde(default)]
    pub apply_to_dictation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ByokConfig {
    pub groq: GroqConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroqConfig {
    pub enabled: bool,
    pub stt_model: String,
    pub llm_model: String,
    pub base_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DictionaryConfig {
    #[serde(default)]
    pub whisper_prime: WhisperPrimeConfig,
    #[serde(default)]
    pub phonetic_map: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WhisperPrimeConfig {
    #[serde(default)]
    pub terms: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelTier {
    None,
    Default,
    Strong,
    Byok,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModeProfile {
    pub id: String,
    pub label: String,
    pub model_tier: ModelTier,
    /// Hard safety invariant: when true (e.g. Phase 2 shell_translate), auto-Enter is forbidden.
    #[serde(default)]
    pub never_auto_execute: bool,
    #[serde(default, rename = "match")]
    pub matcher: ModeMatch,
    pub prompt: ModePrompt,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModeMatch {
    #[serde(default)]
    pub processes: Vec<String>,
    #[serde(default)]
    pub tmux_commands: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModePrompt {
    pub system: String,
}

fn write_atomic(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create directory {}", parent.display()))?;
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, content)
        .with_context(|| format!("failed to write temp file {}", tmp.display()))?;
    fs::rename(&tmp, path)
        .with_context(|| format!("failed to replace {}", path.display()))?;
    Ok(())
}

impl VaakConfig {
    pub fn load(path: &Path) -> Result<Self> {
        let raw = fs::read_to_string(path)
            .with_context(|| format!("failed to read config at {}", path.display()))?;
        toml::from_str(&raw).with_context(|| format!("invalid TOML in {}", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let content = toml::to_string_pretty(self).context("failed to serialize VaakConfig")?;
        write_atomic(path, &content)
    }

    pub fn is_cloud_active(&self, mode: &ModeProfile) -> bool {
        if !self.byok.groq.enabled {
            return false;
        }
        self.stt.provider == "groq"
            || self.llm.provider == "groq"
            || mode.model_tier == ModelTier::Byok
    }
}

impl DictionaryConfig {
    pub fn load(path: &Path) -> Result<Self> {
        let raw = fs::read_to_string(path)
            .with_context(|| format!("failed to read dictionary at {}", path.display()))?;
        toml::from_str(&raw).with_context(|| format!("invalid TOML in {}", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let content =
            toml::to_string_pretty(self).context("failed to serialize DictionaryConfig")?;
        write_atomic(path, &content)
    }

    /// Builds a natural priming sentence (< 120 tokens) for Whisper `--prompt`.
    pub fn build_whisper_prompt(&self, dynamic_terms: &[String]) -> String {
        let mut combined: Vec<&str> = self.whisper_prime.terms.iter().map(String::as_str).collect();
        for term in dynamic_terms.iter().take(15) {
            if !combined.contains(&term.as_str()) {
                combined.push(term.as_str());
            }
        }
        if combined.is_empty() {
            return String::new();
        }
        format!(
            "Developer dictating notes and coding instructions mentioning {}.",
            combined.join(", ")
        )
    }
}

/// Loads all `*.toml` mode profiles from a directory.
pub fn load_modes(modes_dir: &Path) -> Result<Vec<ModeProfile>> {
    let mut modes = Vec::new();
    for entry in fs::read_dir(modes_dir)
        .with_context(|| format!("failed to read modes dir {}", modes_dir.display()))?
    {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) == Some("toml") {
            let raw = fs::read_to_string(&path)
                .with_context(|| format!("failed to read mode {}", path.display()))?;
            let mode: ModeProfile = toml::from_str(&raw)
                .with_context(|| format!("invalid mode TOML in {}", path.display()))?;
            modes.push(mode);
        }
    }
    modes.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(modes)
}

/// Saves a single mode profile to `<modes_dir>/<id>.toml` atomically.
pub fn save_mode(modes_dir: &Path, mode: &ModeProfile) -> Result<()> {
    let path = modes_dir.join(format!("{}.toml", mode.id));
    let content = toml::to_string_pretty(mode).context("failed to serialize ModeProfile")?;
    write_atomic(&path, &content)
}

/// Resolves the active mode given foreground context and optional structured override chord.
pub fn resolve_mode<'a>(
    modes: &'a [ModeProfile],
    default_mode_id: &str,
    ctx: &TargetContext,
    structured_override: bool,
) -> Option<&'a ModeProfile> {
    if structured_override {
        if let Some(m) = modes.iter().find(|m| m.id == "agent-structured") {
            return Some(m);
        }
    }

    if let Some(wsl) = &ctx.wsl {
        if let Some(leaf) = &wsl.leaf_command {
            let leaf_lower = leaf.to_ascii_lowercase();
            if let Some(m) = modes.iter().find(|m| {
                m.matcher
                    .tmux_commands
                    .iter()
                    .any(|c| c.eq_ignore_ascii_case(&leaf_lower))
            }) {
                return Some(m);
            }
        }
    }

    let proc_lower = ctx.process_name.to_ascii_lowercase();
    if let Some(m) = modes.iter().find(|m| {
        m.matcher
            .processes
            .iter()
            .any(|p| p.eq_ignore_ascii_case(&proc_lower))
    }) {
        return Some(m);
    }

    modes
        .iter()
        .find(|m| m.id == default_mode_id)
        .or_else(|| modes.first())
}
