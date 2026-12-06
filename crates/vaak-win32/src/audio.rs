#[cfg(windows)]
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
#[cfg(windows)]
use std::sync::{Arc, Mutex};
#[cfg(windows)]
use std::thread::{self, Thread};
#[cfg(windows)]
use std::time::{Duration, Instant};

#[cfg(windows)]
use anyhow::{anyhow, Context, Result};
#[cfg(windows)]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
#[cfg(windows)]
use cpal::SampleFormat;
#[cfg(windows)]
use vaak_core::ports::AudioCapture;
#[cfg(windows)]
use vaak_core::wav::TARGET_SAMPLE_RATE;

/// Anti-aliased downsampler from `src_rate` (e.g. 48 kHz) to `dst_rate` (16 kHz).
/// Applies a windowed boxcar low-pass filter before decimation so sibilants/consonants
/// (`s`, `k`, `b`, `t`) don't alias into distorted sounds for Whisper.
pub fn resample_linear(input: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if input.is_empty() || src_rate == 0 || src_rate == dst_rate {
        return input.to_vec();
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let out_len = ((input.len() as f64) / ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);

    if ratio > 1.0 {
        let half_win = (ratio * 0.5).ceil() as isize;
        let n = input.len() as isize;
        for i in 0..out_len {
            let center = (i as f64 * ratio).round() as isize;
            let start = (center - half_win).max(0);
            let end = (center + half_win).min(n - 1);
            let mut sum = 0.0f32;
            let mut count = 0.0f32;
            for j in start..=end {
                sum += input[j as usize];
                count += 1.0;
            }
            out.push(if count > 0.0 { sum / count } else { 0.0 });
        }
    } else {
        for i in 0..out_len {
            let src_pos = i as f64 * ratio;
            let idx = src_pos.floor() as usize;
            let frac = (src_pos - idx as f64) as f32;
            let s0 = input[idx.min(input.len() - 1)];
            let s1 = input[(idx + 1).min(input.len() - 1)];
            out.push(s0 + (s1 - s0) * frac);
        }
    }
    out
}

/// Lists available Windows WASAPI input device names.
#[cfg(windows)]
pub fn list_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    match host.input_devices() {
        Ok(devs) => devs.filter_map(|d| d.name().ok()).collect(),
        Err(_) => Vec::new(),
    }
}

/// Returns the current default Windows input device name, if available.
#[cfg(windows)]
pub fn default_input_device_name() -> Option<String> {
    cpal::default_host()
        .default_input_device()
        .and_then(|d| d.name().ok())
}

/// Persistent warm WASAPI capture with automatic self-healing on stream errors or device changes.
#[cfg(windows)]
pub struct WasapiAudioCapture {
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

#[cfg(windows)]
impl WasapiAudioCapture {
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
                    println!(
                        "[AUDIO] WASAPI stream delivered no callbacks for {silent_ms}ms; reopening..."
                    );
                }
                if (want_reopen && last_open.elapsed() >= Duration::from_secs(2))
                    || silent_stall
                    || active_stream.is_none()
                {
                    // Drop any dead stream before reopening.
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
                                "[AUDIO] Opened WASAPI input '{name}' @ {rate} Hz ({channels} ch)"
                            );
                        }
                        Err(e) => {
                            eprintln!("[AUDIO] Failed to open WASAPI input: {e}");
                            thread::sleep(Duration::from_millis(500));
                            continue;
                        }
                    }
                }

                // Wait until unparked by an error callback or start_recording() reopen request.
                thread::park_timeout(Duration::from_secs(5));
            }
        });

        let worker = handle.thread().clone();

        // Give the initial WASAPI open up to 1.5s to complete before returning.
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

#[cfg(windows)]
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
        .ok_or_else(|| anyhow!("no default Windows input audio device found"))?;
    let dev_name = device.name().unwrap_or_else(|_| "unknown".to_string());
    let supported = device
        .default_input_config()
        .context("failed to query default WASAPI shared input config")?;

    let channels = supported.channels() as usize;
    let src_rate = supported.sample_rate().0;
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();

    let err_fn = move |err| {
        eprintln!("[AUDIO] WASAPI stream error ({err}); scheduling automatic reopen...");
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
        other => return Err(anyhow!("unsupported WASAPI sample format: {other:?}")),
    };

    stream.play().context("failed to start WASAPI input stream")?;
    Ok((stream, src_rate, dev_name, channels))
}

#[cfg(windows)]
impl Default for WasapiAudioCapture {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
impl AudioCapture for WasapiAudioCapture {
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
        // Only treat an empty buffer as a stale/broken WASAPI stream if the key was genuinely held >= 300ms.
        // Never tear down and reopen the mic on accidental sub-300ms taps.
        if raw.is_empty() && held >= Duration::from_millis(300) {
            self.reopen_requested.store(true, Ordering::SeqCst);
            self.worker.unpark();
        }
        Ok(resample_linear(
            &raw,
            self.src_rate.load(Ordering::SeqCst),
            TARGET_SAMPLE_RATE,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resamples_48khz_to_16khz() {
        let input = vec![0.5f32; 4800];
        let out = resample_linear(&input, 48_000, 16_000);
        assert_eq!(out.len(), 1600);
    }
}
