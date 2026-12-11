//! Local ONNX Speech-to-Text HTTP sidecar for vaak.
//!
//! Speaks the same HTTP endpoints as `whisper-server.exe`:
//! - `GET /` and `GET /health` -> `200 OK {"status":"ok","engine":"..."}`
//! - `POST /inference` (multipart `file` WAV + optional `language`) -> `200 OK {"text":"..."}`

mod indic_conformer;
mod wav;

use std::env;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{anyhow, bail, Context, Result};
use axum::extract::{DefaultBodyLimit, Multipart, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use transcribe_rs::onnx::parakeet::ParakeetModel;
use transcribe_rs::onnx::sense_voice::{SenseVoiceModel, SenseVoiceParams};
use transcribe_rs::onnx::Quantization;
use transcribe_rs::{SpeechModel, TranscribeOptions};

use crate::indic_conformer::IndicConformerModel;

enum LoadedEngine {
    Parakeet(ParakeetModel),
    SenseVoice(SenseVoiceModel),
    IndicConformer(IndicConformerModel),
}

impl LoadedEngine {
    fn kind_name(&self) -> &'static str {
        match self {
            Self::Parakeet(_) => "parakeet",
            Self::SenseVoice(_) => "sensevoice",
            Self::IndicConformer(_) => "indic-conformer",
        }
    }

    fn transcribe(&mut self, samples: &[f32], language: Option<&str>) -> Result<String> {
        let lang = language
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
            .map(String::from);

        match self {
            Self::Parakeet(model) => {
                let res = model
                    .transcribe(samples, &TranscribeOptions::default())
                    .map_err(|e| anyhow!("Parakeet transcription failed: {e}"))?;
                Ok(res.text.trim().to_string())
            }
            Self::SenseVoice(model) => {
                let params = SenseVoiceParams {
                    language: lang,
                    use_itn: Some(true),
                };
                let res = model
                    .transcribe_with(samples, &params)
                    .map_err(|e| anyhow!("SenseVoice transcription failed: {e}"))?;
                Ok(res.text.trim().to_string())
            }
            Self::IndicConformer(model) => model.transcribe(samples, lang.as_deref()),
        }
    }
}

struct AppState {
    engine: Mutex<LoadedEngine>,
    engine_name: String,
    default_language: Option<String>,
}

struct CliArgs {
    engine: String,
    model_dir: PathBuf,
    host: String,
    port: u16,
    language: Option<String>,
}

fn parse_args() -> Result<CliArgs> {
    let mut args = env::args().skip(1);
    let mut engine = String::new();
    let mut model_dir: Option<PathBuf> = None;
    let mut host = "127.0.0.1".to_string();
    let mut port: u16 = 5027;
    let mut language: Option<String> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--engine" | "-e" => {
                engine = args.next().ok_or_else(|| anyhow!("missing value for {arg}"))?;
            }
            "--model-dir" | "-m" => {
                let v = args.next().ok_or_else(|| anyhow!("missing value for {arg}"))?;
                model_dir = Some(PathBuf::from(v));
            }
            "--host" => {
                host = args.next().ok_or_else(|| anyhow!("missing value for --host"))?;
            }
            "--port" | "-p" => {
                let v = args.next().ok_or_else(|| anyhow!("missing value for {arg}"))?;
                port = v.parse().context("invalid --port")?;
            }
            "--language" | "-l" => {
                let v = args.next().ok_or_else(|| anyhow!("missing value for {arg}"))?;
                if !v.trim().is_empty() && v.trim() != "auto" {
                    language = Some(v.trim().to_string());
                }
            }
            other => bail!("unknown argument: {other}"),
        }
    }

    if engine.is_empty() {
        bail!("--engine is required (parakeet | indic-conformer | sensevoice)");
    }
    let model_dir = model_dir.ok_or_else(|| anyhow!("--model-dir is required"))?;
    Ok(CliArgs {
        engine,
        model_dir,
        host,
        port,
        language,
    })
}

fn load_engine(engine: &str, model_dir: &Path) -> Result<LoadedEngine> {
    match engine.to_ascii_lowercase().as_str() {
        "parakeet" => {
            let model = ParakeetModel::load(model_dir, &Quantization::Int8)
                .map_err(|e| anyhow!("failed loading Parakeet from {}: {e}", model_dir.display()))?;
            Ok(LoadedEngine::Parakeet(model))
        }
        "sensevoice" | "sense-voice" => {
            let model = SenseVoiceModel::load(model_dir, &Quantization::Int8)
                .map_err(|e| anyhow!("failed loading SenseVoice from {}: {e}", model_dir.display()))?;
            Ok(LoadedEngine::SenseVoice(model))
        }
        "indic-conformer" | "indic_conformer" => {
            let model = IndicConformerModel::load(model_dir)?;
            Ok(LoadedEngine::IndicConformer(model))
        }
        other => bail!("unsupported ONNX STT engine '{other}' (expected parakeet, indic-conformer, sensevoice)"),
    }
}

async fn health(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(json!({ "status": "ok", "engine": state.engine_name }))
}

async fn inference(
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut wav_bytes: Option<Vec<u8>> = None;
    let mut language: Option<String> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("multipart error: {e}")))?
    {
        let name = field.name().unwrap_or("").to_string();
        if name == "file" {
            let data = field
                .bytes()
                .await
                .map_err(|e| (StatusCode::BAD_REQUEST, format!("failed reading file: {e}")))?;
            wav_bytes = Some(data.to_vec());
        } else if name == "language" {
            if let Ok(val) = field.text().await {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    language = Some(trimmed.to_string());
                }
            }
        }
    }

    let wav_bytes = wav_bytes
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "missing multipart 'file' field".to_string()))?;

    let effective_lang = language.or_else(|| state.default_language.clone());
    let state_clone = Arc::clone(&state);

    let text = tokio::task::spawn_blocking(move || -> Result<String> {
        let samples = wav::parse_wav_mono_16k(&wav_bytes)?;
        let mut guard = state_clone
            .engine
            .lock()
            .map_err(|_| anyhow!("ONNX engine mutex poisoned"))?;
        guard.transcribe(&samples, effective_lang.as_deref())
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("worker join error: {e}")))?
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")))?;

    Ok(Json(json!({ "text": text })))
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = parse_args()?;
    let t0 = Instant::now();
    eprintln!(
        "[vaak-stt-onnx] loading engine={} from {}",
        args.engine,
        args.model_dir.display()
    );
    let loaded = load_engine(&args.engine, &args.model_dir)?;
    let engine_name = loaded.kind_name().to_string();
    eprintln!(
        "[vaak-stt-onnx] ready ({engine_name}) in {:.2}s",
        t0.elapsed().as_secs_f32()
    );

    let state = Arc::new(AppState {
        engine: Mutex::new(loaded),
        engine_name,
        default_language: args.language,
    });

    let app = Router::new()
        .route("/", get(health))
        .route("/health", get(health))
        .route("/inference", post(inference))
        .layer(DefaultBodyLimit::max(64 * 1024 * 1024))
        .with_state(state);

    let addr: SocketAddr = format!("{}:{}", args.host, args.port)
        .parse()
        .context("invalid host/port")?;
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("failed binding {addr}"))?;
    eprintln!("[vaak-stt-onnx] listening on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}
