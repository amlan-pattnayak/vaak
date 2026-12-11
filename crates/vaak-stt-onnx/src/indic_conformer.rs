//! Offline AI4Bharat IndicConformer 600M Multilingual (8-bit ONNX, CTC-only) inference.
//!
//! Expects a model directory matching `manasdutta04/indic-conformer-600m-multilingual-onnx`:
//! - `encoder.onnx`
//! - `ctc_decoder.onnx`
//! - `mel_filters.f32` (257 x 80 little-endian f32, row-major)
//! - `languages.json` (map of ISO code -> `{ ids: [256 tokens..., blank], tokens: [...] }`)

use std::collections::HashMap;
use std::f32::consts::PI;
use std::fs;
use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use ort::session::Session;
use ort::value::Tensor;
use serde::Deserialize;
use transcribe_rs::onnx::session;

const N_FFT: usize = 512;
const N_BINS: usize = N_FFT / 2 + 1; // 257
const N_MELS: usize = 80;
const WIN_LEN: usize = 400;
const HOP_LEN: usize = 160;
const PAD: usize = N_FFT / 2; // 256
const PRE_EMPH: f32 = 0.97;
const LOG_EPS: f32 = 5.960_464_5e-8; // 2^-24

#[derive(Debug, Clone, Deserialize)]
struct LanguageSpec {
    ids: Vec<usize>,
    tokens: Vec<String>,
}

pub struct IndicConformerModel {
    encoder: Session,
    decoder: Session,
    /// Row-major `[257, 80]` Mel filterbank matrix.
    mel_filters: Vec<f32>,
    languages: HashMap<String, LanguageSpec>,
}

impl IndicConformerModel {
    pub fn load(model_dir: &Path) -> Result<Self> {
        let encoder_path = model_dir.join("encoder.onnx");
        let decoder_path = model_dir.join("ctc_decoder.onnx");
        let mel_path = model_dir.join("mel_filters.f32");
        let lang_path = model_dir.join("languages.json");

        for p in [&encoder_path, &decoder_path, &mel_path, &lang_path] {
            if !p.exists() {
                bail!("IndicConformer file missing: {}", p.display());
            }
        }

        let mel_bytes = fs::read(&mel_path)
            .with_context(|| format!("failed reading {}", mel_path.display()))?;
        let expected_bytes = N_BINS * N_MELS * 4;
        if mel_bytes.len() != expected_bytes {
            bail!(
                "unexpected mel_filters.f32 size: got {} bytes, expected {}",
                mel_bytes.len(),
                expected_bytes
            );
        }
        let mel_filters: Vec<f32> = mel_bytes
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();

        let lang_raw = fs::read_to_string(&lang_path)
            .with_context(|| format!("failed reading {}", lang_path.display()))?;
        let languages: HashMap<String, LanguageSpec> =
            serde_json::from_str(&lang_raw).context("invalid languages.json")?;
        if languages.is_empty() {
            bail!("languages.json has no entries");
        }

        let encoder = session::create_session(&encoder_path)
            .map_err(|e| anyhow!("failed loading encoder.onnx: {e}"))?;
        let decoder = session::create_session(&decoder_path)
            .map_err(|e| anyhow!("failed loading ctc_decoder.onnx: {e}"))?;

        Ok(Self {
            encoder,
            decoder,
            mel_filters,
            languages,
        })
    }

    pub fn transcribe(&mut self, samples: &[f32], language: Option<&str>) -> Result<String> {
        if samples.len() < 400 {
            return Ok(String::new());
        }

        let (features, num_frames) = extract_log_mel_features(samples, &self.mel_filters);
        let audio_tensor = Tensor::from_array((vec![1usize, N_MELS, num_frames], features))
            .map_err(|e| anyhow!("encoder audio_signal tensor error: {e}"))?;
        let len_tensor = Tensor::from_array((vec![1usize], vec![num_frames as i64]))
            .map_err(|e| anyhow!("encoder length tensor error: {e}"))?;

        let enc_outputs = self
            .encoder
            .run(ort::inputs![audio_tensor, len_tensor])
            .map_err(|e| anyhow!("IndicConformer encoder run failed: {e}"))?;

        let (enc_shape, enc_data) = enc_outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow!("IndicConformer encoder output extraction failed: {e}"))?;
        let enc_dims: Vec<usize> = enc_shape.iter().map(|&d| d as usize).collect();
        let enc_vec = enc_data.to_vec();
        drop(enc_outputs);

        let dec_input = Tensor::from_array((enc_dims, enc_vec))
            .map_err(|e| anyhow!("ctc_decoder input tensor error: {e}"))?;
        let dec_outputs = self
            .decoder
            .run(ort::inputs![dec_input])
            .map_err(|e| anyhow!("IndicConformer ctc_decoder run failed: {e}"))?;

        let (out_shape, logits) = dec_outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow!("IndicConformer logits extraction failed: {e}"))?;

        let dims: Vec<usize> = out_shape.iter().map(|&d| d as usize).collect();
        let (time_steps, vocab_size, vocab_major) = match dims.as_slice() {
            [1, d1, d2] => {
                // Vocab size across all 22 languages + blank is 5633.
                if *d1 >= 5000 && *d2 < *d1 {
                    (*d2, *d1, true)
                } else {
                    (*d1, *d2, false)
                }
            }
            [d1, d2] => {
                if *d1 >= 5000 && *d2 < *d1 {
                    (*d2, *d1, true)
                } else {
                    (*d1, *d2, false)
                }
            }
            other => bail!("unexpected ctc_decoder output shape: {other:?}"),
        };

        let lang_code = resolve_language(
            &self.languages,
            language,
            logits,
            time_steps,
            vocab_size,
            vocab_major,
        );
        let spec = self
            .languages
            .get(&lang_code)
            .or_else(|| self.languages.get("hi"))
            .or_else(|| self.languages.values().next())
            .ok_or_else(|| anyhow!("no language entry available"))?;

        Ok(ctc_greedy_decode(
            logits,
            time_steps,
            vocab_size,
            vocab_major,
            &spec.ids,
            &spec.tokens,
        ))
    }
}

fn resolve_language(
    languages: &HashMap<String, LanguageSpec>,
    requested: Option<&str>,
    logits: &[f32],
    time_steps: usize,
    vocab_size: usize,
    vocab_major: bool,
) -> String {
    if let Some(raw) = requested {
        let norm = normalize_indic_lang(raw);
        if !norm.is_empty() && norm != "auto" && languages.contains_key(&norm) {
            return norm;
        }
    }

    // Auto-detect across the 22 languages by picking the language whose vocabulary has the
    // highest mean non-blank margin over blank across frames where a token beats blank.
    let mut best_lang = "hi".to_string();
    let mut best_score = f32::NEG_INFINITY;

    for (code, spec) in languages {
            let Some(&blank_id) = spec.ids.last() else {
                continue;
            };
            if blank_id >= vocab_size || spec.ids.len() < 2 {
                continue;
            }
            let piece_ids = &spec.ids[..spec.ids.len() - 1];
            let mut margin_sum = 0.0f32;
            let mut active_frames = 0usize;

            for t in 0..time_steps {
                let blank_val = logit_at(logits, t, blank_id, time_steps, vocab_size, vocab_major);
                let mut max_tok = f32::NEG_INFINITY;
                for &id in piece_ids {
                    if id < vocab_size {
                        let v = logit_at(logits, t, id, time_steps, vocab_size, vocab_major);
                        if v > max_tok {
                            max_tok = v;
                        }
                    }
                }
                if max_tok > blank_val {
                    margin_sum += max_tok - blank_val;
                    active_frames += 1;
                }
            }

            if active_frames > 0 {
                let score = margin_sum / active_frames as f32;
                if score > best_score {
                    best_score = score;
                    best_lang = code.clone();
                }
        }
    }

    best_lang
}

fn normalize_indic_lang(raw: &str) -> String {
    let base = raw
        .trim()
        .to_ascii_lowercase()
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_string();
    match base.as_str() {
        "od" | "ory" | "odia" | "oriya" => "or".to_string(),
        "hindi" => "hi".to_string(),
        "gujarati" => "gu".to_string(),
        "bengali" => "bn".to_string(),
        "tamil" => "ta".to_string(),
        "telugu" => "te".to_string(),
        "marathi" => "mr".to_string(),
        "kannada" => "kn".to_string(),
        "malayalam" => "ml".to_string(),
        "punjabi" => "pa".to_string(),
        "assamese" => "as".to_string(),
        "urdu" => "ur".to_string(),
        "nepali" => "ne".to_string(),
        "sanskrit" => "sa".to_string(),
        other => other.to_string(),
    }
}

#[inline]
fn logit_at(
    logits: &[f32],
    t: usize,
    v: usize,
    time_steps: usize,
    vocab_size: usize,
    vocab_major: bool,
) -> f32 {
    if vocab_major {
        logits[v * time_steps + t]
    } else {
        logits[t * vocab_size + v]
    }
}

fn ctc_greedy_decode(
    logits: &[f32],
    time_steps: usize,
    vocab_size: usize,
    vocab_major: bool,
    ids: &[usize],
    tokens: &[String],
) -> String {
    if ids.is_empty() || time_steps == 0 {
        return String::new();
    }
    let blank_pos = ids.len() - 1;
    let mut prev_pos: Option<usize> = None;
    let mut raw = String::new();

    for t in 0..time_steps {
        let mut best_pos = blank_pos;
        let mut best_val = f32::NEG_INFINITY;
        for (pos, &id) in ids.iter().enumerate() {
            if id < vocab_size {
                let v = logit_at(logits, t, id, time_steps, vocab_size, vocab_major);
                if v > best_val {
                    best_val = v;
                    best_pos = pos;
                }
            }
        }

        if prev_pos != Some(best_pos) && best_pos != blank_pos {
            if let Some(tok) = tokens.get(best_pos) {
                if tok != "<unk>" && tok != "<blk>" && tok != "<pad>" {
                    raw.push_str(tok);
                }
            }
        }
        prev_pos = Some(best_pos);
    }

    raw.replace('\u{2581}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Computes `[80, num_frames]` normalized log-mel features matching AI4Bharat NeMo preprocessing.
pub fn extract_log_mel_features(samples: &[f32], mel_filters: &[f32]) -> (Vec<f32>, usize) {
    // 1. Pre-emphasis 0.97
    let mut pre = Vec::with_capacity(samples.len().max(160));
    if samples.is_empty() {
        pre.resize(160, 0.0);
    } else {
        pre.push(samples[0]);
        for i in 1..samples.len() {
            pre.push(samples[i] - PRE_EMPH * samples[i - 1]);
        }
    }

    // 2. Reflect padding of 256 samples on each side (matching torch.stft center=True).
    let n = pre.len();
    let padded_len = n + 2 * PAD;
    let mut padded = Vec::with_capacity(padded_len);
    for i in 0..padded_len {
        let signed = i as isize - PAD as isize;
        let idx = reflect_index(signed, n);
        padded.push(pre[idx]);
    }

    // 3. Symmetric Hann window of length 400 centered inside the 512-sample FFT frame.
    let mut window = [0.0f32; N_FFT];
    let offset = (N_FFT - WIN_LEN) / 2; // 56
    for i in 0..WIN_LEN {
        window[offset + i] = 0.5 * (1.0 - (2.0 * PI * i as f32 / (WIN_LEN - 1) as f32).cos());
    }

    let num_frames = if padded_len >= N_FFT {
        1 + (padded_len - N_FFT) / HOP_LEN
    } else {
        1
    };

    let mut features = vec![0.0f32; N_MELS * num_frames];
    let mut re = [0.0f32; N_FFT];
    let mut im = [0.0f32; N_FFT];
    let mut power = [0.0f32; N_BINS];

    for frame in 0..num_frames {
        let start = frame * HOP_LEN;
        for i in 0..N_FFT {
            let s = padded.get(start + i).copied().unwrap_or(0.0);
            re[i] = s * window[i];
            im[i] = 0.0;
        }
        fft_512(&mut re, &mut im);
        for k in 0..N_BINS {
            power[k] = re[k] * re[k] + im[k] * im[k];
        }

        // Matrix multiply: power[257] * mel_filters[257, 80] -> mel[80]
        for m in 0..N_MELS {
            let mut sum = 0.0f32;
            for k in 0..N_BINS {
                sum += power[k] * mel_filters[k * N_MELS + m];
            }
            features[m * num_frames + frame] = (sum + LOG_EPS).ln();
        }
    }

    // 4. Per-band zero-mean, unit-variance normalization across frames.
    for m in 0..N_MELS {
        let row = &mut features[m * num_frames..(m + 1) * num_frames];
        let mean = row.iter().copied().sum::<f32>() / num_frames as f32;
        let denom = (num_frames.saturating_sub(1)).max(1) as f32;
        let var = row.iter().map(|&v| (v - mean) * (v - mean)).sum::<f32>() / denom;
        let std = var.sqrt() + 1e-5;
        for v in row.iter_mut() {
            *v = (*v - mean) / std;
        }
    }

    (features, num_frames)
}

fn reflect_index(mut idx: isize, len: usize) -> usize {
    if len <= 1 {
        return 0;
    }
    let max = (len - 1) as isize;
    while idx < 0 || idx > max {
        if idx < 0 {
            idx = -idx;
        }
        if idx > max {
            idx = 2 * max - idx;
        }
    }
    idx as usize
}

/// In-place 512-point radix-2 Cooley-Tukey complex FFT.
fn fft_512(re: &mut [f32; N_FFT], im: &mut [f32; N_FFT]) {
    // Bit-reversal permutation.
    let mut j = 0usize;
    for i in 1..N_FFT {
        let mut bit = N_FFT >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    // Butterfly stages (size = 2, 4, ..., 512).
    let mut len = 2usize;
    while len <= N_FFT {
        let half = len / 2;
        let ang = -2.0 * PI / len as f32;
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let mut start = 0usize;
        while start < N_FFT {
            let mut w_re = 1.0f32;
            let mut w_im = 0.0f32;
            for k in 0..half {
                let u_re = re[start + k];
                let u_im = im[start + k];
                let v_re = re[start + k + half] * w_re - im[start + k + half] * w_im;
                let v_im = re[start + k + half] * w_im + im[start + k + half] * w_re;
                re[start + k] = u_re + v_re;
                im[start + k] = u_im + v_im;
                re[start + k + half] = u_re - v_re;
                im[start + k + half] = u_im - v_im;
                let next_re = w_re * wlen_re - w_im * wlen_im;
                let next_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
                w_im = next_im;
            }
            start += len;
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_512_impulse_has_flat_spectrum() {
        let mut re = [0.0f32; N_FFT];
        let mut im = [0.0f32; N_FFT];
        re[0] = 1.0;
        fft_512(&mut re, &mut im);
        for k in 0..N_FFT {
            assert!((re[k] - 1.0).abs() < 1e-4, "bin {k} re={}", re[k]);
            assert!(im[k].abs() < 1e-4, "bin {k} im={}", im[k]);
        }
    }

    #[test]
    fn fft_512_cosine_peaks_at_target_bin() {
        let target_bin = 16usize;
        let mut re = [0.0f32; N_FFT];
        let mut im = [0.0f32; N_FFT];
        for n in 0..N_FFT {
            re[n] = (2.0 * PI * target_bin as f32 * n as f32 / N_FFT as f32).cos();
        }
        fft_512(&mut re, &mut im);
        let mag_peak = (re[target_bin].powi(2) + im[target_bin].powi(2)).sqrt();
        assert!((mag_peak - (N_FFT as f32 / 2.0)).abs() < 1e-2);
        let mag_dc = (re[0].powi(2) + im[0].powi(2)).sqrt();
        assert!(mag_dc < 1e-3);
    }

    #[test]
    fn ctc_decode_collapses_repeats_and_formats_sentencepiece() {
        // 3 pieces + blank at index 3 (vocab ids: [0, 1, 2, 10])
        let ids = vec![0, 1, 2, 10];
        let tokens = vec![
            "\u{2581}नम".to_string(),
            "स्ते".to_string(),
            "\u{2581}जी".to_string(),
        ];
        // 6 time steps, vocab_size = 11: emit [0, 0, 10, 1, 2, 2] -> "नमस्ते जी"
        let vocab_size = 11usize;
        let mut logits = vec![-10.0f32; 6 * vocab_size];
        let winners = [0usize, 0, 10, 1, 2, 2];
        for (t, &w) in winners.iter().enumerate() {
            logits[t * vocab_size + w] = 5.0;
        }
        let text = ctc_greedy_decode(&logits, 6, vocab_size, false, &ids, &tokens);
        assert_eq!(text, "नमस्ते जी");
    }

    #[test]
    fn log_mel_features_shape_and_finite() {
        let samples: Vec<f32> = (0..16_000)
            .map(|i| (2.0 * PI * 440.0 * i as f32 / 16_000.0).sin() * 0.2)
            .collect();
        let mel_filters = vec![0.01f32; N_BINS * N_MELS];
        let (feats, frames) = extract_log_mel_features(&samples, &mel_filters);
        assert_eq!(frames, 101);
        assert_eq!(feats.len(), N_MELS * frames);
        assert!(feats.iter().all(|v| v.is_finite()));
    }
}
