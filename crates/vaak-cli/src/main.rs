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
    use std::sync::Arc;

    use crossbeam_channel::unbounded;
    use vaak_core::ports::{
        AudioCapture, ContextDetector, HotkeyEvent, HotkeyProvider, HudOverlay, HudState,
        InjectOutcome, TargetContext, TextInjector,
    };
    use vaak_win32::audio::WasapiAudioCapture;
    use vaak_win32::clipboard::Win32ClipboardInjector;
    use vaak_win32::context::Win32ContextDetector;
    use vaak_win32::hotkey::Win32HotkeyProvider;
    use vaak_win32::hud::Win32PillHud;

    let cfg = VaakConfig::load(&root.join("config.toml"))?;
    let dict = DictionaryConfig::load(&root.join("dictionary.toml")).unwrap_or_default();
    let modes = load_modes(&root.join("modes"))?;

    let hud = Arc::new(Win32PillHud::spawn());
    hud.set_state(HudState::WarmingGpu);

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
    let mut rec_started = Instant::now();

    hud.set_state(HudState::Done {
        preview: "Ready — hold Right-Alt".to_string(),
    });
    let hud_boot = Arc::clone(&hud);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        hud_boot.set_state(HudState::Hidden);
    });

    println!("\nvaak is LIVE (floating pill enabled at bottom-center)!");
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
                let mode_label = mode
                    .map(|m| m.label.clone())
                    .unwrap_or_else(|| "DEFAULT".to_string());
                let cloud_active = mode.map(|m| cfg.is_cloud_active(m)).unwrap_or(false);

                println!("[REC]  {badge} · {mode_label} ...");
                hud.set_state(HudState::Listening {
                    target_badge: badge.clone(),
                    mode_badge: mode_label.clone(),
                    cloud_active,
                    rms: 0.0,
                });

                let hud_rms = Arc::clone(&hud);
                let badge_rms = badge.clone();
                let mode_rms = mode_label.clone();
                let last_draw = std::sync::Mutex::new(Instant::now());

                if let Err(e) = audio.start_recording(Box::new(move |rms| {
                    if let Ok(mut last) = last_draw.try_lock() {
                        if last.elapsed() >= Duration::from_millis(50) {
                            *last = Instant::now();
                            hud_rms.set_state(HudState::Listening {
                                target_badge: badge_rms.clone(),
                                mode_badge: mode_rms.clone(),
                                cloud_active,
                                rms,
                            });
                        }
                    }
                })) {
                    eprintln!("[ERR]  mic start failed: {e}");
                    hud.set_state(HudState::Warning {
                        message: "Mic error — check default input".to_string(),
                    });
                    continue;
                }
                rec_started = Instant::now();
                is_recording = true;
            }
            HotkeyEvent::Cancel => {
                if is_recording {
                    let _ = audio.stop_recording();
                    is_recording = false;
                    hud.set_state(HudState::Hidden);
                    println!("[SKIP] cancelled.");
                }
            }
            HotkeyEvent::StopRecording => {
                if !is_recording {
                    continue;
                }
                is_recording = false;
                let hold_ms = rec_started.elapsed().as_millis();
                let t_all = Instant::now();

                let raw_pcm = match audio.stop_recording() {
                    Ok(pcm) => pcm,
                    Err(e) => {
                        eprintln!("[ERR]  mic stop failed: {e}");
                        hud.set_state(HudState::Hidden);
                        continue;
                    }
                };

                let trimmed = trim_silence(&raw_pcm, TARGET_SAMPLE_RATE, 0.002);
                if trimmed.len() < (TARGET_SAMPLE_RATE as usize / 6) {
                    let peak = raw_pcm.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
                    let raw_ms = (raw_pcm.len() * 1000) / TARGET_SAMPLE_RATE as usize;
                    println!(
                        "[SKIP] too short / silence (held={}ms, raw_ms={}, peak={:.4}).",
                        hold_ms, raw_ms, peak
                    );
                    hud.set_state(HudState::Warning {
                        message: format!("No audio (held {hold_ms}ms · peak {peak:.3})"),
                    });
                    let hud_hide = Arc::clone(&hud);
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(1400)).await;
                        hud_hide.set_state(HudState::Hidden);
                    });
                    continue;
                }

                let Some(mode) = resolve_mode(
                    &modes,
                    &cfg.general.default_mode,
                    &active_ctx,
                    active_structured,
                ) else {
                    hud.set_state(HudState::Hidden);
                    continue;
                };

                let badge = format_target_badge(&active_ctx);
                hud.set_state(HudState::Processing {
                    target_badge: badge.clone(),
                    mode_badge: mode.label.clone(),
                    cloud_active: cfg.is_cloud_active(mode),
                });

                let wav = encode_wav_16khz(&trimmed);
                let prime = dict.build_whisper_prompt(&[]);

                let t_stt = Instant::now();
                let raw_text = match sidecars.transcribe_wav(wav, &prime).await {
                    Ok(t) => t,
                    Err(e) => {
                        eprintln!("[ERR]  whisper failed: {e}");
                        hud.set_state(HudState::Warning {
                            message: "Whisper error".to_string(),
                        });
                        continue;
                    }
                };
                let stt_ms = t_stt.elapsed().as_millis();
                println!("[RAW]  ({stt_ms}ms) {raw_text}");

                let (tier0_text, run_llm) = prepare_cleanup_stage(&raw_text, &cfg, &dict, mode)?;
                if tier0_text.is_empty() {
                    println!("[SKIP] empty after Tier 0.");
                    hud.set_state(HudState::Hidden);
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
                            "[DONE] {badge} · {} | {total_ms}ms (stt {stt_ms}ms, llm {llm_ms}ms) via {method}\n       -> {final_text}",
                            mode.label
                        );
                        hud.set_state(HudState::Done {
                            preview: final_text.clone(),
                        });
                    }
                    InjectOutcome::BlockedByUipiFallbackClipboard => {
                        println!(
                            "[WARN] Target window is elevated (Admin/UIPI). Transcript copied — press Ctrl+V / Ctrl+Shift+V.\n       -> {final_text}"
                        );
                        hud.set_state(HudState::Warning {
                            message: "Admin window — press Ctrl+V".to_string(),
                        });
                    }
                }

                let hud_done = Arc::clone(&hud);
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    hud_done.set_state(HudState::Hidden);
                });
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
