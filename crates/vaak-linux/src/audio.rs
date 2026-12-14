//! Persistent warm Linux audio capture via `cpal` (PipeWire / PulseAudio / ALSA) with
//! automatic self-healing on stream errors or default device switches.

#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
#[cfg(target_os = "linux")]
use std::sync::{Arc, Mutex};
#[cfg(target_os = "linux")]
use std::thread::{self, Thread};
#[cfg(target_os = "linux")]
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use anyhow::{anyhow, Context, Result};
#[cfg(target_os = "linux")]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
#[cfg(target_os = "linux")]
use cpal::SampleFormat;
#[cfg(target_os = "linux")]
use vaak_core::ports::AudioCapture;
#[cfg(target_os = "linux")]
use vaak_core::wav::TARGET_SAMPLE_RATE;

pub use vaak_core::wav::resample_linear;

/// Lists available Linux input audio device names.
#[cfg(target_os = "linux")]
pub fn list_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    match host.input_devices() {
        Ok(devs) => devs.filter_map(|d| d.name().ok()).collect(),
        Err(_) => Vec::new(),
    }
}

#[cfg(not(target_os = "linux"))]
pub fn list_input_devices() -> Vec<String> {
    Vec::new()
}

/// Returns the current default Linux input device name, if available.
#[cfg(target_os = "linux")]
pub fn default_input_device_name() -> Option<String> {
    cpal::default_host()
        .default_input_device()
        .and_then(|d| d.name().ok())
}

#[cfg(not(target_os = "linux"))]
pub fn default_input_device_name() -> Option<String> {
    None
}

/// Persistent warm PipeWire / PulseAudio / ALSA capture matching `WasapiAudioCapture`'s API.
#[cfg(target_os = "linux")]
pub struct LinuxAudioCapture {
    capturing: Arc<AtomicBool>,
    stream_alive: Arc<AtomicBool>,
    reopen_requested: Arc<AtomicBool>,
    epoch: Instant,
    last_callback_ms: Arc<AtomicU64>,
    samples: Arc<Mutex<Vec<f32>>>,
    capture_started: Arc<Mutex<Option<Instant>>>,
    rms_cb: Arc<Mutex<Option<Box<dyn Fn(f32) + Send>>>>,
    level_tx: tokio::sync::broadcast::Sender<f32>,
    src_rate: Arc<AtomicU32>,
    worker: Thread,
}

#[cfg(target_os = "linux")]
impl LinuxAudioCapture {
    pub fn new() -> Self {
        let capturing = Arc::new(AtomicBool::new(false));
        let stream_alive = Arc::new(AtomicBool::new(false));
        let reopen_requested = Arc::new(AtomicBool::new(true));
        let epoch = Instant::now();
        let last_callback_ms = Arc::new(AtomicU64::new(0));
        let samples: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::with_capacity(48_000 * 15)));
        let capture_started: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
        let rms_cb: Arc<Mutex<Option<Box<dyn Fn(f32) + Send>>>> = Arc::new(Mutex::new(None));
        let (level_tx, _) = tokio::sync::broadcast::channel::<f32>(32);
        let src_rate = Arc::new(AtomicU32::new(48_000));

        let cap_flag = Arc::clone(&capturing);
        let alive_flag = Arc::clone(&stream_alive);
        let reopen_flag = Arc::clone(&reopen_requested);
        let last_cb_worker = Arc::clone(&last_callback_ms);
        let samples_cb = Arc::clone(&samples);
        let rms_slot = Arc::clone(&rms_cb);
        let level_tx_cb = level_tx.clone();
        let rate_slot = Arc::clone(&src_rate);

        let handle = thread::spawn(move || {
            let my_thread = thread::current();
            let mut active_stream: Option<cpal::Stream> = None;
            let mut last_open = Instant::now() - Duration::from_secs(10);

            loop {
                let want_reopen = reopen_flag.swap(false, Ordering::SeqCst);
                let now_ms = epoch.elapsed().as_millis() as u64;
                let silent_ms = now_ms.saturating_sub(last_cb_worker.load(Ordering::Relaxed));
                let silent_stall = active_stream.is_some()
                    && !cap_flag.load(Ordering::Relaxed)
                    && silent_ms > 4_000
                    && last_open.elapsed() >= Duration::from_secs(5);
                if silent_stall {
                    tracing::warn!(
                        "Linux audio stream delivered no callbacks for {silent_ms}ms; reopening"
                    );
                }
                if (want_reopen && last_open.elapsed() >= Duration::from_secs(2))
                    || silent_stall
                    || active_stream.is_none()
                {
                    active_stream = None;
                    alive_flag.store(false, Ordering::SeqCst);
                    last_open = Instant::now();

                    match open_default_stream(
                        Arc::clone(&cap_flag),
                        Arc::clone(&alive_flag),
                        Arc::clone(&reopen_flag),
                        epoch,
                        Arc::clone(&last_cb_worker),
                        Arc::clone(&samples_cb),
                        Arc::clone(&rms_slot),
                        level_tx_cb.clone(),
                        my_thread.clone(),
                    ) {
                        Ok((stream, rate, name, channels)) => {
                            rate_slot.store(rate, Ordering::SeqCst);
                            last_cb_worker
                                .store(epoch.elapsed().as_millis() as u64, Ordering::Relaxed);
                            alive_flag.store(true, Ordering::SeqCst);
                            active_stream = Some(stream);
                            println!(
                                "[AUDIO] Opened Linux input '{name}' @ {rate} Hz ({channels} ch)"
                            );
                        }
                        Err(e) => {
                            eprintln!("[AUDIO] Failed to open Linux input: {e}");
                            thread::sleep(Duration::from_millis(500));
                            continue;
                        }
                    }
                }

                thread::park_timeout(Duration::from_secs(5));
            }
        });

        let worker = handle.thread().clone();
        let wait_start = Instant::now();
        while !stream_alive.load(Ordering::SeqCst)
            && wait_start.elapsed() < Duration::from_millis(1500)
        {
            thread::sleep(Duration::from_millis(25));
        }

        Self {
            capturing,
            stream_alive,
            reopen_requested,
            epoch,
            last_callback_ms,
            samples,
            capture_started,
            rms_cb,
            level_tx,
            src_rate,
            worker,
        }
    }

    pub fn subscribe_levels(&self) -> tokio::sync::broadcast::Receiver<f32> {
        self.level_tx.subscribe()
    }
}

#[cfg(target_os = "linux")]
fn open_default_stream(
    cap_flag: Arc<AtomicBool>,
    alive_flag: Arc<AtomicBool>,
    reopen_flag: Arc<AtomicBool>,
    epoch: Instant,
    last_callback_ms: Arc<AtomicU64>,
    samples_cb: Arc<Mutex<Vec<f32>>>,
    rms_slot: Arc<Mutex<Option<Box<dyn Fn(f32) + Send>>>>,
    level_tx_cb: tokio::sync::broadcast::Sender<f32>,
    worker_thread: Thread,
) -> Result<(cpal::Stream, u32, String, usize)> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| anyhow!("no default Linux input audio device found"))?;
    let dev_name = device.name().unwrap_or_else(|_| "default".to_string());
    let supported = device
        .default_input_config()
        .context("failed to query default Linux input config")?;

    let channels = supported.channels() as usize;
    let src_rate = supported.sample_rate().0;
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();

    let err_fn = move |err| {
        eprintln!("[AUDIO] Linux input stream error ({err}); scheduling automatic reopen...");
        alive_flag.store(false, Ordering::SeqCst);
        reopen_flag.store(true, Ordering::SeqCst);
        worker_thread.unpark();
    };

    let push_mono = move |mono: &[f32]| {
        last_callback_ms.store(epoch.elapsed().as_millis() as u64, Ordering::Relaxed);
        if mono.is_empty() {
            return;
        }
        let is_cap = cap_flag.load(Ordering::Relaxed);
        let has_monitors = level_tx_cb.receiver_count() > 0;
        if !is_cap && !has_monitors {
            return;
        }
        let rms = (mono.iter().map(|s| s * s).sum::<f32>() / mono.len() as f32).sqrt();
        if has_monitors {
            let _ = level_tx_cb.send(rms);
        }
        if !is_cap {
            return;
        }
        if let Ok(guard) = rms_slot.try_lock() {
            if let Some(cb) = guard.as_ref() {
                cb(rms);
            }
        }
        if let Ok(mut buf) = samples_cb.lock() {
            buf.extend_from_slice(mono);
        }
    };

    let stream = match sample_format {
        SampleFormat::F32 => {
            let push = push_mono;
            device.build_input_stream(
                &config,
                move |data: &[f32], _| {
                    let mono: Vec<f32> = data
                        .chunks(channels)
                        .map(|f| f.iter().sum::<f32>() / channels as f32)
                        .collect();
                    push(&mono);
                },
                err_fn,
                None,
            )?
        }
        SampleFormat::I16 => {
            let push = push_mono;
            device.build_input_stream(
                &config,
                move |data: &[i16], _| {
                    let mono: Vec<f32> = data
                        .chunks(channels)
                        .map(|f| {
                            f.iter().map(|&s| s as f32 / i16::MAX as f32).sum::<f32>()
                                / channels as f32
                        })
                        .collect();
                    push(&mono);
                },
                err_fn,
                None,
            )?
        }
        SampleFormat::U16 => {
            let push = push_mono;
            device.build_input_stream(
                &config,
                move |data: &[u16], _| {
                    let mono: Vec<f32> = data
                        .chunks(channels)
                        .map(|f| {
                            f.iter()
                                .map(|&s| (s as f32 / u16::MAX as f32) * 2.0 - 1.0)
                                .sum::<f32>()
                                / channels as f32
                        })
                        .collect();
                    push(&mono);
                },
                err_fn,
                None,
            )?
        }
        other => return Err(anyhow!("unsupported Linux sample format: {other:?}")),
    };

    stream.play().context("failed to start Linux input stream")?;
    Ok((stream, src_rate, dev_name, channels))
}

#[cfg(target_os = "linux")]
impl Default for LinuxAudioCapture {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_os = "linux")]
impl AudioCapture for LinuxAudioCapture {
    fn start_recording(&self, on_rms: Box<dyn Fn(f32) + Send>) -> Result<()> {
        let now_ms = self.epoch.elapsed().as_millis() as u64;
        let stale = now_ms.saturating_sub(self.last_callback_ms.load(Ordering::Relaxed)) > 1_500;
        if !self.stream_alive.load(Ordering::SeqCst) || stale {
            if stale {
                self.stream_alive.store(false, Ordering::SeqCst);
            }
            self.reopen_requested.store(true, Ordering::SeqCst);
            self.worker.unpark();
            let t0 = Instant::now();
            while !self.stream_alive.load(Ordering::SeqCst)
                && t0.elapsed() < Duration::from_millis(600)
            {
                thread::sleep(Duration::from_millis(20));
            }
        }
        if let Ok(mut buf) = self.samples.lock() {
            buf.clear();
        }
        if let Ok(mut ts) = self.capture_started.lock() {
            *ts = Some(Instant::now());
        }
        if let Ok(mut cb) = self.rms_cb.lock() {
            *cb = Some(on_rms);
        }
        self.capturing.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn stop_recording(&self) -> Result<Vec<f32>> {
        self.capturing.store(false, Ordering::SeqCst);
        let held = self
            .capture_started
            .lock()
            .ok()
            .and_then(|mut g| g.take())
            .map(|t| t.elapsed())
            .unwrap_or_default();
        if let Ok(mut cb) = self.rms_cb.lock() {
            *cb = None;
        }
        let raw = self
            .samples
            .lock()
            .map_err(|_| anyhow!("audio buffer poisoned"))?
            .clone();
        if raw.is_empty() && held >= Duration::from_millis(300) {
            self.stream_alive.store(false, Ordering::SeqCst);
            self.reopen_requested.store(true, Ordering::SeqCst);
            self.worker.unpark();
        }
        let src_rate = self.src_rate.load(Ordering::SeqCst);
        Ok(resample_linear(&raw, src_rate, TARGET_SAMPLE_RATE))
    }
}
