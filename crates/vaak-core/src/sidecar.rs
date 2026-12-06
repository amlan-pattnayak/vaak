use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use anyhow::{anyhow, Context, Result};
use regex::Regex;
use reqwest::multipart::{Form, Part};
use serde::Deserialize;
use serde_json::json;

use crate::config::VaakConfig;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const KEYRING_SERVICE: &str = "vaak";
const KEYRING_GROQ_USER: &str = "groq_api_key";

pub fn get_groq_api_key() -> Result<Option<String>> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_GROQ_USER)?;
    match entry.get_password() {
        Ok(k) if !k.trim().is_empty() => Ok(Some(k)),
        Ok(_) => Ok(None),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(anyhow!("keyring read failed: {e}")),
    }
}

pub fn set_groq_api_key(key: &str) -> Result<()> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_GROQ_USER)?;
    entry
        .set_password(key.trim())
        .map_err(|e| anyhow!("keyring write failed: {e}"))
}

pub fn delete_groq_api_key() -> Result<()> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_GROQ_USER)?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(anyhow!("keyring delete failed: {e}")),
    }
}

/// Verifies a Groq API key with a lightweight GET `/models` request.
pub async fn verify_groq_key(key: &str, base_url: &str) -> bool {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
    {
        Ok(c) => c,
        Err(_) => return false,
    };
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    match client.get(&url).bearer_auth(key.trim()).send().await {
        Ok(resp) => resp.status().is_success(),
        Err(_) => false,
    }
}

/// Manages local `whisper-server` and `llama-server` child processes and cleans them up on Drop.
pub struct SidecarManager {
    whisper: Option<Child>,
    llama: Option<Child>,
    client: reqwest::Client,
    whisper_port: u16,
    llama_port: u16,
}

fn spawn_hidden(cmd: &mut Command) -> std::io::Result<Child> {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn()
}

impl SidecarManager {
    pub fn start(cfg: &VaakConfig, config_root: &Path) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()?;

        let mut mgr = Self {
            whisper: None,
            llama: None,
            client,
            whisper_port: cfg.stt.port,
            llama_port: cfg.llm.port,
        };
        mgr.ensure_started(cfg, config_root)?;
        Ok(mgr)
    }

    pub fn is_whisper_running(&mut self) -> bool {
        if let Some(child) = self.whisper.as_mut() {
            match child.try_wait() {
                Ok(None) => return true,
                _ => {
                    self.whisper = None;
                }
            }
        }
        false
    }

    pub fn is_llama_running(&mut self) -> bool {
        if let Some(child) = self.llama.as_mut() {
            match child.try_wait() {
                Ok(None) => return true,
                _ => {
                    self.llama = None;
                }
            }
        }
        false
    }

    /// Gracefully stops both local GPU sidecars to return VRAM to Windows.
    pub fn unload_idle(&mut self) {
        if let Some(mut c) = self.whisper.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if let Some(mut c) = self.llama.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// Ensures required local sidecars for `cfg` are running (re-spawning if unloaded or exited).
    pub fn ensure_started(&mut self, cfg: &VaakConfig, config_root: &Path) -> Result<()> {
        self.whisper_port = cfg.stt.port;
        self.llama_port = cfg.llm.port;

        if cfg.stt.provider == "local" && !self.is_whisper_running() {
            let bin = config_root.join(&cfg.stt.local_bin);
            let model = config_root.join(&cfg.stt.local_model);
            if !bin.exists() {
                return Err(anyhow!(
                    "whisper-server not found at {} (run scripts/fetch-sidecars.ps1)",
                    bin.display()
                ));
            }
            if !model.exists() {
                return Err(anyhow!(
                    "whisper model not found at {} (run scripts/fetch-models.ps1)",
                    model.display()
                ));
            }
            let bin_dir = bin.parent().unwrap_or(config_root);
            let mut cmd = Command::new(&bin);
            cmd.current_dir(bin_dir)
                .args([
                    "-m",
                    &model.to_string_lossy(),
                    "--host",
                    "127.0.0.1",
                    "--port",
                    &cfg.stt.port.to_string(),
                    "-l",
                    &cfg.stt.language,
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            self.whisper = Some(
                spawn_hidden(&mut cmd)
                    .with_context(|| format!("failed to spawn {}", bin.display()))?,
            );
        }

        if cfg.llm.provider == "local" && !self.is_llama_running() {
            let bin = config_root.join(&cfg.llm.local_bin);
            let model = config_root.join(&cfg.llm.local_model);
            if !bin.exists() {
                return Err(anyhow!(
                    "llama-server not found at {} (run scripts/fetch-sidecars.ps1)",
                    bin.display()
                ));
            }
            if !model.exists() {
                return Err(anyhow!(
                    "llm model not found at {} (run scripts/fetch-models.ps1)",
                    model.display()
                ));
            }
            let bin_dir = bin.parent().unwrap_or(config_root);
            let mut cmd = Command::new(&bin);
            cmd.current_dir(bin_dir)
                .args([
                    "-m",
                    &model.to_string_lossy(),
                    "--host",
                    "127.0.0.1",
                    "--port",
                    &cfg.llm.port.to_string(),
                    "-c",
                    &cfg.llm.ctx_size.to_string(),
                    "-ngl",
                    "99",
                    "-np",
                    "1",
                    "--cache-reuse",
                    "0",
                    "--slot-prompt-similarity",
                    "0.0",
                    "--no-context-shift",
                    "--flash-attn",
                    "off",
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            self.llama = Some(
                spawn_hidden(&mut cmd)
                    .with_context(|| format!("failed to spawn {}", bin.display()))?,
            );
        }

        Ok(())
    }

    pub fn restart_speech(&mut self, cfg: &VaakConfig, config_root: &Path) -> Result<()> {
        if let Some(mut c) = self.whisper.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.ensure_started(cfg, config_root)
    }

    pub fn stop_llama(&mut self) {
        if let Some(mut c) = self.llama.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    pub async fn wait_ready(&self, timeout: Duration) -> Result<()> {
        let deadline = Instant::now() + timeout;

        if self.whisper.is_some() {
            let url = format!("http://127.0.0.1:{}/", self.whisper_port);
            loop {
                if self.client.get(&url).send().await.is_ok() {
                    break;
                }
                if Instant::now() >= deadline {
                    return Err(anyhow!("timed out waiting for whisper-server on {url}"));
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        }

        if self.llama.is_some() {
            let url = format!("http://127.0.0.1:{}/health", self.llama_port);
            loop {
                if let Ok(resp) = self.client.get(&url).send().await {
                    if resp.status().is_success() {
                        break;
                    }
                }
                if Instant::now() >= deadline {
                    return Err(anyhow!("timed out waiting for llama-server on {url}"));
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }

        Ok(())
    }

    pub async fn transcribe_wav(&self, wav_bytes: Vec<u8>, prompt: &str) -> Result<String> {
        let url = format!("http://127.0.0.1:{}/inference", self.whisper_port);
        let file_part = Part::bytes(wav_bytes)
            .file_name("audio.wav")
            .mime_str("audio/wav")?;

        let mut form = Form::new()
            .part("file", file_part)
            .text("response_format", "json")
            .text("temperature", "0.0");

        if !prompt.is_empty() {
            form = form.text("prompt", prompt.to_string());
        }

        let resp = self
            .client
            .post(&url)
            .multipart(form)
            .send()
            .await
            .with_context(|| format!("whisper-server request failed ({url})"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("whisper-server returned {status}: {body}"));
        }

        #[derive(Deserialize)]
        struct WhisperResp {
            text: String,
        }
        let parsed: WhisperResp = resp.json().await?;
        Ok(parsed.text.trim().to_string())
    }

    pub async fn cleanup_text(
        &self,
        system_prompt: &str,
        _vocab_terms: &[String],
        raw_text: &str,
    ) -> Result<String> {
        let url = format!("http://127.0.0.1:{}/v1/chat/completions", self.llama_port);

        // Keep the local 1.7B system prompt short and focused — Whisper + Tier-0 phonetic_map
        // already handle custom vocabulary; stuffing term lists into a 1.7B prompt causes prompt leakage.
        let word_count = raw_text.split_whitespace().count().max(1);
        let dynamic_max_tokens = ((word_count * 2) + 48).min(384);

        let body = json!({
            "messages": [
                { "role": "system", "content": format!("{system_prompt} Output ONLY the cleaned text with no extra words, quotes, or commentary.") },
                { "role": "user", "content": raw_text }
            ],
            "temperature": 0.0,
            "repeat_penalty": 1.18,
            "max_tokens": dynamic_max_tokens,
            "cache_prompt": false,
            "chat_template_kwargs": { "enable_thinking": false }
        });

        let resp = self
            .client
            .post(&url)
            .json(&body)
            .send()
            .await
            .with_context(|| format!("llama-server request failed ({url})"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("llama-server returned {status}: {err_body}"));
        }

        #[derive(Deserialize)]
        struct ChoiceMsg {
            content: String,
        }
        #[derive(Deserialize)]
        struct Choice {
            message: ChoiceMsg,
        }
        #[derive(Deserialize)]
        struct ChatResp {
            choices: Vec<Choice>,
        }

        let parsed: ChatResp = resp.json().await?;
        let raw_content = parsed
            .choices
            .first()
            .map(|c| c.message.content.as_str())
            .unwrap_or(raw_text);

        let candidate = strip_think_tags(raw_content)
            .trim_matches(|c| c == '"' || c == '\'')
            .trim()
            .to_string();
        // Sanity guard: reject hallucinated prompt echoes, runaway expansions, severe truncations
        // (dropping >35% of words), unexpected non-Latin glitch tokens, or repetition loops;
        // fall back cleanly to Tier 0 transcript so transcription quality NEVER degrades.
        let lower = candidate.to_ascii_lowercase();
        let looks_like_meta = lower.contains("dictated prose")
            || lower.contains("filler words")
            || lower.contains("self-corrections")
            || lower.contains("spelling for technical terms")
            || lower.contains("only use if spoken")
            || lower.contains("for chat, email, and notes")
            || lower.contains("<tool_response>");
        let cand_words = candidate.split_whitespace().count();
        let too_short = word_count >= 6 && cand_words * 100 < word_count * 65;
        let too_long = candidate.len() > (raw_text.len() * 3 / 2 + 32);
        let loops = has_repetition_loop(&candidate);
        let script_glitch = !raw_text.chars().any(is_unexpected_script)
            && candidate.chars().any(is_unexpected_script);
        let drifted = word_count >= 5 && hallucinated_novel_words(raw_text, &candidate);
        if !candidate.is_empty()
            && !looks_like_meta
            && !too_short
            && !too_long
            && !loops
            && !script_glitch
            && !drifted
        {
            return Ok(candidate);
        }
        Ok(raw_text.to_string())
    }

    /// Direct selection-editing / transformation call against local `llama-server`
    /// (without the dictation-cleanup wrapper used by `cleanup_text`).
    pub async fn transform_text(
        &self,
        system_prompt: &str,
        user_content: &str,
    ) -> Result<String> {
        let url = format!("http://127.0.0.1:{}/v1/chat/completions", self.llama_port);
        let word_count = user_content.split_whitespace().count().max(1);
        let max_tokens = (word_count * 2 + 96).min(512);

        let body = json!({
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_content }
            ],
            "temperature": 0.1,
            "repeat_penalty": 1.2,
            "frequency_penalty": 0.2,
            "max_tokens": max_tokens,
            "cache_prompt": false,
            "chat_template_kwargs": { "enable_thinking": false }
        });

        let resp = self
            .client
            .post(&url)
            .json(&body)
            .send()
            .await
            .with_context(|| format!("llama-server request failed ({url})"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("llama-server returned {status}: {err_body}"));
        }

        #[derive(Deserialize)]
        struct ChoiceMsg {
            content: String,
        }
        #[derive(Deserialize)]
        struct Choice {
            message: ChoiceMsg,
        }
        #[derive(Deserialize)]
        struct ChatResp {
            choices: Vec<Choice>,
        }

        let parsed: ChatResp = resp.json().await?;
        let raw_content = parsed
            .choices
            .first()
            .map(|c| c.message.content.as_str())
            .unwrap_or("");
        let cleaned = strip_think_tags(raw_content).trim().to_string();
        if !user_content.chars().any(is_unexpected_script)
            && cleaned.chars().any(is_unexpected_script)
        {
            return Err(anyhow!("local LLM emitted unexpected non-Latin script"));
        }
        Ok(cleaned)
    }

    /// Direct selection-editing / transformation call against Groq's OpenAI-compatible endpoint.
    pub async fn transform_groq(
        &self,
        cfg: &VaakConfig,
        system_prompt: &str,
        user_content: &str,
    ) -> Result<String> {
        let api_key = get_groq_api_key()?
            .ok_or_else(|| anyhow!("Groq API key not found in Windows Credential Manager"))?;
        let url = format!(
            "{}/chat/completions",
            cfg.byok.groq.base_url.trim_end_matches('/')
        );

        let body = json!({
            "model": cfg.byok.groq.llm_model,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_content }
            ],
            "temperature": 0.1,
            "max_tokens": 512
        });

        let resp = self
            .client
            .post(&url)
            .bearer_auth(api_key)
            .json(&body)
            .send()
            .await
            .with_context(|| format!("Groq LLM request failed ({url})"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("Groq LLM returned {status}: {err_body}"));
        }

        #[derive(Deserialize)]
        struct Msg {
            content: String,
        }
        #[derive(Deserialize)]
        struct Choice {
            message: Msg,
        }
        #[derive(Deserialize)]
        struct Resp {
            choices: Vec<Choice>,
        }
        let parsed: Resp = resp.json().await?;
        Ok(parsed
            .choices
            .first()
            .map(|c| c.message.content.trim().to_string())
            .unwrap_or_default())
    }

    /// Cloud BYOK speech-to-text via Groq's OpenAI-compatible `/audio/transcriptions` endpoint.
    pub async fn transcribe_groq(
        &self,
        cfg: &VaakConfig,
        wav_bytes: Vec<u8>,
        prompt: &str,
    ) -> Result<String> {
        let api_key = get_groq_api_key()?
            .ok_or_else(|| anyhow!("Groq API key not found in Windows Credential Manager"))?;
        let url = format!(
            "{}/audio/transcriptions",
            cfg.byok.groq.base_url.trim_end_matches('/')
        );
        let file_part = Part::bytes(wav_bytes)
            .file_name("audio.wav")
            .mime_str("audio/wav")?;

        let mut form = Form::new()
            .part("file", file_part)
            .text("model", cfg.byok.groq.stt_model.clone())
            .text("response_format", "json")
            .text("temperature", "0");
        if !cfg.stt.language.is_empty() && cfg.stt.language != "auto" {
            form = form.text("language", cfg.stt.language.clone());
        }
        if !prompt.is_empty() {
            form = form.text("prompt", prompt.to_string());
        }

        let resp = self
            .client
            .post(&url)
            .bearer_auth(api_key)
            .multipart(form)
            .send()
            .await
            .with_context(|| format!("Groq STT request failed ({url})"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("Groq STT returned {status}: {body}"));
        }

        #[derive(Deserialize)]
        struct GroqSttResp {
            text: String,
        }
        let parsed: GroqSttResp = resp.json().await?;
        Ok(parsed.text.trim().to_string())
    }

    /// Cloud BYOK text cleanup via Groq's OpenAI-compatible `/chat/completions` endpoint.
    pub async fn cleanup_groq(
        &self,
        cfg: &VaakConfig,
        system_prompt: &str,
        vocab_terms: &[String],
        raw_text: &str,
    ) -> Result<String> {
        let api_key = get_groq_api_key()?
            .ok_or_else(|| anyhow!("Groq API key not found in Windows Credential Manager"))?;
        let url = format!(
            "{}/chat/completions",
            cfg.byok.groq.base_url.trim_end_matches('/')
        );

        let full_system = if vocab_terms.is_empty() {
            system_prompt.to_string()
        } else {
            format!(
                "{system_prompt}\nPreferred spelling for technical terms (only use if spoken): {}.",
                vocab_terms.join(", ")
            )
        };

        let body = json!({
            "model": cfg.byok.groq.llm_model,
            "messages": [
                { "role": "system", "content": full_system },
                { "role": "user", "content": raw_text }
            ],
            "temperature": 0.1,
            "max_tokens": 512
        });

        let resp = self
            .client
            .post(&url)
            .bearer_auth(api_key)
            .json(&body)
            .send()
            .await
            .with_context(|| format!("Groq LLM request failed ({url})"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("Groq LLM returned {status}: {err_body}"));
        }

        #[derive(Deserialize)]
        struct Msg {
            content: String,
        }
        #[derive(Deserialize)]
        struct Choice {
            message: Msg,
        }
        #[derive(Deserialize)]
        struct Resp {
            choices: Vec<Choice>,
        }
        let parsed: Resp = resp.json().await?;
        let text = parsed
            .choices
            .first()
            .map(|c| c.message.content.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| raw_text.to_string());
        Ok(text)
    }
}

impl Drop for SidecarManager {
    fn drop(&mut self) {
        if let Some(mut c) = self.whisper.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if let Some(mut c) = self.llama.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Detects Cyrillic / Thai / CJK / Arabic glitch tokens occasionally emitted by small quantized models on English input.
fn is_unexpected_script(c: char) -> bool {
    ('\u{0400}'..='\u{04FF}').contains(&c) // Cyrillic
        || ('\u{0600}'..='\u{06FF}').contains(&c) // Arabic
        || ('\u{0E00}'..='\u{0E7F}').contains(&c) // Thai
        || ('\u{4E00}'..='\u{9FFF}').contains(&c) // CJK
}

/// Rejects cleanup outputs where >35% of words never appeared in the spoken transcript
/// (catches KV-cache bleed or hallucinated clauses injected by small local LLMs).
fn hallucinated_novel_words(raw: &str, candidate: &str) -> bool {
    let norm = |s: &str| -> Vec<String> {
        s.split_whitespace()
            .map(|w| {
                w.trim_matches(|c: char| !c.is_alphanumeric())
                    .to_ascii_lowercase()
            })
            .filter(|w| w.len() >= 3)
            .collect()
    };
    let raw_set: std::collections::HashSet<String> = norm(raw).into_iter().collect();
    let cand_words = norm(candidate);
    if cand_words.len() < 4 || raw_set.is_empty() {
        return false;
    }
    let novel = cand_words.iter().filter(|w| !raw_set.contains(*w)).count();
    novel * 100 > cand_words.len() * 35
}

/// Strips any `<think>...</think>` blocks, orphan leading `...</think>` reasoning, or `<tool_response>` tags.
pub fn strip_think_tags(input: &str) -> String {
    let paired = Regex::new(r"(?s)<think>.*?</think>\s*").expect("valid think regex");
    let after_paired = paired.replace_all(input, "");
    let orphan = Regex::new(r"(?s)^.*?</think>\s*").expect("valid orphan think regex");
    let after_orphan = orphan.replace_all(&after_paired, "");
    let tool = Regex::new(r"(?s)</?tool_response>\s*").expect("valid tool regex");
    tool.replace_all(&after_orphan, "").trim().to_string()
}

/// Detects degenerate small-LLM repetition loops (e.g. the same 6+ word phrase repeated twice).
pub fn has_repetition_loop(input: &str) -> bool {
    let words: Vec<&str> = input.split_whitespace().collect();
    if words.len() < 12 {
        return false;
    }
    let window = 6;
    let mut seen = std::collections::HashSet::new();
    for slice in words.windows(window) {
        let key = slice.join(" ").to_ascii_lowercase();
        if !seen.insert(key) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_qwen_think_blocks() {
        assert_eq!(
            strip_think_tags("<think>\ninternal reasoning\n</think>\nInspect tmux routing."),
            "Inspect tmux routing."
        );
    }

    #[test]
    fn detects_small_llm_repetition_loops() {
        assert!(has_repetition_loop(
            "It comes up and then says no audio found. And sometimes even if the audio is found it comes up and then says no audio found."
        ));
        assert!(!has_repetition_loop(
            "Fix the audio capture loop so it recovers cleanly after sleep and resume."
        ));
    }
}
