//! Synthesized soft audio cues for dictation start, stop, and cancel.
//!
//! Pure-Rust 44.1 kHz 16-bit mono PCM / RIFF WAV synthesis shared across Windows and Linux
//! playback backends so there are no external audio files and identical tactile cues on every OS.

use std::f32::consts::PI;
use std::sync::OnceLock;

pub const SAMPLE_RATE: u32 = 44_100;

/// Tactile audio cues played when `general.sounds = true`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundCue {
    /// Listening started (soft rising tap).
    Start,
    /// Listening stopped / recording ended (soft descending settling tap).
    Stop,
    /// Listening cancelled via Esc (short low muted tap).
    Cancel,
}

static START_WAV: OnceLock<Vec<u8>> = OnceLock::new();
static STOP_WAV: OnceLock<Vec<u8>> = OnceLock::new();
static CANCEL_WAV: OnceLock<Vec<u8>> = OnceLock::new();

static START_PCM: OnceLock<Vec<f32>> = OnceLock::new();
static STOP_PCM: OnceLock<Vec<f32>> = OnceLock::new();
static CANCEL_PCM: OnceLock<Vec<f32>> = OnceLock::new();

fn cue_params(cue: SoundCue) -> (f32, f32, f32, f32, f32, f32) {
    match cue {
        SoundCue::Start => (587.33, 880.0, 0.064, 0.24, 0.18, 48.0),
        SoundCue::Stop => (783.99, 523.25, 0.070, 0.22, 0.14, 42.0),
        SoundCue::Cancel => (349.23, 261.63, 0.055, 0.20, 0.0, 55.0),
    }
}

/// Returns a `'static` RIFF/WAVE 16-bit mono 44.1 kHz buffer for the given cue.
pub fn wav_for(cue: SoundCue) -> &'static [u8] {
    let (s, e, d, g, h2, dec) = cue_params(cue);
    match cue {
        SoundCue::Start => START_WAV.get_or_init(|| synthesize_wav(s, e, d, g, h2, dec)),
        SoundCue::Stop => STOP_WAV.get_or_init(|| synthesize_wav(s, e, d, g, h2, dec)),
        SoundCue::Cancel => CANCEL_WAV.get_or_init(|| synthesize_wav(s, e, d, g, h2, dec)),
    }
}

/// Returns `'static` normalized f32 mono 44.1 kHz samples for the given cue.
pub fn pcm_f32_for(cue: SoundCue) -> &'static [f32] {
    let (s, e, d, g, h2, dec) = cue_params(cue);
    match cue {
        SoundCue::Start => START_PCM.get_or_init(|| synthesize_pcm_f32(s, e, d, g, h2, dec)),
        SoundCue::Stop => STOP_PCM.get_or_init(|| synthesize_pcm_f32(s, e, d, g, h2, dec)),
        SoundCue::Cancel => CANCEL_PCM.get_or_init(|| synthesize_pcm_f32(s, e, d, g, h2, dec)),
    }
}

fn synthesize_pcm_f32(
    start_hz: f32,
    end_hz: f32,
    duration_sec: f32,
    gain: f32,
    harmonic2_mix: f32,
    decay_rate: f32,
) -> Vec<f32> {
    let num_samples = (SAMPLE_RATE as f32 * duration_sec).round() as usize;
    let attack_samples = ((SAMPLE_RATE as f32 * 0.003).round() as usize).max(1);
    let release_samples = ((SAMPLE_RATE as f32 * 0.008).round() as usize).max(1);
    let mut out = Vec::with_capacity(num_samples);
    let mut phase = 0.0f32;
    let glide_sec = (duration_sec * 0.45).max(0.001);

    for i in 0..num_samples {
        let t = i as f32 / SAMPLE_RATE as f32;
        let u = (t / glide_sec).clamp(0.0, 1.0);
        let smooth_u = u * u * (3.0 - 2.0 * u);
        let freq = start_hz + (end_hz - start_hz) * smooth_u;
        phase += 2.0 * PI * freq / SAMPLE_RATE as f32;

        let attack = if i < attack_samples {
            0.5 * (1.0 - (PI * i as f32 / attack_samples as f32).cos())
        } else {
            1.0
        };
        let tail = if i + release_samples > num_samples {
            let rem = num_samples.saturating_sub(i) as f32 / release_samples as f32;
            0.5 * (1.0 - (PI * rem).cos())
        } else {
            1.0
        };
        let env = attack * tail * (-t * decay_rate).exp();
        let osc = phase.sin() + harmonic2_mix * (2.0 * phase).sin();
        out.push((osc * env * gain).clamp(-1.0, 1.0));
    }
    out
}

fn synthesize_wav(
    start_hz: f32,
    end_hz: f32,
    duration_sec: f32,
    gain: f32,
    harmonic2_mix: f32,
    decay_rate: f32,
) -> Vec<u8> {
    let samples = synthesize_pcm_f32(start_hz, end_hz, duration_sec, gain, harmonic2_mix, decay_rate);
    let data_bytes = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for s in samples {
        let pcm = (s * i16::MAX as f32).round() as i16;
        wav.extend_from_slice(&pcm.to_le_bytes());
    }
    wav
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesized_wav_has_valid_riff_header_and_nonzero_audio() {
        for cue in [SoundCue::Start, SoundCue::Stop, SoundCue::Cancel] {
            let wav = wav_for(cue);
            assert!(wav.len() > 44);
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            assert_eq!(&wav[12..16], b"fmt ");
            assert_eq!(&wav[36..40], b"data");
            let data_len = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
            assert_eq!(wav.len(), 44 + data_len);

            let mut peak = 0i32;
            for chunk in wav[44..].chunks_exact(2) {
                let s = i16::from_le_bytes([chunk[0], chunk[1]]) as i32;
                peak = peak.max(s.abs());
            }
            assert!(peak > 1_000, "cue {:?} should be audible, peak={}", cue, peak);
            assert!(peak < 16_000, "cue {:?} should stay soft, peak={}", cue, peak);
        }
    }
}
