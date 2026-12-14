//! Non-blocking Linux playback for vaak's synthesized audio cues via `cpal`.

pub use vaak_core::sound::{pcm_f32_for, wav_for, SoundCue, SAMPLE_RATE};

/// Plays a soft non-blocking audio cue on the default Linux output device (PipeWire / PulseAudio / ALSA).
pub fn play(cue: SoundCue) {
    #[cfg(target_os = "linux")]
    {
        let pcm = pcm_f32_for(cue);
        let _ = std::thread::Builder::new()
            .name("vaak-sound-cue".into())
            .spawn(move || {
                let _ = play_blocking(pcm);
            });
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = cue;
    }
}

#[cfg(target_os = "linux")]
fn play_blocking(pcm: &'static [f32]) -> anyhow::Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use vaak_core::wav::resample_linear;

    let host = cpal::default_host();
    let Some(device) = host.default_output_device() else {
        return Ok(());
    };
    let config = device.default_output_config()?;
    let channels = config.channels() as usize;
    let out_rate = config.sample_rate().0;
    let resampled: Arc<Vec<f32>> = Arc::new(resample_linear(pcm, SAMPLE_RATE, out_rate));
    let cursor = Arc::new(AtomicUsize::new(0));
    let total = resampled.len();
    let duration_ms = ((total as f64 / out_rate.max(1) as f64) * 1000.0).ceil() as u64 + 60;

    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => {
            let buf = Arc::clone(&resampled);
            let pos = Arc::clone(&cursor);
            device.build_output_stream(
                &config.into(),
                move |data: &mut [f32], _| {
                    for frame in data.chunks_mut(channels) {
                        let i = pos.fetch_add(1, Ordering::Relaxed);
                        let s = buf.get(i).copied().unwrap_or(0.0);
                        for ch in frame.iter_mut() {
                            *ch = s;
                        }
                    }
                },
                |_| {},
                None,
            )?
        }
        cpal::SampleFormat::I16 => {
            let buf = Arc::clone(&resampled);
            let pos = Arc::clone(&cursor);
            device.build_output_stream(
                &config.into(),
                move |data: &mut [i16], _| {
                    for frame in data.chunks_mut(channels) {
                        let i = pos.fetch_add(1, Ordering::Relaxed);
                        let s = (buf.get(i).copied().unwrap_or(0.0) * i16::MAX as f32) as i16;
                        for ch in frame.iter_mut() {
                            *ch = s;
                        }
                    }
                },
                |_| {},
                None,
            )?
        }
        cpal::SampleFormat::U16 => {
            let buf = Arc::clone(&resampled);
            let pos = Arc::clone(&cursor);
            device.build_output_stream(
                &config.into(),
                move |data: &mut [u16], _| {
                    for frame in data.chunks_mut(channels) {
                        let i = pos.fetch_add(1, Ordering::Relaxed);
                        let s = ((buf.get(i).copied().unwrap_or(0.0) * 0.5 + 0.5) * u16::MAX as f32)
                            as u16;
                        for ch in frame.iter_mut() {
                            *ch = s;
                        }
                    }
                },
                |_| {},
                None,
            )?
        }
        _ => return Ok(()),
    };

    stream.play()?;
    std::thread::sleep(Duration::from_millis(duration_ms));
    drop(stream);
    Ok(())
}
