use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use anyhow::{anyhow, Context, Result};
use regex::Regex;
use reqwest::multipart::{Form, Part};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::config::{
    is_local_stt_model_ready, resolve_llama_bin, resolve_onnx_bin, resolve_whisper_bin,
    LocalSttEngine, ProviderConfig, ProviderPreset, VaakConfig,
};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const KEYRING_SERVICE: &str = "vaak";
const KEYRING_GROQ_USER: &str = "groq_api_key";

fn keyring_get(user: &str) -> Result<Option<String>> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, user)?;
    match entry.get_password() {
        Ok(k) if !k.trim().is_empty() => Ok(Some(k)),
        Ok(_) => Ok(None),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(anyhow!("keyring read failed: {e}")),
    }
}

fn keyring_set(user: &str, value: &str) -> Result<()> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, user)?;
    entry
        .set_password(value.trim())
        .map_err(|e| anyhow!("keyring write failed: {e}"))
}

fn keyring_delete(user: &str) -> Result<()> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, user)?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(anyhow!("keyring delete failed: {e}")),
    }
}

pub fn get_provider_api_key(id: &str) -> Result<Option<String>> {
    if let Some(k) = keyring_get(&format!("provider:{id}:api_key"))? {
        return Ok(Some(k));
    }
    if id == "groq" {
        return keyring_get(KEYRING_GROQ_USER);
    }
    Ok(None)
}

pub fn set_provider_api_key(id: &str, key: &str) -> Result<()> {
    keyring_set(&format!("provider:{id}:api_key"), key)?;
    if id == "groq" {
        let _ = keyring_set(KEYRING_GROQ_USER, key);
    }
    Ok(())
}

pub fn delete_provider_api_key(id: &str) -> Result<()> {
    keyring_delete(&format!("provider:{id}:api_key"))?;
    if id == "groq" {
        let _ = keyring_delete(KEYRING_GROQ_USER);
    }
    Ok(())
}

pub fn get_provider_gateway_token(id: &str) -> Result<Option<String>> {
    keyring_get(&format!("provider:{id}:gateway_token"))
}

pub fn set_provider_gateway_token(id: &str, token: &str) -> Result<()> {
    keyring_set(&format!("provider:{id}:gateway_token"), token)
}

pub fn delete_provider_gateway_token(id: &str) -> Result<()> {
    keyring_delete(&format!("provider:{id}:gateway_token"))
}

pub fn get_groq_api_key() -> Result<Option<String>> {
    get_provider_api_key("groq")
}

pub fn set_groq_api_key(key: &str) -> Result<()> {
    set_provider_api_key("groq", key)
}

pub fn delete_groq_api_key() -> Result<()> {
    delete_provider_api_key("groq")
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderCheckResult {
    pub ok: bool,
    pub models: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn apply_provider_headers(
    mut req: reqwest::RequestBuilder,
    provider: &ProviderConfig,
    api_key: Option<&str>,
    gateway_token: Option<&str>,
) -> reqwest::RequestBuilder {
    let key = api_key.map(str::trim).filter(|s| !s.is_empty());
    let gw_tok = gateway_token.map(str::trim).filter(|s| !s.is_empty());
    if let Some(k) = key {
        req = req.bearer_auth(k);
    }
    match provider.preset {
        ProviderPreset::Openrouter => {
            req = req
                .header("HTTP-Referer", "https://github.com/amlan-pattnayak/vaak")
                .header("X-Title", "vaak");
        }
        ProviderPreset::CloudflareAiGateway => {
            if let Some(gw) = provider
                .gateway_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                req = req.header("cf-aig-gateway-id", gw);
            }
            // Authenticated gateways expect `cf-aig-authorization: Bearer <token>`.
            // In Unified Billing / CF-stored BYOK mode the user provides only one CF token (`api_key`);
            // in dual-key BYOK mode `gateway_token` carries the CF token while `api_key` is upstream.
            if let Some(tok) = gw_tok.or(key) {
                req = req.header("cf-aig-authorization", format!("Bearer {tok}"));
            }
        }
        _ => {}
    }
    req
}

pub fn build_provider_chat_body(
    provider: &ProviderConfig,
    model: &str,
    system_prompt: &str,
    user_content: &str,
    max_tokens: usize,
    temperature: f64,
) -> serde_json::Value {
    let mut body = json!({
        "model": model,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_content }
        ],
        "temperature": temperature,
        "max_tokens": max_tokens
    });
    if let Some(obj) = body.as_object_mut() {
        match provider.preset {
            ProviderPreset::Openrouter => {
                obj.insert(
                    "reasoning".to_string(),
                    json!({ "effort": "none", "exclude": true }),
                );
            }
            ProviderPreset::Ollama | ProviderPreset::OllamaCloud => {
                obj.insert("reasoning_effort".to_string(), json!("none"));
            }
            _ => {}
        }
    }
    body
}

pub fn parse_models_response(body: &str) -> Vec<String> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(body) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                if !id.trim().is_empty() {
                    out.push(id.trim().to_string());
                }
            }
        }
    } else if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(name) = item
                .get("name")
                .or_else(|| item.get("id"))
                .and_then(|v| v.as_str())
            {
                if !name.trim().is_empty() {
                    out.push(name.trim().to_string());
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

async fn probe_chat_completion(
    client: &reqwest::Client,
    provider: &ProviderConfig,
    api_key: Option<&str>,
    gateway_token: Option<&str>,
) -> ProviderCheckResult {
    let base_url = provider.effective_base_url();
    let model = provider.effective_model();
    if model.is_empty() {
        return ProviderCheckResult {
            ok: false,
            models: Vec::new(),
            error: Some("Enter a model ID to test this provider.".to_string()),
        };
    }
    let url = format!("{base_url}/chat/completions");
    let body = build_provider_chat_body(provider, &model, "Reply with ok.", "hi", 4, 0.0);
    let req = apply_provider_headers(client.post(&url).json(&body), provider, api_key, gateway_token);
    match req.send().await {
        Ok(resp) if resp.status().is_success() => ProviderCheckResult {
            ok: true,
            models: vec![model],
            error: None,
        },
        Ok(resp) => {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            let brief: String = txt.chars().take(180).collect();
            ProviderCheckResult {
                ok: false,
                models: Vec::new(),
                error: Some(format!("HTTP {status}: {brief}")),
            }
        }
        Err(e) => ProviderCheckResult {
            ok: false,
            models: Vec::new(),
            error: Some(format!("Could not reach server: {e}")),
        },
    }
}

/// Verifies a provider configuration and discovers available models when supported.
pub async fn check_provider(
    provider: &ProviderConfig,
    api_key: Option<&str>,
    gateway_token: Option<&str>,
) -> ProviderCheckResult {
    let base_url = provider.effective_base_url();
    if base_url.is_empty() {
        let msg = if provider.preset == ProviderPreset::CloudflareAiGateway {
            "Enter your Cloudflare Account ID (or a custom Gateway URL)."
        } else {
            "Enter a server address."
        };
        return ProviderCheckResult {
            ok: false,
            models: Vec::new(),
            error: Some(msg.to_string()),
        };
    }
    if provider.preset == ProviderPreset::CloudflareAiGateway
        && provider.base_url.trim().is_empty()
        && provider
            .gateway_id
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
    {
        return ProviderCheckResult {
            ok: false,
            models: Vec::new(),
            error: Some("Enter your Cloudflare Gateway ID.".to_string()),
        };
    }

    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return ProviderCheckResult {
                ok: false,
                models: Vec::new(),
                error: Some(e.to_string()),
            };
        }
    };

    // Cloudflare AI Gateway has no unified /models catalog — probe chat/completions directly.
    if provider.preset == ProviderPreset::CloudflareAiGateway {
        return probe_chat_completion(&client, provider, api_key, gateway_token).await;
    }

    // Sarvam AI uses `api-subscription-key` and has no /models catalog; probe /speech-to-text auth.
    if provider.preset == ProviderPreset::Sarvam {
        let Some(k) = api_key.map(str::trim).filter(|s| !s.is_empty()) else {
            return ProviderCheckResult {
                ok: false,
                models: Vec::new(),
                error: Some("Enter your Sarvam AI subscription key.".to_string()),
            };
        };
        let probe_url = format!("{base_url}/speech-to-text");
        match client
            .post(&probe_url)
            .header("api-subscription-key", k)
            .multipart(Form::new())
            .send()
            .await
        {
            Ok(resp) if resp.status().as_u16() == 401 || resp.status().as_u16() == 403 => {
                return ProviderCheckResult {
                    ok: false,
                    models: Vec::new(),
                    error: Some(format!("Sarvam AI rejected that key (HTTP {}).", resp.status())),
                };
            }
            Ok(_) => {
                return ProviderCheckResult {
                    ok: true,
                    models: vec!["saaras:v4".to_string()],
                    error: None,
                };
            }
            Err(e) => {
                return ProviderCheckResult {
                    ok: false,
                    models: Vec::new(),
                    error: Some(format!("Could not reach Sarvam AI: {e}")),
                };
            }
        }
    }

    // ElevenLabs uses `xi-api-key` and verifies via GET /user.
    if provider.preset == ProviderPreset::Elevenlabs {
        let Some(k) = api_key.map(str::trim).filter(|s| !s.is_empty()) else {
            return ProviderCheckResult {
                ok: false,
                models: Vec::new(),
                error: Some("Enter your ElevenLabs API key.".to_string()),
            };
        };
        let probe_url = format!("{base_url}/user");
        match client.get(&probe_url).header("xi-api-key", k).send().await {
            Ok(resp) if resp.status().is_success() => {
                return ProviderCheckResult {
                    ok: true,
                    models: vec!["scribe_v2".to_string()],
                    error: None,
                };
            }
            Ok(resp) => {
                return ProviderCheckResult {
                    ok: false,
                    models: Vec::new(),
                    error: Some(format!("ElevenLabs rejected that key (HTTP {}).", resp.status())),
                };
            }
            Err(e) => {
                return ProviderCheckResult {
                    ok: false,
                    models: Vec::new(),
                    error: Some(format!("Could not reach ElevenLabs: {e}")),
                };
            }
        }
    }

    // OpenRouter's /models endpoint is public, so verify the API key explicitly via /key first.
    if provider.preset == ProviderPreset::Openrouter {
        let key_url = format!("{base_url}/key");
        let key_req = apply_provider_headers(client.get(&key_url), provider, api_key, gateway_token);
        match key_req.send().await {
            Ok(resp) if resp.status().is_success() => {}
            Ok(resp) => {
                let status = resp.status();
                let txt = resp.text().await.unwrap_or_default();
                let brief: String = txt.chars().take(180).collect();
                return ProviderCheckResult {
                    ok: false,
                    models: Vec::new(),
                    error: Some(format!("OpenRouter rejected key (HTTP {status}): {brief}")),
                };
            }
            Err(e) => {
                return ProviderCheckResult {
                    ok: false,
                    models: Vec::new(),
                    error: Some(format!("Could not reach OpenRouter: {e}")),
                };
            }
        }
    }

    let url = format!("{base_url}/models");
    let req = apply_provider_headers(client.get(&url), provider, api_key, gateway_token);
    match req.send().await {
        Ok(resp) if resp.status().is_success() => {
            let txt = resp.text().await.unwrap_or_default();
            let models = parse_models_response(&txt);
            ProviderCheckResult {
                ok: true,
                models,
                error: None,
            }
        }
        Ok(resp) if resp.status().as_u16() == 404 || resp.status().as_u16() == 405 => {
            // Some OpenAI-compatible proxies omit /models; fall back to a minimal chat probe.
            probe_chat_completion(&client, provider, api_key, gateway_token).await
        }
        Ok(resp) => {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            let brief: String = txt.chars().take(180).collect();
            ProviderCheckResult {
                ok: false,
                models: Vec::new(),
                error: Some(format!("HTTP {status}: {brief}")),
            }
        }
        Err(e) => ProviderCheckResult {
            ok: false,
            models: Vec::new(),
            error: Some(format!("Could not reach server: {e}")),
        },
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

fn spawn_hidden(cmd: &mut Command, lib_dir: Option<&Path>) -> std::io::Result<Child> {
    #[cfg(windows)]
    {
        let _ = lib_dir;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(dir) = lib_dir {
            let mut paths = vec![dir.to_path_buf()];
            if let Some(existing) = std::env::var_os("LD_LIBRARY_PATH") {
                paths.extend(std::env::split_paths(&existing));
            }
            if let Ok(joined) = std::env::join_paths(paths) {
                cmd.env("LD_LIBRARY_PATH", joined);
            }
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = lib_dir;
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

    /// Process ids of the model servers that are running, for adding up vaak's memory.
    pub fn pids(&self) -> Vec<u32> {
        self.whisper.iter().chain(self.llama.iter()).map(|c| c.id()).collect()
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

        if matches!(cfg.resolve_stt(), crate::config::ResolvedStt::LocalSidecar)
            && !self.is_whisper_running()
        {
            let engine = cfg.stt.effective_local_engine();
            let model = config_root.join(&cfg.stt.local_model);
            match engine {
                LocalSttEngine::Whisper => {
                    let bin = resolve_whisper_bin(config_root, &cfg.stt.local_bin).ok_or_else(
                        || {
                            anyhow!(
                                "whisper-server not found under {} (download a Whisper model in Settings → Models)",
                                config_root.join("bin/whisper").display()
                            )
                        },
                    )?;
                    if !model.is_file() {
                        return Err(anyhow!(
                            "whisper model not found at {} (download it in Models)",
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
                        spawn_hidden(&mut cmd, Some(bin_dir))
                            .with_context(|| format!("failed to spawn {}", bin.display()))?,
                    );
                }
                onnx_engine => {
                    let bin = resolve_onnx_bin(config_root, &cfg.stt.onnx_bin).ok_or_else(|| {
                        anyhow!(
                            "vaak-stt-onnx not found beside vaak or at {}",
                            config_root.join(&cfg.stt.onnx_bin).display()
                        )
                    })?;
                    if !is_local_stt_model_ready(&model, onnx_engine) {
                        return Err(anyhow!(
                            "{} model files incomplete at {} (download it in Models)",
                            onnx_engine.as_str(),
                            model.display()
                        ));
                    }
                    let bin_dir = bin.parent().unwrap_or(config_root);
                    let mut cmd = Command::new(&bin);
                    cmd.current_dir(bin_dir)
                        .args([
                            "--engine",
                            onnx_engine.as_str(),
                            "--model-dir",
                            &model.to_string_lossy(),
                            "--host",
                            "127.0.0.1",
                            "--port",
                            &cfg.stt.port.to_string(),
                            "--language",
                            &cfg.stt.language,
                        ])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null());
                    self.whisper = Some(
                        spawn_hidden(&mut cmd, Some(bin_dir))
                            .with_context(|| format!("failed to spawn {}", bin.display()))?,
                    );
                }
            }
        }

        if cfg.llm.provider == "local" && !self.is_llama_running() {
            let bin = resolve_llama_bin(config_root, &cfg.llm.local_bin).ok_or_else(|| {
                anyhow!(
                    "llama-server not found under {} (download Qwen3 1.7B in Settings → Models)",
                    config_root.join("bin/llama").display()
                )
            })?;
            let model = config_root.join(&cfg.llm.local_model);
            if !model.exists() {
                return Err(anyhow!(
                    "llm model not found at {} (download Qwen3 1.7B in Settings → Models)",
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
                spawn_hidden(&mut cmd, Some(bin_dir))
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

    pub fn stop_whisper(&mut self) {
        if let Some(mut c) = self.whisper.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// Waits for the engines to answer, for at most `timeout`. Each probe is cut off at what
    /// is left of it: the client's own limit is 30 s a request, so a server that accepted a
    /// connection and then said nothing could otherwise hold this well past `timeout`, and
    /// Settings budgets its own waits on that figure.
    pub async fn wait_ready(&self, timeout: Duration) -> Result<()> {
        let deadline = Instant::now() + timeout;
        let left = || deadline.saturating_duration_since(Instant::now());

        if self.whisper.is_some() {
            let url = format!("http://127.0.0.1:{}/", self.whisper_port);
            loop {
                let probe = tokio::time::timeout(left(), self.client.get(&url).send()).await;
                if matches!(probe, Ok(Ok(_))) {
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
                let probe = tokio::time::timeout(left(), self.client.get(&url).send()).await;
                if let Ok(Ok(resp)) = probe {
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
        self.transcribe_wav_lang(wav_bytes, prompt, "").await
    }

    pub async fn transcribe_wav_lang(
        &self,
        wav_bytes: Vec<u8>,
        prompt: &str,
        language: &str,
    ) -> Result<String> {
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
        if !language.is_empty() {
            form = form.text("language", language.to_string());
        }

        let resp = self
            .client
            .post(&url)
            .multipart(form)
            .send()
            .await
            .with_context(|| format!("local STT request failed ({url})"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("local STT server returned {status}: {body}"));
        }

        #[derive(Deserialize)]
        struct WhisperResp {
            text: String,
        }
        let parsed: WhisperResp = resp.json().await?;
        Ok(parsed.text.trim().to_string())
    }

    /// Runs the local LLM on `raw_text` and says whether its output passed the sanity guard.
    pub async fn cleanup_text_checked(
        &self,
        system_prompt: &str,
        _vocab_terms: &[String],
        raw_text: &str,
    ) -> Result<CleanupVerdict> {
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

        Ok(judge_cleanup(raw_text, raw_content))
    }

    /// `cleanup_text_checked`, but a rejected output becomes the input text (the Tier 0
    /// transcript), so transcription quality never degrades.
    pub async fn cleanup_text(
        &self,
        system_prompt: &str,
        vocab_terms: &[String],
        raw_text: &str,
    ) -> Result<String> {
        Ok(
            match self
                .cleanup_text_checked(system_prompt, vocab_terms, raw_text)
                .await?
            {
                CleanupVerdict::Accepted(text) => text,
                CleanupVerdict::Rejected { .. } => raw_text.to_string(),
            },
        )
    }

    /// Runs a transform mode (`shell-translate`, `agent-structured`, or any `Strong`/`Byok` mode)
    /// against local `llama-server` without the dictation-cleanup length/novel-word guards.
    pub async fn transform_mode_checked(
        &self,
        system_prompt: &str,
        raw_text: &str,
        is_shell: bool,
    ) -> Result<CleanupVerdict> {
        let raw_content = self.transform_text(system_prompt, raw_text).await?;
        Ok(judge_transform(raw_text, &raw_content, is_shell))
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
            .ok_or_else(|| anyhow!("Groq API key not found in OS credential store"))?;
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
            .ok_or_else(|| anyhow!("Groq API key not found in OS credential store"))?;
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

    /// Cloud or external Speech-to-Text across OpenAI-compatible `/audio/transcriptions` providers
    /// (Groq, OpenAI, Hugging Face Router, Mistral Voxtral, Fireworks, Together, Custom) as well as
    /// specialized Indian/multilingual APIs (Sarvam AI `saaras:v4`, ElevenLabs `scribe_v2`).
    pub async fn transcribe_provider(
        &self,
        id: &str,
        provider: &ProviderConfig,
        model: &str,
        language: &str,
        wav_bytes: Vec<u8>,
        prompt: &str,
    ) -> Result<String> {
        let api_key = get_provider_api_key(id)?;
        if provider.preset.requires_api_key() && api_key.is_none() {
            return Err(anyhow!(
                "API key for '{}' not found in OS credential store",
                provider.label
            ));
        }

        match provider.preset {
            ProviderPreset::Sarvam => {
                let key = api_key.ok_or_else(|| anyhow!("Sarvam AI key missing"))?;
                let base = provider.effective_stt_base_url();
                let url = format!("{base}/speech-to-text");
                let file_part = Part::bytes(wav_bytes)
                    .file_name("audio.wav")
                    .mime_str("audio/wav")?;
                let form = Form::new()
                    .part("file", file_part)
                    .text("model", model.to_string())
                    .text("language_code", sarvam_language_code(language).to_string())
                    .text("mode", "transcribe");
                let resp = self
                    .client
                    .post(&url)
                    .header("api-subscription-key", key.trim())
                    .multipart(form)
                    .send()
                    .await
                    .with_context(|| format!("Sarvam AI STT request failed ({url})"))?;
                if !resp.status().is_success() {
                    let status = resp.status();
                    let body = resp.text().await.unwrap_or_default();
                    return Err(anyhow!("Sarvam AI STT returned {status}: {body}"));
                }
                #[derive(Deserialize)]
                struct SarvamResp {
                    #[serde(default)]
                    transcript: String,
                }
                let parsed: SarvamResp = resp.json().await?;
                Ok(parsed.transcript.trim().to_string())
            }
            ProviderPreset::Elevenlabs => {
                let key = api_key.ok_or_else(|| anyhow!("ElevenLabs API key missing"))?;
                let base = provider.effective_stt_base_url();
                let url = format!("{base}/speech-to-text");
                let file_part = Part::bytes(wav_bytes)
                    .file_name("audio.wav")
                    .mime_str("audio/wav")?;
                let mut form = Form::new()
                    .part("file", file_part)
                    .text("model_id", model.to_string());
                if !language.is_empty() && language != "auto" {
                    form = form.text("language_code", language.to_string());
                }
                let resp = self
                    .client
                    .post(&url)
                    .header("xi-api-key", key.trim())
                    .multipart(form)
                    .send()
                    .await
                    .with_context(|| format!("ElevenLabs STT request failed ({url})"))?;
                if !resp.status().is_success() {
                    let status = resp.status();
                    let body = resp.text().await.unwrap_or_default();
                    return Err(anyhow!("ElevenLabs STT returned {status}: {body}"));
                }
                #[derive(Deserialize)]
                struct ElResp {
                    #[serde(default)]
                    text: String,
                }
                let parsed: ElResp = resp.json().await?;
                Ok(parsed.text.trim().to_string())
            }
            _ => {
                let base = provider.effective_stt_base_url();
                if base.is_empty() {
                    return Err(anyhow!("provider '{id}' has no server address configured"));
                }
                let url = format!("{base}/audio/transcriptions");
                let file_part = Part::bytes(wav_bytes)
                    .file_name("audio.wav")
                    .mime_str("audio/wav")?;
                let mut form = Form::new()
                    .part("file", file_part)
                    .text("model", model.to_string())
                    .text("response_format", "json")
                    .text("temperature", "0");
                if !language.is_empty() && language != "auto" {
                    form = form.text("language", language.to_string());
                }
                // Mistral Voxtral uses `context_bias` rather than `prompt`, so omit `prompt` for Mistral.
                if !prompt.is_empty() && provider.preset != ProviderPreset::Mistral {
                    form = form.text("prompt", prompt.to_string());
                }
                let mut req = self.client.post(&url).multipart(form);
                if let Some(k) = api_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    req = req.bearer_auth(k);
                }
                let resp = req
                    .send()
                    .await
                    .with_context(|| format!("{} STT request failed ({url})", provider.label))?;
                if !resp.status().is_success() {
                    let status = resp.status();
                    let body = resp.text().await.unwrap_or_default();
                    return Err(anyhow!("{} STT returned {status}: {body}", provider.label));
                }
                #[derive(Deserialize)]
                struct OaiSttResp {
                    #[serde(default)]
                    text: String,
                }
                let parsed: OaiSttResp = resp.json().await?;
                Ok(parsed.text.trim().to_string())
            }
        }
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
            .ok_or_else(|| anyhow!("Groq API key not found in OS credential store"))?;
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

    async fn send_provider_chat(
        &self,
        provider: &ProviderConfig,
        model: &str,
        system_prompt: &str,
        user_content: &str,
        max_tokens: usize,
        temperature: f64,
        api_key: Option<&str>,
        gateway_token: Option<&str>,
    ) -> Result<String> {
        let base_url = provider.effective_base_url();
        let url = format!("{base_url}/chat/completions");
        let mut body =
            build_provider_chat_body(provider, model, system_prompt, user_content, max_tokens, temperature);
        let had_reasoning_param = body
            .as_object()
            .is_some_and(|o| o.contains_key("reasoning") || o.contains_key("reasoning_effort"));

        let mut resp = apply_provider_headers(
            self.client.post(&url).json(&body),
            provider,
            api_key,
            gateway_token,
        )
        .send()
        .await
        .with_context(|| format!("{} LLM request failed ({url})", provider.label))?;

        // Some reasoning models (e.g. OpenRouter mandatory-reasoning endpoints or strict proxies)
        // reject `reasoning` / `reasoning_effort` with HTTP 400. Strip it and retry once.
        if resp.status().as_u16() == 400 && had_reasoning_param {
            if let Some(obj) = body.as_object_mut() {
                obj.remove("reasoning");
                obj.remove("reasoning_effort");
                // Reasoning tokens count against max_tokens on many endpoints; leave headroom.
                obj.insert("max_tokens".to_string(), json!(max_tokens.max(2048)));
            }
            resp = apply_provider_headers(
                self.client.post(&url).json(&body),
                provider,
                api_key,
                gateway_token,
            )
            .send()
            .await
            .with_context(|| format!("{} LLM retry failed ({url})", provider.label))?;
        }

        if !resp.status().is_success() {
            let status = resp.status();
            let err_body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("{} LLM returned {status}: {err_body}", provider.label));
        }

        #[derive(Deserialize)]
        struct Msg {
            #[serde(default)]
            content: Option<String>,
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
            .and_then(|c| c.message.content.clone())
            .unwrap_or_default())
    }

    /// Runs dictation clean-up against any configured OpenAI-compatible provider (OpenRouter,
    /// Cloudflare AI Gateway, Ollama, Ollama Cloud, Groq, OpenAI, Custom, etc.) and validates
    /// the result with `judge_cleanup`.
    pub async fn cleanup_provider_checked(
        &self,
        id: &str,
        provider: &ProviderConfig,
        model: &str,
        system_prompt: &str,
        vocab_terms: &[String],
        raw_text: &str,
    ) -> Result<CleanupVerdict> {
        let base_url = provider.effective_base_url();
        if base_url.is_empty() {
            return Err(anyhow!("provider '{id}' has no server address configured"));
        }
        let api_key = get_provider_api_key(id)?;
        if provider.preset.requires_api_key() && api_key.is_none() {
            return Err(anyhow!(
                "API key for '{}' not found in OS credential store",
                provider.label
            ));
        }
        let gateway_token = get_provider_gateway_token(id)?;

        let full_system = if vocab_terms.is_empty() {
            format!("{system_prompt} Output ONLY the cleaned text with no extra words, quotes, or commentary.")
        } else {
            format!(
                "{system_prompt}\nPreferred spelling for technical terms (only use if spoken): {}.\nOutput ONLY the cleaned text with no extra words, quotes, or commentary.",
                vocab_terms.join(", ")
            )
        };

        let raw_content = self
            .send_provider_chat(
                provider,
                model,
                &full_system,
                raw_text,
                512,
                0.1,
                api_key.as_deref(),
                gateway_token.as_deref(),
            )
            .await?;
        let candidate = if raw_content.trim().is_empty() {
            raw_text
        } else {
            raw_content.as_str()
        };
        Ok(judge_cleanup(raw_text, candidate))
    }

    /// Runs a transform mode (`shell-translate`, `agent-structured`, or any `Strong`/`Byok` mode)
    /// against an external OpenAI-compatible provider and validates with `judge_transform`.
    #[allow(clippy::too_many_arguments)]
    pub async fn transform_mode_provider_checked(
        &self,
        id: &str,
        provider: &ProviderConfig,
        model: &str,
        system_prompt: &str,
        vocab_terms: &[String],
        raw_text: &str,
        is_shell: bool,
    ) -> Result<CleanupVerdict> {
        let base_url = provider.effective_base_url();
        if base_url.is_empty() {
            return Err(anyhow!("provider '{id}' has no server address configured"));
        }
        let api_key = get_provider_api_key(id)?;
        if provider.preset.requires_api_key() && api_key.is_none() {
            return Err(anyhow!(
                "API key for '{}' not found in OS credential store",
                provider.label
            ));
        }
        let gateway_token = get_provider_gateway_token(id)?;

        let full_system = if vocab_terms.is_empty() {
            system_prompt.trim().to_string()
        } else {
            format!(
                "{}\nPreferred spelling for technical terms (only use if spoken): {}.",
                system_prompt.trim(),
                vocab_terms.join(", ")
            )
        };

        let raw_content = self
            .send_provider_chat(
                provider,
                model,
                &full_system,
                raw_text,
                768,
                0.1,
                api_key.as_deref(),
                gateway_token.as_deref(),
            )
            .await?;
        Ok(judge_transform(raw_text, &raw_content, is_shell))
    }

    /// Runs an on-demand selection edit / transform against any configured OpenAI-compatible provider.
    pub async fn transform_provider(
        &self,
        id: &str,
        provider: &ProviderConfig,
        model: &str,
        system_prompt: &str,
        user_content: &str,
    ) -> Result<String> {
        let base_url = provider.effective_base_url();
        if base_url.is_empty() {
            return Err(anyhow!("provider '{id}' has no server address configured"));
        }
        let api_key = get_provider_api_key(id)?;
        if provider.preset.requires_api_key() && api_key.is_none() {
            return Err(anyhow!(
                "API key for '{}' not found in OS credential store",
                provider.label
            ));
        }
        let gateway_token = get_provider_gateway_token(id)?;

        let raw_content = self
            .send_provider_chat(
                provider,
                model,
                system_prompt,
                user_content,
                1024,
                0.1,
                api_key.as_deref(),
                gateway_token.as_deref(),
            )
            .await?;
        Ok(strip_think_tags(&raw_content).trim().to_string())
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

/// Maps ISO 639-1 language codes used by `vaak` to Sarvam AI's BCP-47 Indian language codes.
pub fn sarvam_language_code(lang: &str) -> &'static str {
    match lang.trim().to_ascii_lowercase().as_str() {
        "hi" | "hi-in" => "hi-IN",
        "gu" | "gu-in" => "gu-IN",
        "or" | "od" | "or-in" | "od-in" => "od-IN",
        "ta" | "ta-in" => "ta-IN",
        "te" | "te-in" => "te-IN",
        "bn" | "bn-in" => "bn-IN",
        "mr" | "mr-in" => "mr-IN",
        "kn" | "kn-in" => "kn-IN",
        "ml" | "ml-in" => "ml-IN",
        "pa" | "pa-in" => "pa-IN",
        "en" | "en-in" => "en-IN",
        _ => "unknown",
    }
}

/// What the sanity guard made of a local LLM output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CleanupVerdict {
    Accepted(String),
    /// `reason` names the first guard that failed (for the log).
    Rejected { reason: &'static str },
}

/// Sanity guard for a local LLM output: rejects hallucinated prompt echoes, runaway
/// expansions, severe truncations (dropping >35% of words), unexpected non-Latin glitch
/// tokens, repetition loops, and drift into words never spoken.
pub fn judge_cleanup(raw_text: &str, model_output: &str) -> CleanupVerdict {
    let candidate = strip_wrapping_quotes(&strip_think_tags(model_output)).to_string();
    let word_count = raw_text.split_whitespace().count().max(1);
    let lower = candidate.to_ascii_lowercase();
    let looks_like_meta = lower.contains("dictated prose")
        || lower.contains("filler words")
        || lower.contains("self-corrections")
        || lower.contains("spelling for technical terms")
        || lower.contains("only use if spoken")
        || lower.contains("for chat, email, and notes")
        || lower.contains("<tool_response>");
    let cand_words = candidate.split_whitespace().count();
    let checks = [
        ("empty", candidate.is_empty()),
        ("prompt echo", looks_like_meta),
        ("too short", word_count >= 6 && cand_words * 100 < word_count * 65),
        ("too long", candidate.len() > (raw_text.len() * 3 / 2 + 32)),
        ("repetition loop", has_repetition_loop(&candidate)),
        (
            "unexpected script",
            !raw_text.chars().any(is_unexpected_script)
                && candidate.chars().any(is_unexpected_script),
        ),
        (
            "unspoken words",
            word_count >= 5 && hallucinated_novel_words(raw_text, &candidate),
        ),
    ];
    match checks.into_iter().find(|(_, failed)| *failed) {
        Some((reason, _)) => CleanupVerdict::Rejected { reason },
        None => CleanupVerdict::Accepted(candidate),
    }
}

/// Extracts the inner text if an LLM wrapped its answer in a Markdown fenced code block
/// (e.g. ```` ```bash\ndf -h\n``` ````), even if a short preamble preceded the fence.
pub fn strip_code_fences(input: &str) -> String {
    let trimmed = input.trim();
    if let Some(start) = trimmed.find("```") {
        let after_open = &trimmed[start + 3..];
        // Skip optional language tag on the opening fence line (`bash`, `powershell`, `sh`, etc.).
        if let Some(nl) = after_open.find('\n') {
            let body = &after_open[nl + 1..];
            if let Some(end) = body.find("```") {
                let inner = body[..end].trim();
                if !inner.is_empty() {
                    return inner.to_string();
                }
            }
        }
    }
    trimmed.to_string()
}

/// Unwraps a single Markdown code fence only when it encloses the entire response
/// (used for STRUCTURED / prose transforms so embedded fenced code examples are never truncated).
pub fn strip_outer_code_fence(input: &str) -> String {
    let trimmed = input.trim();
    if !trimmed.starts_with("```") {
        return trimmed.to_string();
    }
    let lines: Vec<&str> = trimmed.lines().collect();
    if lines.len() >= 3
        && lines.first().is_some_and(|l| l.trim_start().starts_with("```"))
        && lines.last().is_some_and(|l| l.trim() == "```")
    {
        let fence_lines = lines
            .iter()
            .filter(|l| l.trim_start().starts_with("```"))
            .count();
        if fence_lines == 2 {
            let inner = lines[1..lines.len() - 1].join("\n");
            let inner_trimmed = inner.trim();
            if !inner_trimmed.is_empty() {
                return inner_trimmed.to_string();
            }
        }
    }
    trimmed.to_string()
}

/// Removes an echoed shell prompt prefix (`$ `, `PS> `, `> `) that small models occasionally prepend.
fn strip_shell_prompt_prefix(s: &str) -> &str {
    let t = s.trim();
    if let Some(rest) = t.strip_prefix("$ ") {
        rest.trim_start()
    } else if let Some(rest) = t.strip_prefix("PS> ") {
        rest.trim_start()
    } else if let Some(rest) = t.strip_prefix("PS > ") {
        rest.trim_start()
    } else {
        t
    }
}

/// Sanity guard for transform modes (`shell-translate`, `agent-structured`, `Strong`, `Byok`).
/// Unlike `judge_cleanup`, transform outputs are meant to be shorter, longer, or use completely
/// different tokens (CLI flags, PowerShell cmdlets, bullet headings) than the spoken words, so
/// length-ratio and novel-word checks are skipped while empty/echo/loop/glitch guards stay active.
pub fn judge_transform(raw_text: &str, model_output: &str, is_shell: bool) -> CleanupVerdict {
    let cleaned = strip_think_tags(model_output);
    let unfenced = if is_shell {
        strip_code_fences(&cleaned)
    } else {
        strip_outer_code_fence(&cleaned)
    };
    let unquoted = strip_wrapping_quotes(&unfenced);
    let candidate = if is_shell {
        strip_shell_prompt_prefix(unquoted).to_string()
    } else {
        unquoted.to_string()
    };
    let lower = candidate.to_ascii_lowercase();
    let looks_like_meta = lower.contains("dictated prose")
        || lower.contains("filler words")
        || lower.contains("spelling for technical terms")
        || lower.contains("only use if spoken")
        || lower.contains("<tool_response>");
    let checks = [
        ("empty", candidate.is_empty()),
        ("prompt echo", looks_like_meta),
        ("repetition loop", has_repetition_loop(&candidate)),
        (
            "unexpected script",
            !raw_text.chars().any(is_unexpected_script)
                && candidate.chars().any(is_unexpected_script),
        ),
    ];
    match checks.into_iter().find(|(_, failed)| *failed) {
        Some((reason, _)) => CleanupVerdict::Rejected { reason },
        None => CleanupVerdict::Accepted(candidate),
    }
}

/// Removes one pair of quotes the model wrapped its whole answer in (`"Hello there."`).
/// A quote that belongs to the text stays: `grep -rn "foo"` and `He said "hi"` keep their
/// closing quote, and `"a" and "b"` is left alone.
pub fn strip_wrapping_quotes(s: &str) -> &str {
    let t = s.trim();
    for q in ['"', '\'', '`'] {
        if let Some(inner) = t.strip_prefix(q).and_then(|r| r.strip_suffix(q)) {
            if !inner.contains(q) {
                return inner.trim();
            }
        }
    }
    t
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

    #[test]
    fn wrapping_quotes_are_removed_but_quotes_in_the_text_stay() {
        assert_eq!(strip_wrapping_quotes("\"Hello there.\""), "Hello there.");
        assert_eq!(strip_wrapping_quotes("  'ls -la'  "), "ls -la");
        assert_eq!(strip_wrapping_quotes("`ls -la`"), "ls -la");
        // Qwen 1.7B's shell answer on 2026-12-07; the old trim cut the final quote off.
        assert_eq!(
            strip_wrapping_quotes("ls -S --time-style=long-iso | awk '{print $5}'"),
            "ls -S --time-style=long-iso | awk '{print $5}'"
        );
        assert_eq!(strip_wrapping_quotes("grep -rn \"clipboard\""), "grep -rn \"clipboard\"");
        assert_eq!(strip_wrapping_quotes("He said \"hi\""), "He said \"hi\"");
        assert_eq!(strip_wrapping_quotes("\"a\" and \"b\""), "\"a\" and \"b\"");
    }

    #[test]
    fn judge_keeps_good_output_and_names_the_failed_guard() {
        // Outputs captured from the local model with vaak's exact request (2026-12-07).
        let raw = "Add a retry to the pipe connect in ipc dot rs, keep the backoff under two seconds, and don't touch the bridge.";
        let out = "Add a retry mechanism to the pipe connect in ipc.rs, keep the backoff under two seconds, and do not modify the bridge.";
        assert_eq!(judge_cleanup(raw, out), CleanupVerdict::Accepted(out.to_string()));

        let raw = "Kill whatever process is listening on port eighteen one seven two.";
        assert_eq!(
            judge_cleanup(raw, "kill -s SIGKILL -p 18172"),
            CleanupVerdict::Rejected { reason: "too short" }
        );

        let raw = "Refactor the history module so it uses a ring buffer.";
        let out = "Refactor the history module to use a ring buffer. Constraints: history module, ring buffer implementation, data storage mechanism.";
        assert_eq!(judge_cleanup(raw, out), CleanupVerdict::Rejected { reason: "too long" });

        assert_eq!(
            judge_cleanup("Some words here", "  <think>hmm</think>  "),
            CleanupVerdict::Rejected { reason: "empty" }
        );
        // The closing quote of a command survives the guard too.
        let raw = "List all files including hidden ones sorted by size.";
        let out = "ls -S --time-style=long-iso | awk '{print $5}'";
        assert_eq!(judge_cleanup(raw, out), CleanupVerdict::Accepted(out.to_string()));
    }

    #[test]
    fn provider_chat_body_sets_thinking_suppression_only_where_supported() {
        let or = ProviderConfig {
            preset: ProviderPreset::Openrouter,
            label: "OpenRouter".into(),
            enabled: true,
            base_url: String::new(),
            model: "google/gemini-2.5-flash".into(),
            models: Vec::new(),
            stt_models: Vec::new(),
            account_id: None,
            gateway_id: None,
        };
        let or_body = build_provider_chat_body(&or, "google/gemini-2.5-flash", "sys", "hi", 256, 0.1);
        assert_eq!(or_body["reasoning"]["effort"], "none");
        assert_eq!(or_body["reasoning"]["exclude"], true);

        let ol = ProviderConfig {
            preset: ProviderPreset::Ollama,
            label: "Ollama".into(),
            enabled: true,
            base_url: "http://localhost:11434/v1".into(),
            model: "qwen3:4b".into(),
            models: Vec::new(),
            stt_models: Vec::new(),
            account_id: None,
            gateway_id: None,
        };
        let ol_body = build_provider_chat_body(&ol, "qwen3:4b", "sys", "hi", 256, 0.1);
        assert_eq!(ol_body["reasoning_effort"], "none");
        assert!(ol_body.get("reasoning").is_none());

        let cf = ProviderConfig {
            preset: ProviderPreset::CloudflareAiGateway,
            label: "Cloudflare".into(),
            enabled: true,
            base_url: String::new(),
            model: "openai/gpt-4o-mini".into(),
            models: Vec::new(),
            stt_models: Vec::new(),
            account_id: Some("acct".into()),
            gateway_id: Some("gw".into()),
        };
        let cf_body = build_provider_chat_body(&cf, "openai/gpt-4o-mini", "sys", "hi", 256, 0.1);
        assert!(cf_body.get("reasoning").is_none());
        assert!(cf_body.get("reasoning_effort").is_none());
    }

    #[test]
    fn parses_openai_and_ollama_model_lists() {
        let openai_json = r#"{"data":[{"id":"z-model"},{"id":"a-model"},{"id":"a-model"}]}"#;
        assert_eq!(parse_models_response(openai_json), vec!["a-model", "z-model"]);

        let ollama_json = r#"{"models":[{"name":"qwen3:4b"},{"name":"llama3.2:3b"}]}"#;
        assert_eq!(parse_models_response(ollama_json), vec!["llama3.2:3b", "qwen3:4b"]);
    }

    #[test]
    fn maps_iso_languages_to_sarvam_bcp47() {
        assert_eq!(sarvam_language_code("hi"), "hi-IN");
        assert_eq!(sarvam_language_code("gu"), "gu-IN");
        assert_eq!(sarvam_language_code("or"), "od-IN");
        assert_eq!(sarvam_language_code("en"), "en-IN");
        assert_eq!(sarvam_language_code("auto"), "unknown");
    }

    #[test]
    fn judge_transform_accepts_shell_commands_fences_and_structured_prompts() {
        // Short shell output that judge_cleanup rejected as "too short" / "unspoken words".
        assert_eq!(
            judge_transform(
                "Kill whatever process is listening on port eighteen one seven two.",
                "kill -s SIGKILL -p 18172",
                true
            ),
            CleanupVerdict::Accepted("kill -s SIGKILL -p 18172".into())
        );

        // Markdown fenced bash output with preamble and leading `$ ` prompt.
        assert_eq!(
            judge_transform(
                "Find all Rust files modified in the last two days.",
                "Here is the command:\n```bash\n$ find . -name '*.rs' -mtime -2\n```",
                true
            ),
            CleanupVerdict::Accepted("find . -name '*.rs' -mtime -2".into())
        );

        // PowerShell cmdlet output (longer + completely novel tokens vs spoken request).
        let ps_cmd = "Get-ChildItem -File | Sort-Object Length -Descending | Select-Object -First 10";
        assert_eq!(
            judge_transform(
                "Show the ten largest files in this folder.",
                &format!("```powershell\nPS> {ps_cmd}\n```"),
                true
            ),
            CleanupVerdict::Accepted(ps_cmd.into())
        );

        // Structured agent prompt with goal + bulleted constraints.
        let structured = "Goal: Add retry logic to the IPC pipe.\n- Keep backoff under 2 seconds\n- Do not modify the WSL bridge";
        assert_eq!(
            judge_transform(
                "Add retry to IPC pipe under two seconds don't touch bridge.",
                structured,
                false
            ),
            CleanupVerdict::Accepted(structured.into())
        );

        // Structured prompt containing an embedded fenced code example must preserve surrounding Goal & Constraints.
        let structured_with_code = "Goal: Parse the JSON payload.\n\nExample:\n```json\n{\"ok\": true}\n```\n\nConstraints:\n- Return a typed error on failure";
        assert_eq!(
            judge_transform(
                "Parse JSON payload with ok true example and return typed error.",
                structured_with_code,
                false
            ),
            CleanupVerdict::Accepted(structured_with_code.into())
        );

        // Structured prompt wrapped entirely in a single outer markdown fence is unwrapped cleanly.
        assert_eq!(
            judge_transform(
                "Add retry to IPC pipe.",
                &format!("```markdown\n{structured}\n```"),
                false
            ),
            CleanupVerdict::Accepted(structured.into())
        );

        // Still rejects empty, prompt echoes, repetition loops, and unexpected scripts.
        assert_eq!(
            judge_transform("List files.", "   <think>checking</think>  ", true),
            CleanupVerdict::Rejected { reason: "empty" }
        );
        assert_eq!(
            judge_transform("List files.", "ls -la Привет", true),
            CleanupVerdict::Rejected {
                reason: "unexpected script"
            }
        );
    }
}
