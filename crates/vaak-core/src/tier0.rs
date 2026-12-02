use std::collections::BTreeMap;

use regex::Regex;

/// Known Whisper silence hallucination strings.
const HALLUCINATIONS: &[&str] = &[
    "thank you.",
    "thank you",
    "thanks for watching.",
    "thanks for watching!",
    "subtitles by",
    "you",
];

const SELF_CORRECTION_CUES: &[&str] = &[
    "wait",
    "actually",
    "scratch that",
    "i mean",
    "no,",
    "no ",
    "instead",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tier0Outcome {
    pub text: String,
    pub skip_llm: bool,
}

/// Deterministic Tier 0 fast-path (< 2 ms, 0 VRAM).
pub fn run_tier0(
    raw: &str,
    phonetic_map: &BTreeMap<String, String>,
    bypass_max_words: usize,
    llm_disabled: bool,
) -> Tier0Outcome {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Tier0Outcome {
            text: String::new(),
            skip_llm: true,
        };
    }

    let lowered = trimmed.to_ascii_lowercase();
    if HALLUCINATIONS.contains(&lowered.as_str()) {
        return Tier0Outcome {
            text: String::new(),
            skip_llm: true,
        };
    }

    // 1. Strip unambiguous disfluencies (um, uh, er, hmm).
    let filler_re = Regex::new(r"(?i)\b(um+|uh+|er+|hmm+)\b[,\s]*").expect("valid filler regex");
    let mut cleaned = filler_re.replace_all(trimmed, " ").into_owned();

    // 2. Apply exact case-insensitive whole-word phonetic replacements.
    for (spoken, canonical) in phonetic_map {
        let pattern = format!(r"(?i)\b{}\b", regex::escape(spoken));
        if let Ok(re) = Regex::new(&pattern) {
            cleaned = re.replace_all(&cleaned, canonical.as_str()).into_owned();
        }
    }

    // Collapse repeated whitespace.
    let ws_re = Regex::new(r"\s{2,}").expect("valid whitespace regex");
    cleaned = ws_re.replace_all(cleaned.trim(), " ").into_owned();

    let word_count = cleaned.split_whitespace().count();
    let lower_cleaned = cleaned.to_ascii_lowercase();
    let has_correction_cue = SELF_CORRECTION_CUES
        .iter()
        .any(|cue| lower_cleaned.contains(cue));

    let skip_llm = llm_disabled || (word_count <= bypass_max_words && !has_correction_cue);

    Tier0Outcome {
        text: cleaned,
        skip_llm,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_fillers_and_applies_phonetic_map() {
        let mut map = BTreeMap::new();
        map.insert("herder".into(), "herdr".into());
        map.insert("neowim".into(), "Neovim".into());
        map.insert("tea mux".into(), "tmux".into());

        let out = run_tier0(
            "uh check herder in tea mux and NeoWim",
            &map,
            5,
            false,
        );
        assert_eq!(out.text, "check herdr in tmux and Neovim");
        assert!(!out.skip_llm); // 7 words > 5
    }

    #[test]
    fn bypasses_llm_for_short_clean_utterance() {
        let map = BTreeMap::new();
        let out = run_tier0("run unit tests", &map, 5, false);
        assert_eq!(out.text, "run unit tests");
        assert!(out.skip_llm);
    }

    #[test]
    fn keeps_llm_when_self_correction_cue_present() {
        let map = BTreeMap::new();
        let out = run_tier0("use Redis wait SQLite", &map, 5, false);
        assert!(!out.skip_llm);
    }

    #[test]
    fn drops_known_whisper_hallucination() {
        let map = BTreeMap::new();
        let out = run_tier0("Thanks for watching.", &map, 5, false);
        assert!(out.text.is_empty());
        assert!(out.skip_llm);
    }
}
