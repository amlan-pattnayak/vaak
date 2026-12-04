#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(windows)]
use std::sync::{Arc, Mutex};
#[cfg(windows)]
use std::thread;

#[cfg(windows)]
use anyhow::{anyhow, Context, Result};
#[cfg(windows)]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
#[cfg(windows)]
use cpal::SampleFormat;
#[cfg(windows)]
use crossbeam_channel::bounded;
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

/// Persistent warm WASAPI capture: opens the mic stream once on a dedicated thread so
/// `start_recording()` and `stop_recording()` are instant (< 1 ms, zero device wake-up lag).
#[cfg(windows)]
pub struct WasapiAudioCapture {
    capturing: Arc<AtomicBool>,
    samples: Arc<Mutex<Vec<f32>>>,
    rms_cb: Arc<Mutex<Option<Box<dyn Fn(f32) + Send>>>>,
    level_tx: tokio::sync::broadcast::Sender<f32>,
    src_rate: u32,
}

#[cfg(windows)]
impl WasapiAudioCapture {
    pub fn new() -> Self {
        let capturing = Arc::new(AtomicBool::new(false));
        let samples: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::with_capacity(48_000 * 15)));
        let rms_cb: Arc<Mutex<Option<Box<dyn Fn(f32) + Send>>>> = Arc::new(Mutex::new(None));
        let (level_tx, _) = tokio::sync::broadcast::channel::<f32>(32);

        let cap_flag = Arc::clone(&capturing);
        let samples_cb = Arc::clone(&samples);
        let rms_slot = Arc::clone(&rms_cb);
        let level_tx_cb = level_tx.clone();
        let (rate_tx, rate_rx) = bounded::<Result<u32>>(1);

        thread::spawn(move || {
            let init = (|| -> Result<(cpal::Stream, u32)> {
                let host = cpal::default_host();
                let device = host
                    .default_input_device()
                    .ok_or_else(|| anyhow!("no default Windows input audio device found"))?;
                let supported = device
                    .default_input_config()
                    .context("failed to query default WASAPI shared input config")?;

                let channels = supported.channels() as usize;
                let src_rate = supported.sample_rate().0;
                let sample_format = supported.sample_format();
                let config: cpal::StreamConfig = supported.into();

                let err_fn = |err| {
                    tracing::warn!("WASAPI capture stream error: {err}");
                };

                let push_mono = move |mono: &[f32]| {
                    if mono.is_empty() {
                        return;
                    }
                    let is_cap = cap_flag.load(Ordering::Relaxed);
                    let has_monitors = level_tx_cb.receiver_count() > 0;
                    if !is_cap && !has_monitors {
                        return;
                    }
                    let rms =
                        (mono.iter().map(|s| s * s).sum::<f32>() / mono.len() as f32).sqrt();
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
                Ok((stream, src_rate))
            })();

            match init {
                Ok((_stream, src_rate)) => {
                    let _ = rate_tx.send(Ok(src_rate));
                    // Keep stream alive on this dedicated thread for the lifetime of the daemon.
                    loop {
                        thread::park();
                    }
                }
                Err(e) => {
                    let _ = rate_tx.send(Err(e));
                }
            }
        });

        let src_rate = rate_rx
            .recv()
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or(48_000);

        Self {
            capturing,
            samples,
            rms_cb,
            level_tx,
            src_rate,
        }
    }

    pub fn subscribe_levels(&self) -> tokio::sync::broadcast::Receiver<f32> {
        self.level_tx.subscribe()
    }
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
        if let Ok(mut buf) = self.samples.lock() {
            buf.clear();
        }
        if let Ok(mut cb) = self.rms_cb.lock() {
            *cb = Some(on_rms);
        }
        self.capturing.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn stop_recording(&self) -> Result<Vec<f32>> {
        self.capturing.store(false, Ordering::SeqCst);
        if let Ok(mut cb) = self.rms_cb.lock() {
            *cb = None;
        }
        let raw = self
            .samples
            .lock()
            .map_err(|_| anyhow!("audio buffer poisoned"))?
            .clone();
        Ok(resample_linear(&raw, self.src_rate, TARGET_SAMPLE_RATE))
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
