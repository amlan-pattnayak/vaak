use std::collections::{BTreeMap, HashMap};

use regex::{Captures, Regex};

/// Known Whisper silence hallucination strings.
pub const HALLUCINATIONS: &[&str] = &[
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

/// Returns true if the transcript is a known Whisper silence hallucination.
pub fn is_whisper_hallucination(text: &str) -> bool {
    let lowered = text.trim().to_ascii_lowercase();
    lowered.is_empty() || HALLUCINATIONS.contains(&lowered.as_str())
}

/// Normalizes a phonetic key for matching: lowercase and collapse spaces/hyphens to a single space.
fn normalize_phonetic_key(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_sep = false;
    for ch in s.trim().chars() {
        if ch.is_whitespace() || ch == '-' {
            if !in_sep && !out.is_empty() {
                out.push(' ');
                in_sep = true;
            }
        } else {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            in_sep = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Builds a regex fragment for a single spoken variant:
/// - Treats whitespace and hyphens interchangeably (`[\s-]+`).
/// - Only adds `\b` word boundaries on edges that start/end with an alphanumeric character
///   so non-word tokens like `C++` or `.env` still match cleanly.
fn spoken_to_regex_fragment(spoken: &str) -> Option<String> {
    let norm = normalize_phonetic_key(spoken);
    if norm.is_empty() {
        return None;
    }
    let parts: Vec<String> = norm.split(' ').map(regex::escape).collect();
    let body = parts.join(r"[\s-]+");
    let first_alnum = norm.chars().next().is_some_and(|c| c.is_alphanumeric());
    let last_alnum = norm.chars().last().is_some_and(|c| c.is_alphanumeric());
    let prefix = if first_alnum { r"\b" } else { "" };
    let suffix = if last_alnum { r"\b" } else { "" };
    Some(format!("{prefix}{body}{suffix}"))
}

/// Applies all phonetic_map replacements in a single longest-match-first pass.
/// Single-pass matching prevents cascading overwrites and multi-word shadowing.
pub fn apply_phonetic_map(input: &str, phonetic_map: &BTreeMap<String, String>) -> String {
    if input.is_empty() || phonetic_map.is_empty() {
        return input.to_string();
    }

    let mut lookup: HashMap<String, &str> = HashMap::with_capacity(phonetic_map.len());
    let mut entries: Vec<(String, &str)> = Vec::with_capacity(phonetic_map.len());
    for (spoken, canonical) in phonetic_map {
        let norm = normalize_phonetic_key(spoken);
        if norm.is_empty() {
            continue;
        }
        // Keep the entry in lookup; later/exact duplicates overwrite deterministically.
        if !lookup.contains_key(&norm) {
            entries.push((norm.clone(), canonical.as_str()));
        }
        lookup.insert(norm, canonical.as_str());
    }
    if entries.is_empty() {
        return input.to_string();
    }

    // Longest spoken phrase first so multi-word rules always win over shorter prefixes.
    entries.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));

    let fragments: Vec<String> = entries
        .iter()
        .filter_map(|(norm, _)| spoken_to_regex_fragment(norm))
        .collect();
    if fragments.is_empty() {
        return input.to_string();
    }

    let combined = format!("(?i)(?:{})", fragments.join("|"));
    let Ok(re) = Regex::new(&combined) else {
        return input.to_string();
    };

    re.replace_all(input, |caps: &Captures| {
        let matched = caps.get(0).map(|m| m.as_str()).unwrap_or("");
        let key = normalize_phonetic_key(matched);
        lookup
            .get(&key)
            .map(|s| (*s).to_string())
            .unwrap_or_else(|| matched.to_string())
    })
    .into_owned()
}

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
    if is_whisper_hallucination(trimmed) {
        return Tier0Outcome {
            text: String::new(),
            skip_llm: true,
        };
    }

    // 1. Strip unambiguous disfluencies (um, uh, er, hmm).
    let filler_re = Regex::new(r"(?i)\b(um+|uh+|er+|hmm+)\b[,\s]*").expect("valid filler regex");
    let mut cleaned = filler_re.replace_all(trimmed, " ").into_owned();

    // 2. Apply single-pass longest-first case-insensitive phonetic replacements.
    cleaned = apply_phonetic_map(&cleaned, phonetic_map);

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
    fn longest_match_wins_and_hyphen_matches_space() {
        let mut map = BTreeMap::new();
        map.insert("kora".into(), "Kora".into());
        map.insert("kora mangala".into(), "Koramangala".into());
        map.insert("tea mux".into(), "tmux".into());

        let out = run_tier0("meet at kora-mangala and open tea-mux", &map, 10, true);
        assert_eq!(out.text, "meet at Koramangala and open tmux");
    }

    #[test]
    fn single_pass_prevents_cascading_overwrites() {
        let mut map = BTreeMap::new();
        map.insert("alpha".into(), "beta".into());
        map.insert("beta".into(), "gamma".into());

        let out = run_tier0("alpha and beta", &map, 10, true);
        assert_eq!(out.text, "beta and gamma");
    }

    #[test]
    fn handles_non_word_tokens_and_dollar_signs() {
        let mut map = BTreeMap::new();
        map.insert("see plus plus".into(), "C++".into());
        map.insert("dot env".into(), ".env".into());
        map.insert("dollar one".into(), "$1".into());

        let out = run_tier0("edit dot env for see plus plus costs dollar one", &map, 15, true);
        assert_eq!(out.text, "edit .env for C++ costs $1");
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
