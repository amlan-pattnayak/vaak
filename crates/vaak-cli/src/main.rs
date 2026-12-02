use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::Result;
use vaak_core::config::{load_modes, resolve_mode, DictionaryConfig, VaakConfig};
use vaak_core::pipeline::{effective_auto_send, format_target_badge, prepare_cleanup_stage};
use vaak_core::ring_buffer::RingBuffer;
use vaak_core::sidecar::SidecarManager;
use vaak_core::wav::{encode_wav_16khz, trim_silence, TARGET_SAMPLE_RATE};

fn config_root() -> PathBuf {
    if let Ok(appdata) = env::var("APPDATA") {
        return PathBuf::from(appdata).join("vaak");
    }
    if let Ok(home) = env::var("HOME") {
        return PathBuf::from(home).join(".config").join("vaak");
    }
    PathBuf::from(".vaak")
}

fn check_gpu() -> String {
    match Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total,memory.free",
            "--format=csv,noheader",
        ])
        .output()
    {
        Ok(out) if out.status.success() => {
            format!("PASS  {}", String::from_utf8_lossy(&out.stdout).trim())
        }
        _ => "WARN  nvidia-smi not found (CPU or BYOK fallback required)".to_string(),
    }
}

fn run_doctor(root: &Path) -> Result<()> {
    println!("vaak doctor — config root: {}\n", root.display());
    println!("[GPU]    {}", check_gpu());

    let cfg_path = root.join("config.toml");
    match VaakConfig::load(&cfg_path) {
        Ok(cfg) => {
            println!("[Config] PASS  loaded {}", cfg_path.display());
            let w_bin = root.join(&cfg.stt.local_bin).exists();
            let l_bin = root.join(&cfg.llm.local_bin).exists();
            println!(
                "[Bins]   {}  whisper-server={} | llama-server={}",
                if w_bin && l_bin { "PASS" } else { "WARN" },
                if w_bin { "present" } else { "missing (run scripts/fetch-sidecars.ps1)" },
                if l_bin { "present" } else { "missing (run scripts/fetch-sidecars.ps1)" },
            );
            let stt_ok = root.join(&cfg.stt.local_model).exists();
            let llm_ok = root.join(&cfg.llm.local_model).exists();
            println!(
                "[Models] {}  whisper={} | llm={}",
                if stt_ok && llm_ok { "PASS" } else { "WARN" },
                if stt_ok { "present" } else { "missing (run scripts/fetch-models.ps1)" },
                if llm_ok { "present" } else { "missing (run scripts/fetch-models.ps1)" },
            );
            println!(
                "[BYOK]   INFO  groq.enabled={} (local-only default)",
                cfg.byok.groq.enabled
            );
        }
        Err(e) => {
            println!("[Config] FAIL  {e}");
        }
    }

    let dict_path = root.join("dictionary.toml");
    match DictionaryConfig::load(&dict_path) {
        Ok(d) => println!(
            "[Dict]   PASS  {} prime terms, {} phonetic rules",
            d.whisper_prime.terms.len(),
            d.phonetic_map.len()
        ),
        Err(e) => println!("[Dict]   WARN  {e}"),
    }

    let modes_dir = root.join("modes");
    match load_modes(&modes_dir) {
        Ok(modes) => {
            let names: Vec<String> = modes.iter().map(|m| m.id.clone()).collect();
            println!("[Modes]  PASS  {} loaded ({})", modes.len(), names.join(", "));
        }
        Err(e) => println!("[Modes]  WARN  {e}"),
    }

    Ok(())
}

#[cfg(windows)]
async fn run_test_record(root: &Path) -> Result<()> {
    use vaak_core::ports::{AudioCapture, TargetContext};
    use vaak_win32::audio::WasapiAudioCapture;

    let cfg = VaakConfig::load(&root.join("config.toml"))?;
    let dict = DictionaryConfig::load(&root.join("dictionary.toml")).unwrap_or_default();
    let modes = load_modes(&root.join("modes"))?;
    let mode = resolve_mode(&modes, &cfg.general.default_mode, &TargetContext::default(), false)
        .expect("at least one mode profile");

    println!("Starting local whisper-server + llama-server...");
    let sidecars = SidecarManager::start(&cfg, root)?;
    sidecars.wait_ready(Duration::from_secs(45)).await?;
    println!("Sidecars ready! Speak now for 5 seconds...");

    let audio = WasapiAudioCapture::new();
    audio.start_recording(Box::new(|_| {}))?;
    tokio::time::sleep(Duration::from_secs(5)).await;
    let raw_pcm = audio.stop_recording()?;

    let t0 = Instant::now();
    let trimmed = trim_silence(&raw_pcm, TARGET_SAMPLE_RATE, 0.008);
    if trimmed.len() < (TARGET_SAMPLE_RATE as usize / 4) {
        println!("No speech detected above threshold (captured {} samples).", raw_pcm.len());
        return Ok(());
    }
    let wav = encode_wav_16khz(&trimmed);
    let vad_ms = t0.elapsed().as_millis();

    let t_stt = Instant::now();
    let prime = dict.build_whisper_prompt(&[]);
    let raw_text = sidecars.transcribe_wav(wav, &prime).await?;
    let stt_ms = t_stt.elapsed().as_millis();

    let (tier0_text, run_llm) = prepare_cleanup_stage(&raw_text, &cfg, &dict, mode)?;

    let t_llm = Instant::now();
    let final_text = if run_llm && !tier0_text.is_empty() {
        sidecars
            .cleanup_text(&mode.prompt.system, &dict.whisper_prime.terms, &tier0_text)
            .await?
    } else {
        tier0_text.clone()
    };
    let llm_ms = t_llm.elapsed().as_millis();

    println!("\n--- vaak test-record ---");
    println!("Raw Whisper ({stt_ms} ms): {raw_text}");
    println!("Tier 0:               {tier0_text}");
    println!("Final ({llm_ms} ms, total {} ms): {final_text}", vad_ms + stt_ms + llm_ms);
    Ok(())
}

#[cfg(windows)]
async fn run_daemon(root: &Path) -> Result<()> {
    use crossbeam_channel::unbounded;
    use vaak_core::ports::{
        AudioCapture, ContextDetector, HotkeyEvent, HotkeyProvider, InjectOutcome, TargetContext,
        TextInjector,
    };
    use vaak_win32::audio::WasapiAudioCapture;
    use vaak_win32::clipboard::Win32ClipboardInjector;
    use vaak_win32::context::Win32ContextDetector;
    use vaak_win32::hotkey::Win32HotkeyProvider;

    let cfg = VaakConfig::load(&root.join("config.toml"))?;
    let dict = DictionaryConfig::load(&root.join("dictionary.toml")).unwrap_or_default();
    let modes = load_modes(&root.join("modes"))?;

    println!("Booting vaak local GPU sidecars (whisper-server + llama-server)...");
    let sidecars = SidecarManager::start(&cfg, root)?;
    sidecars.wait_ready(Duration::from_secs(45)).await?;

    let audio = WasapiAudioCapture::new();
    let ctx_detector = Win32ContextDetector;
    let injector = Win32ClipboardInjector;
    let hotkeys = Win32HotkeyProvider::new(cfg.hotkeys.double_tap_ms);

    let (hk_tx, hk_rx) = unbounded::<HotkeyEvent>();
    hotkeys.start(hk_tx)?;

    let mut history: RingBuffer<String> = RingBuffer::new(cfg.general.history_limit);
    let mut active_ctx = TargetContext::default();
    let mut active_structured = false;
    let mut is_recording = false;

    println!("\nvaak is LIVE!");
    println!("  • Hold Right-Alt to dictate (double-tap for hands-free)");
    println!("  • Hold Right-Alt + Shift for structured Agent Prompt mode");
    println!("  • Press Escape to cancel, or Ctrl+C here to quit.\n");

    loop {
        let ev = tokio::task::spawn_blocking({
            let rx = hk_rx.clone();
            move || rx.recv()
        })
        .await??;

        match ev {
            HotkeyEvent::StartRecording {
                structured_override,
            } => {
                if is_recording {
                    continue;
                }
                active_ctx = ctx_detector.detect().unwrap_or_default();
                active_structured = structured_override;
                let mode = resolve_mode(
                    &modes,
                    &cfg.general.default_mode,
                    &active_ctx,
                    active_structured,
                );
                let badge = format_target_badge(&active_ctx);
                let mode_label = mode.map(|m| m.label.as_str()).unwrap_or("DEFAULT");
                println!("[REC]  {badge} · {mode_label} ...");
                print!("\x07"); // Subtle audible cue on recording start

                if let Err(e) = audio.start_recording(Box::new(|_| {})) {
                    eprintln!("[ERR]  mic start failed: {e}");
                    continue;
                }
                is_recording = true;
            }
            HotkeyEvent::Cancel => {
                if is_recording {
                    let _ = audio.stop_recording();
                    is_recording = false;
                    println!("[SKIP] cancelled.");
                }
            }
            HotkeyEvent::StopRecording => {
                if !is_recording {
                    continue;
                }
                is_recording = false;
                let t_all = Instant::now();
                let raw_pcm = match audio.stop_recording() {
                    Ok(pcm) => pcm,
                    Err(e) => {
                        eprintln!("[ERR]  mic stop failed: {e}");
                        continue;
                    }
                };

                let trimmed = trim_silence(&raw_pcm, TARGET_SAMPLE_RATE, 0.002);
                if trimmed.len() < (TARGET_SAMPLE_RATE as usize / 6) {
                    let peak = raw_pcm.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
                    println!(
                        "[SKIP] too short / silence (raw_ms={}, peak={:.4}).",
                        (raw_pcm.len() * 1000) / TARGET_SAMPLE_RATE as usize,
                        peak
                    );
                    continue;
                }

                let Some(mode) = resolve_mode(
                    &modes,
                    &cfg.general.default_mode,
                    &active_ctx,
                    active_structured,
                ) else {
                    continue;
                };

                let wav = encode_wav_16khz(&trimmed);
                let prime = dict.build_whisper_prompt(&[]);

                let t_stt = Instant::now();
                let raw_text = match sidecars.transcribe_wav(wav, &prime).await {
                    Ok(t) => t,
                    Err(e) => {
                        eprintln!("[ERR]  whisper failed: {e}");
                        continue;
                    }
                };
                let stt_ms = t_stt.elapsed().as_millis();

                let (tier0_text, run_llm) = prepare_cleanup_stage(&raw_text, &cfg, &dict, mode)?;
                if tier0_text.is_empty() {
                    println!("[SKIP] empty after Tier 0.");
                    continue;
                }

                let t_llm = Instant::now();
                let final_text = if run_llm {
                    match sidecars
                        .cleanup_text(&mode.prompt.system, &dict.whisper_prime.terms, &tier0_text)
                        .await
                    {
                        Ok(cleaned) if !cleaned.is_empty() => cleaned,
                        Ok(_) => tier0_text,
                        Err(e) => {
                            eprintln!("[WARN] llm cleanup failed ({e}); falling back to Tier 0");
                            tier0_text
                        }
                    }
                } else {
                    tier0_text
                };
                let llm_ms = t_llm.elapsed().as_millis();

                history.push(final_text.clone());
                let auto_send = effective_auto_send(false, mode);
                let outcome = injector.inject(&final_text, &active_ctx, auto_send)?;
                let total_ms = t_all.elapsed().as_millis();

                match outcome {
                    InjectOutcome::Injected { method } => {
                        println!(
                            "[DONE] {} · {} | {total_ms}ms (stt {stt_ms}ms, llm {llm_ms}ms) via {method}\n       -> {final_text}",
                            format_target_badge(&active_ctx),
                            mode.label
                        );
                    }
                    InjectOutcome::BlockedByUipiFallbackClipboard => {
                        println!(
                            "[WARN] Target window is elevated (Admin/UIPI). Transcript copied — press Ctrl+V / Ctrl+Shift+V.\n       -> {final_text}"
                        );
                    }
                }
            }
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let root = config_root();

    match args.first().map(String::as_str) {
        Some("doctor") => run_doctor(&root)?,
        #[cfg(windows)]
        Some("test-record") => run_test_record(&root).await?,
        #[cfg(windows)]
        Some("run") => run_daemon(&root).await?,
        _ => {
            println!("vaak 0.1.0 — developer-first voice dictation for Windows + WSL2");
            println!("\nUsage:");
            println!("  vaak doctor        Check GPU, sidecars, models, config, and mode profiles");
            println!("  vaak test-record   Record 5s via WASAPI and print Whisper + Qwen3 timings");
            println!("  vaak run           Start live Right-Alt dictation daemon (Windows + WezTerm/WSL)");
        }
    }
    Ok(())
}
