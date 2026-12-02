#[cfg(windows)]
use std::sync::{Arc, Mutex};
#[cfg(windows)]
use std::thread;

#[cfg(windows)]
use anyhow::{anyhow, Context, Result};
#[cfg(windows)]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
#[cfg(windows)]
use cpal::{SampleFormat, Stream};
#[cfg(windows)]
use crossbeam_channel::{bounded, unbounded, Sender};
#[cfg(windows)]
use vaak_core::ports::AudioCapture;
#[cfg(windows)]
use vaak_core::wav::TARGET_SAMPLE_RATE;

/// Linearly resamples mono f32 audio from `src_rate` to `dst_rate`.
pub fn resample_linear(input: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if input.is_empty() || src_rate == 0 || src_rate == dst_rate {
        return input.to_vec();
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let out_len = ((input.len() as f64) / ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let idx = src_pos.floor() as usize;
        let frac = (src_pos - idx as f64) as f32;
        let s0 = input[idx.min(input.len() - 1)];
        let s1 = input[(idx + 1).min(input.len() - 1)];
        out.push(s0 + (s1 - s0) * frac);
    }
    out
}

#[cfg(windows)]
enum AudioCmd {
    Start {
        on_rms: Box<dyn Fn(f32) + Send>,
        reply: Sender<Result<()>>,
    },
    Stop {
        reply: Sender<Result<Vec<f32>>>,
    },
}

#[cfg(windows)]
struct ActiveCapture {
    _stream: Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    src_rate: u32,
}

#[cfg(windows)]
fn open_wasapi_stream(on_rms: Box<dyn Fn(f32) + Send>) -> Result<ActiveCapture> {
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

    let samples: Arc<Mutex<Vec<f32>>> =
        Arc::new(Mutex::new(Vec::with_capacity(src_rate as usize * 15)));
    let samples_cb = Arc::clone(&samples);
    let rms_cb = Arc::new(Mutex::new(on_rms));

    let err_fn = |err| {
        tracing::warn!("WASAPI capture stream error: {err}");
    };

    let push_mono = move |mono: &[f32]| {
        if mono.is_empty() {
            return;
        }
        let rms = (mono.iter().map(|s| s * s).sum::<f32>() / mono.len() as f32).sqrt();
        if let Ok(cb) = rms_cb.try_lock() {
            cb(rms);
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
    Ok(ActiveCapture {
        _stream: stream,
        samples,
        src_rate,
    })
}

/// Thread-safe handle to a dedicated WASAPI audio thread (`cpal::Stream` stays pinned to one thread).
#[cfg(windows)]
pub struct WasapiAudioCapture {
    tx: Sender<AudioCmd>,
}

#[cfg(windows)]
impl WasapiAudioCapture {
    pub fn new() -> Self {
        let (tx, rx) = unbounded::<AudioCmd>();
        thread::spawn(move || {
            let mut active: Option<ActiveCapture> = None;
            while let Ok(cmd) = rx.recv() {
                match cmd {
                    AudioCmd::Start { on_rms, reply } => {
                        active = None;
                        let res = match open_wasapi_stream(on_rms) {
                            Ok(cap) => {
                                active = Some(cap);
                                Ok(())
                            }
                            Err(e) => Err(e),
                        };
                        let _ = reply.send(res);
                    }
                    AudioCmd::Stop { reply } => {
                        let res = if let Some(cap) = active.take() {
                            // Drop stream immediately so Bluetooth returns to A2DP.
                            drop(cap._stream);
                            match cap.samples.lock() {
                                Ok(raw) => Ok(resample_linear(&raw, cap.src_rate, TARGET_SAMPLE_RATE)),
                                Err(_) => Err(anyhow!("audio buffer poisoned")),
                            }
                        } else {
                            Ok(Vec::new())
                        };
                        let _ = reply.send(res);
                    }
                }
            }
        });
        Self { tx }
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
        let (reply_tx, reply_rx) = bounded(1);
        self.tx
            .send(AudioCmd::Start {
                on_rms,
                reply: reply_tx,
            })
            .map_err(|_| anyhow!("audio worker thread exited"))?;
        reply_rx
            .recv()
            .map_err(|_| anyhow!("audio worker failed to reply"))?
    }

    fn stop_recording(&self) -> Result<Vec<f32>> {
        let (reply_tx, reply_rx) = bounded(1);
        self.tx
            .send(AudioCmd::Stop { reply: reply_tx })
            .map_err(|_| anyhow!("audio worker thread exited"))?;
        reply_rx
            .recv()
            .map_err(|_| anyhow!("audio worker failed to reply"))?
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
