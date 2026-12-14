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
    #[serde(default = "default_hud_theme")]
    pub theme: String, // "dark" | "light"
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

fn default_hud_theme() -> String {
    "dark".to_string()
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
            theme: default_hud_theme(),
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LocalSttEngine {
    #[default]
    Whisper,
    Parakeet,
    IndicConformer,
    Sensevoice,
}

impl LocalSttEngine {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Whisper => "whisper",
            Self::Parakeet => "parakeet",
            Self::IndicConformer => "indic-conformer",
            Self::Sensevoice => "sensevoice",
        }
    }

    pub fn is_onnx(self) -> bool {
        !matches!(self, Self::Whisper)
    }

    pub fn required_files(self) -> &'static [&'static str] {
        match self {
            Self::Whisper => &[],
            Self::Parakeet => &[
                "encoder-model.int8.onnx",
                "decoder_joint-model.int8.onnx",
                "nemo128.onnx",
                "vocab.txt",
            ],
            Self::IndicConformer => &[
                "encoder.onnx",
                "ctc_decoder.onnx",
                "mel_filters.f32",
                "languages.json",
            ],
            Self::Sensevoice => &["model.int8.onnx", "tokens.txt"],
        }
    }

    /// Infers engine from a model file or folder name when `local_engine` wasn't explicitly set.
    pub fn infer_from_path(path: &Path) -> Self {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if name.contains("parakeet") {
            Self::Parakeet
        } else if name.contains("indic-conformer") || name.contains("indic_conformer") {
            Self::IndicConformer
        } else if name.contains("sense-voice") || name.contains("sensevoice") {
            Self::Sensevoice
        } else {
            Self::Whisper
        }
    }
}

/// Resolves vaak's per-user configuration directory:
/// - Windows: `%APPDATA%\vaak`
/// - Linux / Unix: `$XDG_CONFIG_HOME/vaak` (fallback `$HOME/.config/vaak`)
pub fn default_config_root() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let trimmed = appdata.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("vaak");
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            let trimmed = xdg.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("vaak");
            }
        }
    }
    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join(".config").join("vaak");
        }
    }
    PathBuf::from(".")
}

fn default_onnx_bin() -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from("bin/vaak-stt-onnx.exe")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("bin/vaak-stt-onnx")
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LocalSttFileSpec {
    pub filename: &'static str,
    pub url: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct LocalSttCatalogEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub engine: LocalSttEngine,
    /// Relative filename (Whisper) or directory name (ONNX) inside the models folder.
    pub target: &'static str,
    pub size_mb: u64,
    pub note: &'static str,
    pub files: &'static [LocalSttFileSpec],
}

const WHISPER_TURBO_FILES: &[LocalSttFileSpec] = &[LocalSttFileSpec {
    filename: "ggml-large-v3-turbo-q5_0.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin",
}];
const WHISPER_SMALL_EN_FILES: &[LocalSttFileSpec] = &[LocalSttFileSpec {
    filename: "ggml-small.en-q5_1.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en-q5_1.bin",
}];
const WHISPER_BASE_EN_FILES: &[LocalSttFileSpec] = &[LocalSttFileSpec {
    filename: "ggml-base.en-q5_1.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en-q5_1.bin",
}];
const PARAKEET_V3_FILES: &[LocalSttFileSpec] = &[
    LocalSttFileSpec {
        filename: "encoder-model.int8.onnx",
        url: "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/main/encoder-model.int8.onnx",
    },
    LocalSttFileSpec {
        filename: "decoder_joint-model.int8.onnx",
        url: "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/main/decoder_joint-model.int8.onnx",
    },
    LocalSttFileSpec {
        filename: "nemo128.onnx",
        url: "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/main/nemo128.onnx",
    },
    LocalSttFileSpec {
        filename: "vocab.txt",
        url: "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/main/vocab.txt",
    },
];
const INDIC_CONFORMER_FILES: &[LocalSttFileSpec] = &[
    LocalSttFileSpec {
        filename: "encoder.onnx",
        url: "https://huggingface.co/manasdutta04/indic-conformer-600m-multilingual-onnx/resolve/main/encoder.onnx",
    },
    LocalSttFileSpec {
        filename: "ctc_decoder.onnx",
        url: "https://huggingface.co/manasdutta04/indic-conformer-600m-multilingual-onnx/resolve/main/ctc_decoder.onnx",
    },
    LocalSttFileSpec {
        filename: "mel_filters.f32",
        url: "https://huggingface.co/manasdutta04/indic-conformer-600m-multilingual-onnx/resolve/main/mel_filters.f32",
    },
    LocalSttFileSpec {
        filename: "languages.json",
        url: "https://huggingface.co/manasdutta04/indic-conformer-600m-multilingual-onnx/resolve/main/languages.json",
    },
];
const SENSEVOICE_SMALL_FILES: &[LocalSttFileSpec] = &[
    LocalSttFileSpec {
        filename: "model.int8.onnx",
        url: "https://huggingface.co/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/main/model.int8.onnx",
    },
    LocalSttFileSpec {
        filename: "tokens.txt",
        url: "https://huggingface.co/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/main/tokens.txt",
    },
];

pub const LOCAL_STT_CATALOG: &[LocalSttCatalogEntry] = &[
    LocalSttCatalogEntry {
        id: "ggml-large-v3-turbo-q5_0.bin",
        name: "Whisper large-v3 turbo",
        engine: LocalSttEngine::Whisper,
        target: "ggml-large-v3-turbo-q5_0.bin",
        size_mb: 574,
        note: "The most accurate all-rounder. Fast on an NVIDIA graphics card. Any language.",
        files: WHISPER_TURBO_FILES,
    },
    LocalSttCatalogEntry {
        id: "parakeet-tdt-0.6b-v3-int8",
        name: "NVIDIA Parakeet v3",
        engine: LocalSttEngine::Parakeet,
        target: "parakeet-tdt-0.6b-v3-int8",
        size_mb: 670,
        note: "Very fast on the processor (keeps graphics memory free). Auto-detects 25 European languages.",
        files: PARAKEET_V3_FILES,
    },
    LocalSttCatalogEntry {
        id: "indic-conformer-600m-int8",
        name: "AI4Bharat IndicConformer 600M",
        engine: LocalSttEngine::IndicConformer,
        target: "indic-conformer-600m-int8",
        size_mb: 676,
        note: "Runs on the processor for all 22 official Indian languages (Hindi, Gujarati, Odia, Tamil, Telugu, and more).",
        files: INDIC_CONFORMER_FILES,
    },
    LocalSttCatalogEntry {
        id: "sense-voice-small-int8",
        name: "SenseVoice Small",
        engine: LocalSttEngine::Sensevoice,
        target: "sense-voice-small-int8",
        size_mb: 240,
        note: "Ultra-fast on the processor for Chinese, Cantonese, English, Japanese, and Korean.",
        files: SENSEVOICE_SMALL_FILES,
    },
    LocalSttCatalogEntry {
        id: "ggml-small.en-q5_1.bin",
        name: "Whisper small",
        engine: LocalSttEngine::Whisper,
        target: "ggml-small.en-q5_1.bin",
        size_mb: 190,
        note: "English only. Good for everyday dictation and quicker on the processor.",
        files: WHISPER_SMALL_EN_FILES,
    },
    LocalSttCatalogEntry {
        id: "ggml-base.en-q5_1.bin",
        name: "Whisper base",
        engine: LocalSttEngine::Whisper,
        target: "ggml-base.en-q5_1.bin",
        size_mb: 60,
        note: "English only. Lightest Whisper model; gets more names and jargon wrong.",
        files: WHISPER_BASE_EN_FILES,
    },
];

pub fn find_local_stt_catalog(id_or_target: &str) -> Option<&'static LocalSttCatalogEntry> {
    LOCAL_STT_CATALOG
        .iter()
        .find(|e| e.id == id_or_target || e.target == id_or_target)
}

/// Checks whether a local STT model path (Whisper file or ONNX model folder) is complete on disk.
pub fn is_local_stt_model_ready(path: &Path, engine: LocalSttEngine) -> bool {
    match engine {
        LocalSttEngine::Whisper => path.is_file(),
        _ => {
            if !path.is_dir() {
                return false;
            }
            engine
                .required_files()
                .iter()
                .all(|f| path.join(f).is_file())
        }
    }
}

/// Total size in MB (10^6 bytes) of either a single model file or a model directory.
pub fn path_size_mb(path: &Path) -> u64 {
    if path.is_file() {
        return fs::metadata(path).map(|m| m.len() / 1_000_000).unwrap_or(0);
    }
    if path.is_dir() {
        let total: u64 = fs::read_dir(path)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.metadata().ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .sum();
        return total / 1_000_000;
    }
    0
}

pub const LOCAL_LLM_MODEL_FILE: &str = "Qwen3-1.7B-Q4_K_M.gguf";
pub const LOCAL_LLM_MODEL_URL: &str =
    "https://huggingface.co/unsloth/Qwen3-1.7B-GGUF/resolve/main/Qwen3-1.7B-Q4_K_M.gguf";
pub const LOCAL_LLM_MODEL_SIZE_MB: u64 = 1107;

const DEFAULT_CONFIG_TOML: &str = include_str!("../../../defaults/config.toml");
const DEFAULT_DICTIONARY_TOML: &str = include_str!("../../../defaults/dictionary.toml");
const DEFAULT_MODES: &[(&str, &str)] = &[
    ("prose.toml", include_str!("../../../defaults/modes/prose.toml")),
    ("raw.toml", include_str!("../../../defaults/modes/raw.toml")),
    (
        "agent-light.toml",
        include_str!("../../../defaults/modes/agent-light.toml"),
    ),
    (
        "agent-structured.toml",
        include_str!("../../../defaults/modes/agent-structured.toml"),
    ),
    (
        "shell-translate.toml",
        include_str!("../../../defaults/modes/shell-translate.toml"),
    ),
];

/// Runs `nvidia-smi` (hidden, 3 s cap) and parses the driver's max CUDA version (e.g. `(12, 3)`).
pub fn detect_nvidia_cuda_version() -> Option<(u32, u32)> {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let mut cmd = Command::new("nvidia-smi");
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(40));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let marker = "CUDA Version:";
    let pos = text.find(marker)?;
    let rest = text[pos + marker.len()..].trim_start();
    let token: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let mut parts = token.split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor))
}

/// Seeds `%APPDATA%\vaak` on first launch so clean alpha installs work without cloning the repo.
/// Never overwrites existing user files.
pub fn ensure_default_workspace(root: &Path, has_nvidia_gpu: bool) -> Result<()> {
    let modes_dir = root.join("modes");
    let plugins_dir = root.join("plugins");
    let models_dir = root.join("models");
    let bin_dir = root.join("bin");
    let logs_dir = root.join("logs");

    for d in [root, &modes_dir, &plugins_dir, &models_dir, &bin_dir, &logs_dir] {
        fs::create_dir_all(d)
            .with_context(|| format!("failed creating workspace dir {}", d.display()))?;
    }

    let cfg_path = root.join("config.toml");
    if !cfg_path.exists() {
        #[cfg(windows)]
        let use_whisper_default = has_nvidia_gpu;
        // Upstream whisper.cpp does not publish prebuilt Linux x64 binaries, so Linux defaults
        // to the bundled CPU INT8 Parakeet v3 ONNX engine out of the box (users with a local
        // whisper-server binary can still switch to Whisper in Settings → Models).
        #[cfg(not(windows))]
        let use_whisper_default = false;

        if use_whisper_default {
            write_atomic(&cfg_path, DEFAULT_CONFIG_TOML)?;
        } else {
            let mut cfg: VaakConfig = toml::from_str(DEFAULT_CONFIG_TOML)
                .context("embedded defaults/config.toml is invalid")?;
            cfg.stt.local_engine = LocalSttEngine::Parakeet;
            cfg.stt.local_model = PathBuf::from("models/parakeet-tdt-0.6b-v3-int8");
            #[cfg(not(windows))]
            {
                cfg.stt.local_bin = PathBuf::from("bin/whisper/whisper-server");
                cfg.stt.onnx_bin = PathBuf::from("bin/vaak-stt-onnx");
                cfg.llm.local_bin = PathBuf::from("bin/llama/llama-server");
                let _ = has_nvidia_gpu;
            }
            cfg.save(&cfg_path)?;
        }
    }

    let dict_path = root.join("dictionary.toml");
    if !dict_path.exists() {
        write_atomic(&dict_path, DEFAULT_DICTIONARY_TOML)?;
    }

    for (name, body) in DEFAULT_MODES {
        let p = modes_dir.join(name);
        if !p.exists() {
            write_atomic(&p, body)?;
        }
    }

    crate::plugins::ensure_default_plugins(root);
    Ok(())
}

/// Returns the built-in default system prompt for a shipped mode ID (`prose`, `raw`,
/// `agent-light`, `agent-structured`, `shell-translate`), or `None` for custom modes.
pub fn default_mode_prompt(mode_id: &str) -> Option<String> {
    for (_, body) in DEFAULT_MODES {
        if let Ok(m) = toml::from_str::<ModeProfile>(body) {
            if m.id == mode_id {
                return Some(m.prompt.system);
            }
        }
    }
    None
}

/// Restores `modes/*.toml` (removing custom modes and resetting built-in modes) and
/// `dictionary.toml` back to vaak's shipped defaults. Leaves models, API keys, and history intact.
pub fn reset_default_modes_and_dictionary(root: &Path) -> Result<()> {
    let modes_dir = root.join("modes");
    fs::create_dir_all(&modes_dir)?;
    if let Ok(entries) = fs::read_dir(&modes_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("toml") {
                let _ = fs::remove_file(&p);
            }
        }
    }
    for (name, body) in DEFAULT_MODES {
        write_atomic(&modes_dir.join(name), body)?;
    }
    write_atomic(&root.join("dictionary.toml"), DEFAULT_DICTIONARY_TOML)?;
    Ok(())
}

/// Resolves a sidecar executable (`whisper-server.exe` / `llama-server.exe`), checking the
/// configured relative path first and then scanning `<config_root>/<subdir>` up to 2 levels deep
/// so upstream zip layout variations (e.g. `Release/` vs flat) always work.
pub fn resolve_sidecar_bin(
    config_root: &Path,
    configured: &Path,
    subdir: &str,
    exe_name: &str,
) -> Option<PathBuf> {
    let primary = config_root.join(configured);
    if primary.is_file() {
        return Some(primary);
    }
    let base = config_root.join(subdir);
    let direct = base.join(exe_name);
    if direct.is_file() {
        return Some(direct);
    }
    let release = base.join("Release").join(exe_name);
    if release.is_file() {
        return Some(release);
    }
    if let Ok(entries) = fs::read_dir(&base) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let nested = p.join(exe_name);
                if nested.is_file() {
                    return Some(nested);
                }
                if let Ok(sub_entries) = fs::read_dir(&p) {
                    for sub in sub_entries.flatten() {
                        let sp = sub.path();
                        if sp.is_dir() {
                            let deep = sp.join(exe_name);
                            if deep.is_file() {
                                return Some(deep);
                            }
                        }
                    }
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let sibling = dir.join(exe_name);
                if sibling.is_file() {
                    return Some(sibling);
                }
            }
        }
        if let Ok(path_env) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_env) {
                let candidate = dir.join(exe_name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

pub fn resolve_whisper_bin(config_root: &Path, configured: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    let exe_name = "whisper-server.exe";
    #[cfg(not(windows))]
    let exe_name = "whisper-server";
    resolve_sidecar_bin(config_root, configured, "bin/whisper", exe_name)
}

pub fn resolve_llama_bin(config_root: &Path, configured: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    let exe_name = "llama-server.exe";
    #[cfg(not(windows))]
    let exe_name = "llama-server";
    resolve_sidecar_bin(config_root, configured, "bin/llama", exe_name)
}

/// Resolves `vaak-stt-onnx` (`vaak-stt-onnx.exe` on Windows), checking `<config_root>/<onnx_bin>`
/// first and falling back to `<config_root>/bin/vaak-stt-onnx` and the directory of the running executable.
pub fn resolve_onnx_bin(config_root: &Path, onnx_bin: &Path) -> Option<PathBuf> {
    let primary = config_root.join(onnx_bin);
    if primary.is_file() {
        return Some(primary);
    }
    #[cfg(not(windows))]
    {
        let unix_bin = config_root.join("bin/vaak-stt-onnx");
        if unix_bin.is_file() {
            return Some(unix_bin);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("vaak-stt-onnx.exe");
            if sibling.is_file() {
                return Some(sibling);
            }
            let sibling_unix = dir.join("vaak-stt-onnx");
            if sibling_unix.is_file() {
                return Some(sibling_unix);
            }
        }
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttConfig {
    /// `"local"` (local sidecar) or a key in `[providers]` (or legacy `"groq"`).
    pub provider: String,
    /// Optional model override for the selected external STT provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Local STT engine: `whisper` (whisper-server.exe) or ONNX (`parakeet`, `indic-conformer`, `sensevoice`).
    #[serde(default)]
    pub local_engine: LocalSttEngine,
    /// Path to `vaak-stt-onnx.exe` relative to config root (also searched beside `vaak.exe`).
    #[serde(default = "default_onnx_bin")]
    pub onnx_bin: PathBuf,
    pub local_bin: PathBuf,
    pub local_model: PathBuf,
    pub language: String,
    pub port: u16,
}

impl SttConfig {
    /// Effective local engine (honoring explicit `local_engine`, or inferring from `local_model` path).
    pub fn effective_local_engine(&self) -> LocalSttEngine {
        if self.local_engine != LocalSttEngine::Whisper {
            self.local_engine
        } else {
            LocalSttEngine::infer_from_path(&self.local_model)
        }
    }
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
    /// Parses the embedded `defaults/config.toml` into a fresh default configuration.
    pub fn from_embedded_defaults() -> Result<Self> {
        toml::from_str(DEFAULT_CONFIG_TOML).context("embedded defaults/config.toml is invalid")
    }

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
    let is_standalone_win_shell =
        matches!(proc_lower.as_str(), "powershell.exe" | "pwsh.exe" | "cmd.exe");
    let is_win_shell_tab = ctx.kind == crate::ports::TargetKind::TerminalWsl
        && ctx.wsl.is_none()
        && crate::pipeline::is_windows_shell_title(&ctx.window_title);

    // For a standalone Windows shell (powershell.exe / pwsh.exe / cmd.exe), honour any explicit
    // process rule first (including user overrides or the updated default shell-translate.toml).
    if is_standalone_win_shell {
        if let Some(m) = modes.iter().find(|m| {
            m.matcher
                .processes
                .iter()
                .any(|p| p.eq_ignore_ascii_case(&proc_lower))
        }) {
            return Some(m);
        }
    }

    // Native Windows PowerShell / cmd tab inside Windows Terminal, WezTerm, or Rex (or a
    // standalone Windows shell whose on-disk shell-translate.toml predates Windows process rules):
    // match shell pane commands before falling back to the terminal emulator's AGENT rule.
    if is_win_shell_tab || is_standalone_win_shell {
        let title_lower = ctx.window_title.to_ascii_lowercase();
        let is_cmd = proc_lower == "cmd.exe"
            || title_lower.contains("cmd.exe")
            || title_lower.contains("command prompt");
        let candidates: &[&str] = if is_cmd {
            &["cmd"]
        } else {
            &["powershell", "pwsh"]
        };
        if let Some(m) = modes.iter().find(|m| {
            m.matcher
                .tmux_commands
                .iter()
                .any(|c| candidates.iter().any(|cand| c.eq_ignore_ascii_case(cand)))
        }) {
            return Some(m);
        }
        // Backwards compatibility for pre-existing `%APPDATA%\vaak\modes\shell-translate.toml`
        // files that still have `tmux_commands = ["zsh", "bash", "fish"]`.
        if let Some(m) = modes.iter().find(|m| {
            m.id == "shell-translate"
                && m.matcher.tmux_commands.iter().any(|c| {
                    matches!(c.to_ascii_lowercase().as_str(), "bash" | "zsh" | "fish")
                })
        }) {
            return Some(m);
        }
    }

    let proc_norm = crate::ports::normalize_process_name(&ctx.process_name);
    if let Some(m) = modes.iter().find(|m| {
        m.matcher
            .processes
            .iter()
            .any(|p| crate::ports::normalize_process_name(p) == proc_norm)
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

    #[test]
    fn local_stt_engine_inference_and_catalog() {
        assert_eq!(
            LocalSttEngine::infer_from_path(Path::new("models/parakeet-tdt-0.6b-v3-int8")),
            LocalSttEngine::Parakeet
        );
        assert_eq!(
            LocalSttEngine::infer_from_path(Path::new("models/indic-conformer-600m-int8")),
            LocalSttEngine::IndicConformer
        );
        assert_eq!(
            LocalSttEngine::infer_from_path(Path::new("models/sense-voice-small-int8")),
            LocalSttEngine::Sensevoice
        );
        assert_eq!(
            LocalSttEngine::infer_from_path(Path::new("models/ggml-large-v3-turbo-q5_0.bin")),
            LocalSttEngine::Whisper
        );
        assert!(find_local_stt_catalog("parakeet-tdt-0.6b-v3-int8").is_some());
        assert!(find_local_stt_catalog("indic-conformer-600m-int8").is_some());
        assert!(find_local_stt_catalog("sense-voice-small-int8").is_some());
    }

    #[test]
    fn ensure_default_workspace_seeds_gpu_and_cpu_defaults_without_overwriting() {
        let base = std::env::temp_dir().join(format!(
            "vaak-seed-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));

        // Non-GPU laptop defaults to Parakeet v3 ONNX
        let cpu_root = base.join("cpu");
        ensure_default_workspace(&cpu_root, false).expect("seed cpu workspace");
        let cpu_cfg = VaakConfig::load(&cpu_root.join("config.toml")).expect("load cpu config");
        assert_eq!(cpu_cfg.stt.effective_local_engine(), LocalSttEngine::Parakeet);
        assert!(cpu_root.join("dictionary.toml").is_file());
        assert!(cpu_root.join("modes/prose.toml").is_file());
        assert!(cpu_root.join("plugins/zz-edit.toml").is_file());

        // Second call does NOT overwrite user edits
        let mut edited = cpu_cfg.clone();
        edited.stt.language = "hi".to_string();
        edited.save(&cpu_root.join("config.toml")).unwrap();
        ensure_default_workspace(&cpu_root, true).expect("idempotent re-seed");
        let reloaded = VaakConfig::load(&cpu_root.join("config.toml")).unwrap();
        assert_eq!(reloaded.stt.language, "hi");

        // GPU laptop defaults to Whisper large-v3 turbo on Windows, and bundled ONNX Parakeet on Linux
        let gpu_root = base.join("gpu");
        ensure_default_workspace(&gpu_root, true).expect("seed gpu workspace");
        let gpu_cfg = VaakConfig::load(&gpu_root.join("config.toml")).expect("load gpu config");
        #[cfg(windows)]
        assert_eq!(gpu_cfg.stt.effective_local_engine(), LocalSttEngine::Whisper);
        #[cfg(not(windows))]
        assert_eq!(gpu_cfg.stt.effective_local_engine(), LocalSttEngine::Parakeet);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn resolve_mode_covers_all_builtin_modes_wsl_and_windows_shells() {
        use vaak_bridge_proto::WslContext;

        let modes: Vec<ModeProfile> = DEFAULT_MODES
            .iter()
            .map(|(name, raw)| {
                toml::from_str(raw).unwrap_or_else(|e| panic!("invalid {name}: {e}"))
            })
            .collect();

        let pick = |ctx: &TargetContext, structured: bool, default_id: &str| -> String {
            resolve_mode(&modes, default_id, ctx, structured)
                .expect("should resolve a mode")
                .id
                .clone()
        };

        // 1. Shift+Right Alt override wins everywhere (Chrome, PowerShell, WSL bash).
        let chrome = TargetContext {
            process_name: "chrome.exe".into(),
            window_title: "GitHub".into(),
            ..Default::default()
        };
        assert_eq!(pick(&chrome, false, "prose"), "prose");
        assert_eq!(pick(&chrome, true, "prose"), "agent-structured");

        // 2. WSL bash / zsh / fish -> shell-translate.
        for shell in ["zsh", "bash", "fish"] {
            let wsl_shell = TargetContext {
                process_name: "WindowsTerminal.exe".into(),
                window_title: "Ubuntu".into(),
                wsl: Some(WslContext {
                    leaf_command: Some(shell.into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            assert_eq!(pick(&wsl_shell, false, "prose"), "shell-translate");
            assert_eq!(pick(&wsl_shell, true, "prose"), "agent-structured");
        }

        // 3. WSL coding agents inside terminals -> agent-light.
        for agent in ["claude", "codex", "agy", "herdr", "opencode"] {
            let wsl_agent = TargetContext {
                process_name: "wezterm-gui.exe".into(),
                window_title: "wsl /home/dev/projects/vaak".into(),
                wsl: Some(WslContext {
                    leaf_command: Some(agent.into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            assert_eq!(pick(&wsl_agent, false, "prose"), "agent-light");
        }

        // 4. Standalone Windows PowerShell / pwsh / cmd -> shell-translate.
        for proc_name in ["powershell.exe", "pwsh.exe", "cmd.exe"] {
            let win_shell = TargetContext {
                process_name: proc_name.into(),
                window_title: "Windows PowerShell".into(),
                ..Default::default()
            };
            assert_eq!(pick(&win_shell, false, "prose"), "shell-translate");
        }

        // 5. PowerShell / Command Prompt tabs inside WindowsTerminal / Rex -> shell-translate
        //    (beats the terminal emulator's agent-light process rule).
        for title in [
            "Windows PowerShell",
            "pwsh - C:\\Users\\dev",
            "Command Prompt",
        ] {
            let wt_ps = TargetContext {
                kind: crate::ports::TargetKind::TerminalWsl,
                process_name: "WindowsTerminal.exe".into(),
                window_title: title.into(),
                wsl: None,
                ..Default::default()
            };
            assert_eq!(
                pick(&wt_ps, false, "prose"),
                "shell-translate",
                "title {title:?} inside WindowsTerminal should resolve to shell-translate"
            );
        }

        // 5b. Non-terminal apps whose title mentions PowerShell or a Windows path must NOT route to shell-translate.
        for (proc_name, title) in [
            ("chrome.exe", "PowerShell Documentation - Google Chrome"),
            ("msedge.exe", "pwsh commands - Microsoft Edge"),
            ("notepad.exe", "C:\\Users\\dev\\notes.txt - Notepad"),
        ] {
            let browser = TargetContext {
                kind: crate::ports::TargetKind::WindowsNative,
                process_name: proc_name.into(),
                window_title: title.into(),
                wsl: None,
                ..Default::default()
            };
            assert_eq!(
                pick(&browser, false, "prose"),
                "prose",
                "non-terminal {proc_name:?} titled {title:?} must not route to shell-translate"
            );
        }

        // 6. Legacy on-disk shell-translate.toml (processes = [], tmux_commands = [zsh, bash, fish])
        //    still resolves Windows PowerShell & PowerShell tabs to shell-translate.
        let mut legacy_modes = modes.clone();
        if let Some(sh) = legacy_modes.iter_mut().find(|m| m.id == "shell-translate") {
            sh.matcher.processes.clear();
            sh.matcher.tmux_commands = vec!["zsh".into(), "bash".into(), "fish".into()];
        }
        let legacy_ps = TargetContext {
            process_name: "powershell.exe".into(),
            window_title: "Windows PowerShell".into(),
            ..Default::default()
        };
        assert_eq!(
            resolve_mode(&legacy_modes, "prose", &legacy_ps, false)
                .unwrap()
                .id,
            "shell-translate"
        );

        // 7. Unknown app falls back to default_mode (prose or raw).
        let notepad = TargetContext {
            process_name: "notepad.exe".into(),
            window_title: "Untitled - Notepad".into(),
            ..Default::default()
        };
        assert_eq!(pick(&notepad, false, "prose"), "prose");
        assert_eq!(pick(&notepad, false, "raw"), "raw");
    }
}
