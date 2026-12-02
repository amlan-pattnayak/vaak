use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use regex::Regex;
use reqwest::multipart::{Form, Part};
use serde::Deserialize;
use serde_json::json;

use crate::config::VaakConfig;

/// Manages local `whisper-server` and `llama-server` child processes and cleans them up on Drop.
pub struct SidecarManager {
    whisper: Option<Child>,
    llama: Option<Child>,
    client: reqwest::Client,
    whisper_port: u16,
    llama_port: u16,
}

impl SidecarManager {
    pub fn start(cfg: &VaakConfig, config_root: &Path) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()?;

        let whisper = if cfg.stt.provider == "local" {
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
            Some(
                cmd.spawn()
                    .with_context(|| format!("failed to spawn {}", bin.display()))?,
            )
        } else {
            None
        };

        let llama = if cfg.llm.provider == "local" {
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
                    "--reasoning-budget",
                    "0",
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            Some(
                cmd.spawn()
                    .with_context(|| format!("failed to spawn {}", bin.display()))?,
            )
        } else {
            None
        };

        Ok(Self {
            whisper,
            llama,
            client,
            whisper_port: cfg.stt.port,
            llama_port: cfg.llm.port,
        })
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
        vocab_terms: &[String],
        raw_text: &str,
    ) -> Result<String> {
        let url = format!("http://127.0.0.1:{}/v1/chat/completions", self.llama_port);

        let full_system = if vocab_terms.is_empty() {
            system_prompt.to_string()
        } else {
            format!(
                "{system_prompt}\nPreferred spelling for technical terms (only use if spoken): {}.",
                vocab_terms.join(", ")
            )
        };

        let word_count = raw_text.split_whitespace().count().max(1);
        let dynamic_max_tokens = ((word_count * 2) + 32).min(256);

        let body = json!({
            "messages": [
                { "role": "system", "content": full_system },
                { "role": "user", "content": format!("Clean the following dictated transcript without changing its meaning:\n{raw_text}") }
            ],
            "temperature": 0.1,
            "repeat_penalty": 1.15,
            "max_tokens": dynamic_max_tokens,
            "cache_prompt": false,
            "chat_template_kwargs": { "enable_thinking": false },
            "response_format": {
                "type": "json_schema",
                "json_schema": {
                    "name": "cleaned_transcript",
                    "strict": true,
                    "schema": {
                        "type": "object",
                        "properties": {
                            "text": { "type": "string" }
                        },
                        "required": ["text"],
                        "additionalProperties": false
                    }
                }
            }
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
        #[derive(Deserialize)]
        struct CleanedJson {
            text: String,
        }

        let parsed: ChatResp = resp.json().await?;
        let raw_content = parsed
            .choices
            .first()
            .map(|c| c.message.content.as_str())
            .unwrap_or(raw_text);

        let cleaned = strip_think_tags(raw_content);
        if let Ok(obj) = serde_json::from_str::<CleanedJson>(&cleaned) {
            let candidate = obj.text.trim().to_string();
            // Sanity guard: reject hallucinated prompt echoes or runaway expansions;
            // fall back cleanly to Tier 0 transcript.
            let lower = candidate.to_ascii_lowercase();
            let looks_like_meta = lower.contains("dictated prose")
                || lower.contains("filler words")
                || lower.contains("self-corrections");
            let too_long = candidate.len() > (raw_text.len() * 2 + 40);
            if !candidate.is_empty() && !looks_like_meta && !too_long {
                return Ok(candidate);
            }
        }
        Ok(raw_text.to_string())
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

/// Strips any `<think>...</think>` blocks or orphan leading `...</think>` reasoning.
pub fn strip_think_tags(input: &str) -> String {
    let paired = Regex::new(r"(?s)<think>.*?</think>\s*").expect("valid think regex");
    let after_paired = paired.replace_all(input, "");
    let orphan = Regex::new(r"(?s)^.*?</think>\s*").expect("valid orphan think regex");
    orphan.replace_all(&after_paired, "").trim().to_string()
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
}
