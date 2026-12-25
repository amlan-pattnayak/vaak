/// Pure-Rust 16 kHz mono 16-bit PCM WAV encoder + lightweight RMS silence trimmer.

pub const TARGET_SAMPLE_RATE: u32 = 16_000;

/// Resamples mono f32 audio from `src_rate` to `dst_rate` using linear interpolation with a
/// lightweight box-filter pre-pass when downsampling to attenuate aliasing.
pub fn resample_linear(input: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if input.is_empty() || src_rate == 0 || dst_rate == 0 {
        return Vec::new();
    }
    if src_rate == dst_rate {
        return input.to_vec();
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let out_len = ((input.len() as f64) / ratio).floor() as usize;
    if out_len == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(out_len);
    let win = (ratio.floor() as usize).max(1);
    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        if win >= 2 {
            let start = src_pos.floor() as usize;
            let end = (start + win).min(input.len());
            let sum: f32 = input[start..end].iter().copied().sum();
            out.push(sum / (end - start).max(1) as f32);
        } else {
            let idx = src_pos.floor() as usize;
            let frac = (src_pos - idx as f64) as f32;
            let a = input[idx];
            let b = input.get(idx + 1).copied().unwrap_or(a);
            out.push(a + (b - a) * frac);
        }
    }
    out
}

/// Trims leading and trailing low-energy silence (preserves 150 ms padding on each end)
/// so Whisper does not hallucinate on dead air.
pub fn trim_silence(samples: &[f32], sample_rate: u32, rms_threshold: f32) -> Vec<f32> {
    if samples.is_empty() {
        return Vec::new();
    }
    let frame_len = (sample_rate as usize / 100).max(1) * 3; // 30 ms frames
    let mut first_active = None;
    let mut last_active = 0usize;

    for (idx, chunk) in samples.chunks(frame_len).enumerate() {
        let mean_sq = chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32;
        if mean_sq.sqrt() >= rms_threshold {
            if first_active.is_none() {
                first_active = Some(idx * frame_len);
            }
            last_active = ((idx + 1) * frame_len).min(samples.len());
        }
    }

    let Some(start_raw) = first_active else {
        return Vec::new();
    };
    let pad = (sample_rate as usize * 150) / 1000;
    let start = start_raw.saturating_sub(pad);
    let end = (last_active + pad).min(samples.len());
    samples[start..end].to_vec()
}

/// How much of a recording is not silence, in ms: its 30 ms frames at or above
/// `rms_threshold`, the same frames [`trim_silence`] calls active. Unlike the trimmed length,
/// this does not count the quiet between two sounds or the padding kept around them, so a
/// single short sound (the start cue, picked up by the microphone) stays short.
pub fn active_ms(samples: &[f32], sample_rate: u32, rms_threshold: f32) -> u64 {
    let frame_len = (sample_rate as usize / 100).max(1) * 3;
    let active: usize = samples
        .chunks(frame_len)
        .filter(|chunk| {
            let mean_sq = chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32;
            mean_sq.sqrt() >= rms_threshold
        })
        .map(<[f32]>::len)
        .sum();
    (active as u64 * 1000) / u64::from(sample_rate.max(1))
}

/// Encodes mono f32 samples (-1.0..=1.0) into a standard 16-bit PCM WAV byte buffer.
pub fn encode_wav_16khz(samples: &[f32]) -> Vec<u8> {
    let num_samples = samples.len() as u32;
    let data_bytes = num_samples * 2;
    let riff_size = 36 + data_bytes;

    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format = 1
    out.extend_from_slice(&1u16.to_le_bytes()); // Mono
    out.extend_from_slice(&TARGET_SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(TARGET_SAMPLE_RATE * 2).to_le_bytes()); // Byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // Block align
    out.extend_from_slice(&16u16.to_le_bytes()); // Bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let pcm = (clamped * i16::MAX as f32) as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_wav_header() {
        let wav = encode_wav_16khz(&[0.0, 0.5, -0.5, 1.0]);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + 8);
    }

    #[test]
    fn a_short_burst_is_little_sound_however_long_the_trimmed_recording() {
        let rate = TARGET_SAMPLE_RATE;
        let ms = |n: u32| (rate * n / 1000) as usize;
        // Two seconds of silence with a 60 ms burst in it, as a start cue picked up by the
        // microphone would be.
        let mut hold = vec![0.0f32; ms(2000)];
        for s in &mut hold[ms(300)..ms(360)] {
            *s = 0.2;
        }
        assert!(crate::command_list::SilentHold::SPOKEN_MS > 90);
        assert!(crate::command_list::SilentHold::SPOKEN_MS <= 120);
        // Trimming pads it past the 1/6 s that counts as "something recorded"...
        assert!(trim_silence(&hold, rate, 0.002).len() >= rate as usize / 6);
        // ...but there is under 100 ms of sound in it, wherever its frames fall.
        assert!(active_ms(&hold, rate, 0.002) <= 90);
        // A short, quiet word at the very start of a hold is more than that.
        let mut early = vec![0.0f32; ms(600)];
        for s in &mut early[ms(30)..ms(150)] {
            *s = 0.006;
        }
        assert!(active_ms(&early, rate, 0.002) >= 100);
        // A word is more.
        for s in &mut hold[ms(900)..ms(1300)] {
            *s = 0.01;
        }
        assert!(active_ms(&hold, rate, 0.002) >= 400);
        assert_eq!(active_ms(&[], rate, 0.002), 0);
    }

    #[test]
    fn trims_pure_silence_to_empty() {
        let silent = vec![0.0001f32; 16_000];
        assert!(trim_silence(&silent, 16_000, 0.008).is_empty());
    }
}
