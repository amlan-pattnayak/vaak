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
    #[serde(default)]
    pub byok: ByokConfig,
    /// Named external/cloud/local-server LLM providers (e.g. `openrouter`, `ollama`, `cloudflare`, `groq`).
    /// Secrets are never stored here; they live in the OS credential store (`provider:<id>:api_key`).
    #[serde(default)]
    pub providers: BTreeMap<String, ProviderConfig>,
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
    /// `"local"` (bundled whisper-server) or a key in `[providers]` (or legacy `"groq"`).
    pub provider: String,
    /// Optional model override for the selected external STT provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub local_bin: PathBuf,
    pub local_model: PathBuf,
    pub language: String,
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmConfig {
    /// `"none"`, `"local"` (bundled llama-server), or a key in `[providers]` (or legacy `"groq"`).
    pub provider: String,
    /// Optional model override for the selected external provider; falls back to `provider.model`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderPreset {
    Groq,
    Openrouter,
    CloudflareAiGateway,
    Ollama,
    OllamaCloud,
    Openai,
    Gemini,
    Anthropic,
    LmStudio,
    Sarvam,
    Elevenlabs,
    Huggingface,
    Mistral,
    Fireworks,
    Together,
    Custom,
}

impl ProviderPreset {
    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::Groq => "https://api.groq.com/openai/v1",
            Self::Openrouter => "https://openrouter.ai/api/v1",
            Self::CloudflareAiGateway => "",
            Self::Ollama => "http://localhost:11434/v1",
            Self::OllamaCloud => "https://ollama.com/v1",
            Self::Openai => "https://api.openai.com/v1",
            Self::Gemini => "https://generativelanguage.googleapis.com/v1beta/openai",
            Self::Anthropic => "https://api.anthropic.com/v1",
            Self::LmStudio => "http://localhost:1234/v1",
            Self::Sarvam => "https://api.sarvam.ai",
            Self::Elevenlabs => "https://api.elevenlabs.io/v1",
            Self::Huggingface => "https://router.huggingface.co/v1",
            Self::Mistral => "https://api.mistral.ai/v1",
            Self::Fireworks => "https://api.fireworks.ai/inference/v1",
            Self::Together => "https://api.together.ai/v1",
            Self::Custom => "",
        }
    }

    pub fn default_stt_base_url(self) -> &'static str {
        match self {
            Self::Fireworks => "https://audio-turbo.us-virginia-1.direct.fireworks.ai/v1",
            _ => self.default_base_url(),
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Self::Groq => "llama-3.1-8b-instant",
            Self::Openrouter => "google/gemini-2.5-flash",
            Self::CloudflareAiGateway => "openai/gpt-4o-mini",
            Self::Ollama => "qwen3:4b",
            Self::OllamaCloud => "gpt-oss:20b",
            Self::Openai => "gpt-4o-mini",
            Self::Gemini => "gemini-2.5-flash",
            Self::Anthropic => "claude-haiku-4-5-20251001",
            Self::Mistral => "mistral-small-latest",
            Self::Fireworks => "accounts/fireworks/models/llama-v3p3-70b-instruct",
            Self::Together => "meta-llama/Meta-Llama-3.1-8B-Instruct-Turbo",
            Self::Huggingface => "",
            Self::Sarvam | Self::Elevenlabs | Self::LmStudio | Self::Custom => "",
        }
    }

    pub fn default_stt_model(self) -> &'static str {
        match self {
            Self::Groq => "whisper-large-v3-turbo",
            Self::Openai => "gpt-4o-mini-transcribe",
            Self::Sarvam => "saaras:v4",
            Self::Elevenlabs => "scribe_v2",
            Self::Huggingface => "openai/whisper-large-v3-turbo",
            Self::Mistral => "voxtral-mini-latest",
            Self::Fireworks => "whisper-v3-turbo",
            Self::Together => "openai/whisper-large-v3",
            _ => "",
        }
    }

    pub fn supports_stt(self) -> bool {
        matches!(
            self,
            Self::Groq
                | Self::Openai
                | Self::Sarvam
                | Self::Elevenlabs
                | Self::Huggingface
                | Self::Mistral
                | Self::Fireworks
                | Self::Together
                | Self::Custom
        )
    }

    pub fn supports_llm(self) -> bool {
        !matches!(self, Self::Sarvam | Self::Elevenlabs)
    }

    pub fn default_label(self) -> &'static str {
        match self {
            Self::Groq => "Groq",
            Self::Openrouter => "OpenRouter",
            Self::CloudflareAiGateway => "Cloudflare AI Gateway",
            Self::Ollama => "Ollama",
            Self::OllamaCloud => "Ollama Cloud",
            Self::Openai => "OpenAI",
            Self::Gemini => "Google Gemini",
            Self::Anthropic => "Anthropic",
            Self::LmStudio => "LM Studio",
            Self::Sarvam => "Sarvam AI",
            Self::Elevenlabs => "ElevenLabs",
            Self::Huggingface => "Hugging Face",
            Self::Mistral => "Mistral",
            Self::Fireworks => "Fireworks AI",
            Self::Together => "Together AI",
            Self::Custom => "Custom",
        }
    }

    pub fn requires_api_key(self) -> bool {
        !matches!(self, Self::Ollama | Self::LmStudio | Self::Custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub preset: ProviderPreset,
    pub label: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub model: String,
    /// Saved LLM models pinned under this provider for 1-click switching on Models.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<String>,
    /// Saved Speech-to-Text models pinned under this provider for 1-click switching on Models.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stt_models: Vec<String>,
    /// Cloudflare Account ID (used by `cloudflare_ai_gateway`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    /// Cloudflare AI Gateway ID (used by `cloudflare_ai_gateway`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway_id: Option<String>,
}

impl ProviderConfig {
    pub fn effective_base_url(&self) -> String {
        let custom = self.base_url.trim().trim_end_matches('/');
        if !custom.is_empty() {
            return custom.to_string();
        }
        if self.preset == ProviderPreset::CloudflareAiGateway {
            if let Some(acct) = self
                .account_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return format!("https://api.cloudflare.com/client/v4/accounts/{acct}/ai/v1");
            }
            return String::new();
        }
        self.preset.default_base_url().to_string()
    }

    pub fn effective_model(&self) -> String {
        let m = self.model.trim();
        if !m.is_empty() {
            return m.to_string();
        }
        if let Some(first) = self.models.iter().map(|s| s.trim()).find(|s| !s.is_empty()) {
            return first.to_string();
        }
        self.preset.default_model().to_string()
    }

    /// Returns the deduplicated list of saved models for this provider (backwards-compatible with single `model`).
    pub fn effective_models(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for m in &self.models {
            let t = m.trim();
            if !t.is_empty() && !out.iter().any(|x| x == t) {
                out.push(t.to_string());
            }
        }
        let primary = self.model.trim();
        if !primary.is_empty() && !out.iter().any(|x| x == primary) {
            out.insert(0, primary.to_string());
        }
        if out.is_empty() {
            let def = self.preset.default_model();
            if !def.is_empty() {
                out.push(def.to_string());
            }
        }
        out
    }

    pub fn effective_stt_base_url(&self) -> String {
        let custom = self.base_url.trim().trim_end_matches('/');
        if !custom.is_empty() && self.preset != ProviderPreset::Fireworks {
            return custom.to_string();
        }
        self.preset.default_stt_base_url().to_string()
    }

    pub fn effective_stt_models(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for m in &self.stt_models {
            let t = m.trim();
            if !t.is_empty() && !out.iter().any(|x| x == t) {
                out.push(t.to_string());
            }
        }
        if out.is_empty() {
            let def = self.preset.default_stt_model();
            if !def.is_empty() {
                out.push(def.to_string());
            }
        }
        out
    }

    /// True if requests to this provider leave this PC (drives amber `--vaak-cloud` indicator).
    pub fn leaves_pc(&self) -> bool {
        let url = self.effective_base_url();
        if url.is_empty() {
            return !matches!(self.preset, ProviderPreset::Ollama | ProviderPreset::LmStudio);
        }
        url_leaves_pc(&url)
    }
}

/// Returns `false` only for loopback hosts (`localhost`, `127.0.0.1`, `::1`, `*.localhost`).
/// LAN IPs and public domains return `true` because dictation text leaves this PC.
pub fn url_leaves_pc(base_url: &str) -> bool {
    let trimmed = base_url.trim();
    let after_scheme = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(trimmed);
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .trim();
    // Strip optional userinfo@
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, hp)| hp)
        .unwrap_or(authority);
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    let lower = host.to_ascii_lowercase();
    !(lower == "localhost"
        || lower == "127.0.0.1"
        || lower == "::1"
        || lower.ends_with(".localhost"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedLlm {
    None,
    LocalSidecar,
    External {
        id: String,
        provider: ProviderConfig,
        model: String,
        leaves_pc: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedStt {
    LocalSidecar,
    External {
        id: String,
        provider: ProviderConfig,
        model: String,
        leaves_pc: bool,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ByokConfig {
    #[serde(default)]
    pub groq: GroqConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroqConfig {
    pub enabled: bool,
    pub stt_model: String,
    pub llm_model: String,
    pub base_url: String,
}

impl Default for GroqConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            stt_model: "whisper-large-v3-turbo".to_string(),
            llm_model: "llama-3.1-8b-instant".to_string(),
            base_url: "https://api.groq.com/openai/v1".to_string(),
        }
    }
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

    /// Looks up a configured provider by id, falling back to legacy `[byok.groq]` for `"groq"`.
    pub fn effective_provider(&self, id: &str) -> Option<ProviderConfig> {
        if let Some(p) = self.providers.get(id) {
            return Some(p.clone());
        }
        if id == "groq" && self.byok.groq.enabled {
            return Some(ProviderConfig {
                preset: ProviderPreset::Groq,
                label: "Groq".to_string(),
                enabled: true,
                base_url: self.byok.groq.base_url.clone(),
                model: self.byok.groq.llm_model.clone(),
                models: vec![self.byok.groq.llm_model.clone()],
                stt_models: vec![self.byok.groq.stt_model.clone()],
                account_id: None,
                gateway_id: None,
            });
        }
        None
    }

    /// Resolves the active LLM backend for clean-up and selection transforms.
    pub fn resolve_llm(&self) -> ResolvedLlm {
        match self.llm.provider.as_str() {
            "none" | "" => ResolvedLlm::None,
            "local" => ResolvedLlm::LocalSidecar,
            id => match self.effective_provider(id) {
                Some(provider) if provider.enabled => {
                    let model = self
                        .llm
                        .model
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .unwrap_or_else(|| provider.effective_model());
                    let leaves_pc = provider.leaves_pc();
                    ResolvedLlm::External {
                        id: id.to_string(),
                        provider,
                        model,
                        leaves_pc,
                    }
                }
                _ => ResolvedLlm::None,
            },
        }
    }

    /// Resolves the active Speech-to-Text backend.
    pub fn resolve_stt(&self) -> ResolvedStt {
        match self.stt.provider.as_str() {
            "local" | "" => ResolvedStt::LocalSidecar,
            id => match self.effective_provider(id) {
                Some(provider) if provider.enabled && provider.preset.supports_stt() => {
                    let model = self
                        .stt
                        .model
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .or_else(|| provider.effective_stt_models().into_iter().next())
                        .unwrap_or_else(|| provider.preset.default_stt_model().to_string());
                    let leaves_pc = provider.leaves_pc();
                    ResolvedStt::External {
                        id: id.to_string(),
                        provider,
                        model,
                        leaves_pc,
                    }
                }
                _ => ResolvedStt::LocalSidecar,
            },
        }
    }

    /// True if either STT or the active LLM sends data off this PC.
    pub fn is_any_cloud_active(&self) -> bool {
        let stt_cloud = matches!(
            self.resolve_stt(),
            ResolvedStt::External {
                leaves_pc: true,
                ..
            }
        );
        let llm_cloud = matches!(
            self.resolve_llm(),
            ResolvedLlm::External {
                leaves_pc: true,
                ..
            }
        );
        stt_cloud || llm_cloud
    }

    pub fn is_cloud_active(&self, mode: &ModeProfile) -> bool {
        if self.is_any_cloud_active() {
            return true;
        }
        mode.model_tier == ModelTier::Byok
            && (self.byok.groq.enabled
                || self
                    .providers
                    .values()
                    .any(|p| p.enabled && p.leaves_pc()))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_leaves_pc_distinguishes_loopback_from_lan_and_cloud() {
        assert!(!url_leaves_pc("http://localhost:11434/v1"));
        assert!(!url_leaves_pc("http://127.0.0.1:1234/v1"));
        assert!(!url_leaves_pc("http://[::1]:11434/v1"));
        assert!(!url_leaves_pc("http://ollama.localhost:11434/v1"));

        assert!(url_leaves_pc("https://openrouter.ai/api/v1"));
        assert!(url_leaves_pc("https://ollama.com/v1"));
        assert!(url_leaves_pc("http://192.168.1.50:11434/v1"));
        assert!(url_leaves_pc("https://api.cloudflare.com/client/v4/accounts/abc/ai/v1"));
    }

    #[test]
    fn cloudflare_gateway_builds_unified_rest_url_from_account_id() {
        let p = ProviderConfig {
            preset: ProviderPreset::CloudflareAiGateway,
            label: "Cloudflare AI Gateway".into(),
            enabled: true,
            base_url: String::new(),
            model: "openai/gpt-4o-mini".into(),
            models: Vec::new(),
            stt_models: Vec::new(),
            account_id: Some("acct123".into()),
            gateway_id: Some("my-gw".into()),
        };
        assert_eq!(
            p.effective_base_url(),
            "https://api.cloudflare.com/client/v4/accounts/acct123/ai/v1"
        );
        assert!(p.leaves_pc());
    }

    #[test]
    fn resolve_llm_supports_legacy_groq_local_ollama_and_cloud_providers() {
        let mut cfg: VaakConfig =
            toml::from_str(include_str!("../../../defaults/config.toml")).expect("default config");
        assert_eq!(cfg.resolve_llm(), ResolvedLlm::None);

        // Legacy [byok.groq] still resolves when llm.provider = "groq"
        cfg.byok.groq.enabled = true;
        cfg.llm.provider = "groq".into();
        match cfg.resolve_llm() {
            ResolvedLlm::External {
                id,
                model,
                leaves_pc,
                ..
            } => {
                assert_eq!(id, "groq");
                assert_eq!(model, "llama-3.1-8b-instant");
                assert!(leaves_pc);
            }
            other => panic!("expected External groq, got {other:?}"),
        }

        // Local Ollama resolves as External with leaves_pc = false
        cfg.providers.insert(
            "ollama".into(),
            ProviderConfig {
                preset: ProviderPreset::Ollama,
                label: "Ollama".into(),
                enabled: true,
                base_url: "http://localhost:11434/v1".into(),
                model: "qwen3:4b".into(),
                models: Vec::new(),
                stt_models: Vec::new(),
                account_id: None,
                gateway_id: None,
            },
        );
        cfg.llm.provider = "ollama".into();
        match cfg.resolve_llm() {
            ResolvedLlm::External {
                id,
                model,
                leaves_pc,
                ..
            } => {
                assert_eq!(id, "ollama");
                assert_eq!(model, "qwen3:4b");
                assert!(!leaves_pc);
            }
            other => panic!("expected External ollama, got {other:?}"),
        }
        assert!(!cfg.is_any_cloud_active());

        // OpenRouter resolves with leaves_pc = true
        cfg.providers.insert(
            "openrouter".into(),
            ProviderConfig {
                preset: ProviderPreset::Openrouter,
                label: "OpenRouter".into(),
                enabled: true,
                base_url: String::new(),
                model: "google/gemini-2.5-flash".into(),
                models: Vec::new(),
                stt_models: Vec::new(),
                account_id: None,
                gateway_id: None,
            },
        );
        cfg.llm.provider = "openrouter".into();
        assert!(cfg.is_any_cloud_active());
    }
}
