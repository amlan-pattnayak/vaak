//! Minimal, dependency-free WAV reader producing 16 kHz mono f32 samples in [-1.0, 1.0].

use anyhow::{anyhow, bail, Result};

const TARGET_SAMPLE_RATE: u32 = 16_000;

/// Parses a WAV byte buffer (PCM 16-bit LE or IEEE float 32-bit LE, mono or multi-channel)
/// and returns 16 kHz mono f32 samples.
pub fn parse_wav_mono_16k(bytes: &[u8]) -> Result<Vec<f32>> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        bail!("invalid WAV header (missing RIFF/WAVE)");
    }

    let mut pos = 12usize;
    let mut audio_format: Option<u16> = None;
    let mut channels: u16 = 1;
    let mut sample_rate: u32 = TARGET_SAMPLE_RATE;
    let mut bits_per_sample: u16 = 16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let chunk_size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into()?) as usize;
        let body_start = pos + 8;
        let body_end = body_start.saturating_add(chunk_size).min(bytes.len());

        if id == b"fmt " {
            if body_end - body_start < 16 {
                bail!("truncated WAV fmt chunk");
            }
            let b = &bytes[body_start..body_end];
            audio_format = Some(u16::from_le_bytes([b[0], b[1]]));
            channels = u16::from_le_bytes([b[2], b[3]]).max(1);
            sample_rate = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
            bits_per_sample = u16::from_le_bytes([b[14], b[15]]);
        } else if id == b"data" {
            data_slice = Some(&bytes[body_start..body_end]);
            break;
        }

        // Chunks are word-aligned (padded to even byte boundary).
        pos = body_start + chunk_size + (chunk_size & 1);
    }

    let fmt = audio_format.ok_or_else(|| anyhow!("WAV missing fmt chunk"))?;
    let data = data_slice.ok_or_else(|| anyhow!("WAV missing data chunk"))?;
    if sample_rate == 0 {
        bail!("WAV has invalid 0 Hz sample rate");
    }

    let interleaved: Vec<f32> = match (fmt, bits_per_sample) {
        (1, 16) => data
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
            .collect(),
        (3, 32) => data
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect(),
        _ => bail!(
            "unsupported WAV format={fmt} bits_per_sample={bits_per_sample} (expected 16-bit PCM or 32-bit float)"
        ),
    };

    let ch = channels as usize;
    let mono: Vec<f32> = if ch == 1 {
        interleaved
    } else {
        interleaved
            .chunks_exact(ch)
            .map(|frame| frame.iter().sum::<f32>() / ch as f32)
            .collect()
    };

    if sample_rate == TARGET_SAMPLE_RATE || mono.is_empty() {
        return Ok(mono);
    }

    // Linear resampling fallback when WAV isn't already 16 kHz.
    let ratio = sample_rate as f64 / TARGET_SAMPLE_RATE as f64;
    let out_len = ((mono.len() as f64) / ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src = i as f64 * ratio;
        let idx = src.floor() as usize;
        let frac = (src - idx as f64) as f32;
        let a = mono[idx.min(mono.len() - 1)];
        let b = mono[(idx + 1).min(mono.len() - 1)];
        out.push(a + (b - a) * frac);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_pcm16_wav(samples: &[i16], sample_rate: u32, channels: u16) -> Vec<u8> {
        let data_bytes = (samples.len() * 2) as u32;
        let byte_rate = sample_rate * channels as u32 * 2;
        let block_align = channels * 2;
        let mut out = Vec::with_capacity(44 + data_bytes as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        for &s in samples {
            out.extend_from_slice(&s.to_le_bytes());
        }
        out
    }

    #[test]
    fn parses_16k_mono_pcm() {
        let wav = make_pcm16_wav(&[0, 16384, -16384, 32767], 16_000, 1);
        let parsed = parse_wav_mono_16k(&wav).unwrap();
        assert_eq!(parsed.len(), 4);
        assert!((parsed[0] - 0.0).abs() < 1e-6);
        assert!((parsed[1] - 0.5).abs() < 1e-5);
        assert!((parsed[2] + 0.5).abs() < 1e-5);
    }

    #[test]
    fn downmixes_stereo_to_mono() {
        let wav = make_pcm16_wav(&[16384, -16384, 16384, 16384], 16_000, 2);
        let parsed = parse_wav_mono_16k(&wav).unwrap();
        assert_eq!(parsed.len(), 2);
        assert!(parsed[0].abs() < 1e-5);
        assert!((parsed[1] - 0.5).abs() < 1e-5);
    }
}
