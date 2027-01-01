//! Clean-room Bengali ASR orthographic canonicalizer and FST confusion rescorer (`MIT OR Apache-2.0`).
//!
//! Repairs common CTC/Whisper Bengali transcription errors (`র/ড়/ঢ়`, `ন/ণ`, `শ/ষ/স`, `ি/ী`,
//! `ু/ূ`, missing `হসন্ত`, space-before-kar artifacts, and NFD `য়/ড়/ঢ়` decompositions) against
//! the 99.5k embedded `Dict`, user words, and productive Bengali suffixes—without altering
//! already-valid high-frequency words or legitimate proper nouns.

use std::collections::{HashMap, HashSet};

use crate::dict::{fold_bengali_key, Dict, MAX_LEVENSHTEIN_QUERY_BYTES};

const HASANTA: char = '\u{09CD}';
const MAX_CONFUSION_VARIANTS: usize = 48;

static SUB_CONFUSIONS: &[(&str, &str)] = &[
    ("র", "\u{09DC}"),
    ("\u{09DC}", "র"),
    ("\u{09DC}", "\u{09DD}"),
    ("\u{09DD}", "\u{09DC}"),
    ("শ", "ষ"),
    ("শ", "স"),
    ("ষ", "শ"),
    ("ষ", "স"),
    ("স", "শ"),
    ("স", "ষ"),
    ("ন", "ণ"),
    ("ণ", "ন"),
    ("জ", "য"),
    ("য", "জ"),
    ("\u{09DF}", "য"),
    ("য", "\u{09DF}"),
    ("ব", "ভ"),
    ("ভ", "ব"),
    ("ক", "খ"),
    ("খ", "ক"),
    ("ত", "থ"),
    ("থ", "ত"),
    ("দ", "ধ"),
    ("ধ", "দ"),
    ("প", "ফ"),
    ("ফ", "প"),
    ("ট", "ঠ"),
    ("ঠ", "ট"),
    ("ড", "ঢ"),
    ("ঢ", "ড"),
    ("ং", "ঙ"),
    ("ঙ", "ং"),
    ("ি", "ী"),
    ("ী", "ি"),
    ("ু", "ূ"),
    ("ূ", "ু"),
    ("ই", "ঈ"),
    ("ঈ", "ই"),
    ("উ", "ঊ"),
    ("ঊ", "উ"),
];

static BENGALI_SUFFIX_LIST: &[&str] = &[
    "গুলোতেও",
    "গুলোকেও",
    "গুলোর",
    "গুলোকে",
    "গুলোতে",
    "গুলোই",
    "গুলোও",
    "গুলো",
    "গুলিকে",
    "গুলির",
    "গুলি",
    "গুলাকে",
    "গুলার",
    "গুলা",
    "দেরকে",
    "দের",
    "টাকে",
    "টিকে",
    "টাতে",
    "টিতে",
    "টার",
    "টির",
    "টা",
    "টি",
    "খানা",
    "খানি",
    "টুকু",
    "তেও",
    "কেও",
    "ের",
    "তে",
    "কে",
    "রা",
    "য়ে",
    "য়ে",
    "র",
    "ে",
];

/// Word-level result produced by `rescore_asr_word`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsrWordCorrection {
    pub word: String,
    pub changed: bool,
    pub dict_freq: u64,
    pub verified: bool,
}

/// Sentence-level summary produced by `rescore_asr_sentence`.
#[derive(Debug, Clone, PartialEq)]
pub struct AsrSentenceRescore {
    pub text: String,
    pub corrections: usize,
    pub verified_words: usize,
    pub total_words: usize,
    pub verified_ratio: f32,
}

fn is_dependent_bangla_sign(ch: char) -> bool {
    matches!(
        ch,
        '\u{0981}'..='\u{0983}'
            | '\u{09BC}'
            | '\u{09BE}'..='\u{09CC}'
            | '\u{09CD}'
            | '\u{09D7}'
    )
}

fn is_bangla_consonant(ch: char) -> bool {
    matches!(
        ch,
        '\u{0995}'..='\u{09B9}'
            | '\u{09DC}'..='\u{09DF}'
            | '\u{09CE}'
    )
}

fn is_bangla_char(ch: char) -> bool {
    matches!(ch, '\u{0980}'..='\u{09FF}')
}

/// Repairs dangling whitespace before Bengali dependent vowel/diacritic signs (`কার`/`হসন্ত`/`নুকতা`)
/// and canonicalizes NFC + Khanda-Ta (`ৎ`) across spoken Bengali transcripts.
pub fn normalize_voice_orthography(input: &str) -> String {
    let mut joined = String::with_capacity(input.len());
    let mut pending_spaces: usize = 0;

    for ch in input.chars() {
        if ch == '\u{200B}' || ch == '\u{FEFF}' {
            continue;
        }
        if ch == ' ' || ch == '\t' {
            if !joined.is_empty() {
                pending_spaces += 1;
            }
            continue;
        }
        if pending_spaces > 0 {
            let attach_prev =
                is_dependent_bangla_sign(ch) && joined.chars().last().is_some_and(is_bangla_char);
            if !attach_prev {
                joined.push(' ');
            }
            pending_spaces = 0;
        }
        joined.push(ch);
    }

    fold_bengali_key(joined.trim()).into_owned()
}

fn split_token_punct(token: &str) -> (&str, &str, &str) {
    let is_punct = |c: char| {
        matches!(
            c,
            '।' | ','
                | '.'
                | '?'
                | '!'
                | ';'
                | ':'
                | '"'
                | '\''
                | '('
                | ')'
                | '['
                | ']'
                | '—'
                | '-'
        )
    };
    let start = token
        .char_indices()
        .find(|&(_, c)| !is_punct(c))
        .map(|(idx, _)| idx)
        .unwrap_or(token.len());
    let tail = &token[start..];
    let end = tail
        .char_indices()
        .rev()
        .find(|&(_, c)| !is_punct(c))
        .map(|(idx, c)| idx + c.len_utf8())
        .unwrap_or(0);
    (&token[..start], &tail[..end], &tail[end..])
}

fn exact_or_user_freq(candidate: &str, dict: &Dict, user_words: &[(String, u64)]) -> Option<u64> {
    let mut best = dict.exact_freq(candidate);
    for (uword, ufreq) in user_words {
        if uword == candidate {
            let boosted = (*ufreq).saturating_add(500_000);
            best = Some(best.map_or(boosted, |f| f.max(boosted)));
        }
    }
    best
}

fn validated_stem_suffix_freq(
    word: &str,
    dict: &Dict,
    user_words: &[(String, u64)],
) -> Option<u64> {
    for &suffix in BENGALI_SUFFIX_LIST {
        if let Some(stem) = word.strip_suffix(suffix) {
            if stem.chars().count() >= 2 {
                if let Some(freq) = exact_or_user_freq(stem, dict, user_words) {
                    return Some(freq);
                }
            }
        }
    }
    None
}

fn push_variant(out: &mut Vec<String>, seen: &mut HashSet<String>, raw: String) {
    if out.len() >= MAX_CONFUSION_VARIANTS {
        return;
    }
    let normalized = fold_bengali_key(&raw).into_owned();
    if !normalized.is_empty() && seen.insert(normalized.clone()) {
        out.push(normalized);
    }
}

fn generate_confusion_variants(word: &str) -> Vec<String> {
    let chars: Vec<char> = word.chars().collect();
    let mut variants = Vec::new();
    let mut seen = HashSet::new();
    seen.insert(word.to_owned());

    // 1. Phonetic confusion substitutions at any matching grapheme offset.
    for (byte_idx, _) in word.char_indices() {
        let rest = &word[byte_idx..];
        for &(src, dst) in SUB_CONFUSIONS {
            if let Some(after) = rest.strip_prefix(src) {
                let mut mutated = String::with_capacity(word.len() + 4);
                mutated.push_str(&word[..byte_idx]);
                mutated.push_str(dst);
                mutated.push_str(after);
                push_variant(&mut variants, &mut seen, mutated);
            }
        }
    }

    // 2. Trailing `ত্` -> `ৎ`.
    if word.ends_with("ত্") {
        let mut s = word.strip_suffix("ত্").unwrap_or(word).to_owned();
        s.push('ৎ');
        push_variant(&mut variants, &mut seen, s);
    }

    // 3. Missing Hasanta insertion between two adjacent Bengali consonants (`শবদ` -> `শব্দ`).
    for idx in 0..chars.len().saturating_sub(1) {
        if is_bangla_consonant(chars[idx]) && is_bangla_consonant(chars[idx + 1]) {
            let mut mutated = String::with_capacity(word.len() + 4);
            for (j, &c) in chars.iter().enumerate() {
                mutated.push(c);
                if j == idx {
                    mutated.push(HASANTA);
                }
            }
            push_variant(&mut variants, &mut seen, mutated);
        }
    }

    // 4. Chandrabindu (`ঁ`) drop or insertion after first syllable vowel/consonant.
    for (idx, &ch) in chars.iter().enumerate() {
        if ch == 'ঁ' {
            let s: String = chars
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != idx)
                .map(|(_, &c)| c)
                .collect();
            push_variant(&mut variants, &mut seen, s);
        }
    }
    if chars.len() >= 2 && !chars.contains(&'ঁ') {
        let mut mutated = String::with_capacity(word.len() + 4);
        for (j, &c) in chars.iter().enumerate() {
            mutated.push(c);
            if j == 1 && !matches!(c, '্' | 'ং' | 'ঃ') {
                mutated.push('ঁ');
            }
        }
        push_variant(&mut variants, &mut seen, mutated);
    }

    variants
}

fn score_candidate(
    cand: &str,
    base_freq: u64,
    prev_word: Option<&str>,
    bigrams: Option<&HashMap<(String, String), u64>>,
) -> u64 {
    let bigram_bonus = match (prev_word, bigrams) {
        (Some(prev), Some(map)) => map
            .get(&(prev.to_owned(), cand.to_owned()))
            .copied()
            .unwrap_or(0)
            .saturating_mul(25_000),
        _ => 0,
    };
    base_freq.saturating_add(bigram_bonus)
}

static CONTEXT_SUB_CONFUSIONS: &[(&str, &str)] = &[
    ("ম", "ন"),
    ("ন", "ম"),
    ("ল", "ন"),
    ("ন", "ল"),
    ("ড", "\u{09DC}"),
    ("\u{09DC}", "ড"),
    ("র", "\u{09DC}"),
    ("\u{09DC}", "র"),
    ("শ", "ষ"),
    ("শ", "স"),
    ("ষ", "শ"),
    ("ষ", "স"),
    ("স", "শ"),
    ("স", "ষ"),
    ("ন", "ণ"),
    ("ণ", "ন"),
    ("ব", "ভ"),
    ("ভ", "ব"),
    ("জ", "য"),
    ("য", "জ"),
];

fn generate_contextual_confusion_variants(word: &str) -> Vec<String> {
    let mut variants = Vec::new();
    let mut seen = HashSet::new();
    seen.insert(word.to_owned());
    for (byte_idx, _) in word.char_indices() {
        let rest = &word[byte_idx..];
        for &(src, dst) in CONTEXT_SUB_CONFUSIONS {
            if let Some(after) = rest.strip_prefix(src) {
                let mut mutated = String::with_capacity(word.len() + 4);
                mutated.push_str(&word[..byte_idx]);
                mutated.push_str(dst);
                mutated.push_str(after);
                push_variant(&mut variants, &mut seen, mutated);
            }
        }
    }
    variants
}

fn bigram_hits(
    word: &str,
    prev_word: Option<&str>,
    bigrams: Option<&HashMap<(String, String), u64>>,
) -> u64 {
    match (prev_word, bigrams) {
        (Some(prev), Some(map)) => map
            .get(&(prev.to_owned(), word.to_owned()))
            .copied()
            .unwrap_or(0),
        _ => 0,
    }
}

/// Rescores a single ASR token against `Dict`, user words, autocorrect rules, and Bengali
/// confusion rules. Never alters high-confidence valid words or user-added words.
pub fn rescore_asr_word(
    raw_token: &str,
    dict: &Dict,
    user_words: &[(String, u64)],
    autocorrect: &[(String, String)],
    prev_word: Option<&str>,
    bigrams: Option<&HashMap<(String, String), u64>>,
) -> AsrWordCorrection {
    rescore_asr_word_with_confidence(
        raw_token,
        None,
        dict,
        user_words,
        autocorrect,
        prev_word,
        bigrams,
    )
}

/// Confidence-aware variant of [`rescore_asr_word`].
///
/// When `token_confidence` indicates an uncertain acoustic word (`< 0.88`) or a known bigram
/// strongly favors a single-substitution phonetic neighbor over a rare dictionary entry, repairs
/// valid-dict substitutions (e.g., `করুম` -> `করুন`) while preserving user words and rare
/// high-confidence proper nouns.
pub fn rescore_asr_word_with_confidence(
    raw_token: &str,
    token_confidence: Option<f32>,
    dict: &Dict,
    user_words: &[(String, u64)],
    autocorrect: &[(String, String)],
    prev_word: Option<&str>,
    bigrams: Option<&HashMap<(String, String), u64>>,
) -> AsrWordCorrection {
    let (prefix, core_raw, suffix) = split_token_punct(raw_token);
    if core_raw.is_empty() {
        return AsrWordCorrection {
            word: raw_token.to_owned(),
            changed: false,
            dict_freq: 0,
            verified: true,
        };
    }

    let core = fold_bengali_key(core_raw).into_owned();

    // Check explicit autocorrect rule first.
    for (trigger, replacement) in autocorrect {
        if trigger == &core {
            return AsrWordCorrection {
                word: format!("{prefix}{replacement}{suffix}"),
                changed: replacement != &core || core != core_raw,
                dict_freq: 1_000_000,
                verified: true,
            };
        }
    }

    // Never rewrite explicit user dictionary words.
    if let Some((_, ufreq)) = user_words.iter().find(|(w, _)| w == &core) {
        return AsrWordCorrection {
            word: format!("{prefix}{core}{suffix}"),
            changed: core != core_raw,
            dict_freq: (*ufreq).saturating_add(500_000),
            verified: true,
        };
    }

    // Check exact dictionary words — preserve unless low acoustic confidence or strong bigram
    // evidence favors a much stronger phonetic neighbor.
    if let Some(freq) = dict.exact_freq(&core) {
        let low_conf = token_confidence.is_some_and(|c| c < 0.88);
        let core_bg = bigram_hits(&core, prev_word, bigrams);
        if (low_conf || core_bg == 0) && !core.is_ascii() && core.chars().count() >= 3 {
            let mut best_neighbor: Option<(String, u64, u64)> = None;
            for cand in generate_contextual_confusion_variants(&core) {
                if let Some(cfreq) = dict.exact_freq(&cand) {
                    let cbg = bigram_hits(&cand, prev_word, bigrams);
                    let bigram_override = cbg > 0 && core_bg == 0;
                    let freq_override = low_conf
                        && cfreq >= freq.saturating_mul(12)
                        && cfreq >= 10_000;
                    if bigram_override || freq_override {
                        let total = score_candidate(&cand, cfreq, prev_word, bigrams);
                        if best_neighbor
                            .as_ref()
                            .is_none_or(|(_, _, bs)| total > *bs)
                        {
                            best_neighbor = Some((cand, cfreq, total));
                        }
                    }
                }
            }
            if let Some((chosen, cfreq, _)) = best_neighbor {
                return AsrWordCorrection {
                    word: format!("{prefix}{chosen}{suffix}"),
                    changed: true,
                    dict_freq: cfreq,
                    verified: true,
                };
            }
        }
        return AsrWordCorrection {
            word: format!("{prefix}{core}{suffix}"),
            changed: core != core_raw,
            dict_freq: freq,
            verified: true,
        };
    }

    // Preserve inflected forms whose stem is verified in the dictionary.
    if let Some(freq) = validated_stem_suffix_freq(&core, dict, user_words) {
        return AsrWordCorrection {
            word: format!("{prefix}{core}{suffix}"),
            changed: core != core_raw,
            dict_freq: freq,
            verified: true,
        };
    }

    // Keep pure-ASCII code-switched words untouched without forcing false Bengali substitutions.
    if core.is_ascii() {
        return AsrWordCorrection {
            word: raw_token.to_owned(),
            changed: false,
            dict_freq: 0,
            verified: false,
        };
    }

    // Probe bounded phonetic confusion edits on OOV Bengali tokens.
    let mut best_word: Option<(String, u64, u64)> = None;
    for cand in generate_confusion_variants(&core) {
        let freq_opt = exact_or_user_freq(&cand, dict, user_words)
            .or_else(|| validated_stem_suffix_freq(&cand, dict, user_words));
        if let Some(freq) = freq_opt {
            if freq >= 100 {
                let total = score_candidate(&cand, freq, prev_word, bigrams);
                if best_word
                    .as_ref()
                    .is_none_or(|(_, _, best_score)| total > *best_score)
                {
                    best_word = Some((cand, freq, total));
                }
            }
        }
    }

    // Fallback: conservative bounded FST Levenshtein distance-1 match for missing/extra matras.
    if best_word.is_none() && core.len() <= MAX_LEVENSHTEIN_QUERY_BYTES && core.chars().count() >= 3
    {
        let core_len = core.chars().count();
        let core_first = core.chars().next();
        for cand in dict.fuzzy_matches(&core, 1, 5) {
            let cand_len = cand.word.chars().count();
            if cand.frequency >= 800
                && core_len.abs_diff(cand_len) <= 1
                && cand.word.chars().next() == core_first
            {
                let total = score_candidate(&cand.word, cand.frequency, prev_word, bigrams);
                if best_word
                    .as_ref()
                    .is_none_or(|(_, _, best_score)| total > *best_score)
                {
                    best_word = Some((cand.word, cand.frequency, total));
                }
            }
        }
    }

    if let Some((chosen, freq, _)) = best_word {
        return AsrWordCorrection {
            word: format!("{prefix}{chosen}{suffix}"),
            changed: chosen != core || core != core_raw,
            dict_freq: freq,
            verified: true,
        };
    }

    AsrWordCorrection {
        word: format!("{prefix}{core}{suffix}"),
        changed: core != core_raw,
        dict_freq: 0,
        verified: false,
    }
}

/// Rescores an entire space-separated Bengali utterance, tracking previous words for bigram cues.
pub fn rescore_asr_sentence(
    raw_sentence: &str,
    dict: &Dict,
    user_words: &[(String, u64)],
    autocorrect: &[(String, String)],
    bigrams: Option<&HashMap<(String, String), u64>>,
) -> AsrSentenceRescore {
    rescore_asr_sentence_with_confidences(raw_sentence, &[], dict, user_words, autocorrect, bigrams)
}

/// Confidence-aware variant of [`rescore_asr_sentence`] accepting per-word acoustic confidence
/// aligned by whitespace token index (missing entries default to `None`).
pub fn rescore_asr_sentence_with_confidences(
    raw_sentence: &str,
    word_confidences: &[f32],
    dict: &Dict,
    user_words: &[(String, u64)],
    autocorrect: &[(String, String)],
    bigrams: Option<&HashMap<(String, String), u64>>,
) -> AsrSentenceRescore {
    let cleaned = normalize_voice_orthography(raw_sentence);
    if cleaned.is_empty() {
        return AsrSentenceRescore {
            text: String::new(),
            corrections: 0,
            verified_words: 0,
            total_words: 0,
            verified_ratio: 0.0,
        };
    }

    let mut out_tokens = Vec::new();
    let mut corrections = 0usize;
    let mut verified_words = 0usize;
    let mut total_words = 0usize;
    let mut prev_core: Option<String> = None;

    for (idx, raw_tok) in cleaned.split_whitespace().enumerate() {
        let token_conf = word_confidences.get(idx).copied();
        let res = rescore_asr_word_with_confidence(
            raw_tok,
            token_conf,
            dict,
            user_words,
            autocorrect,
            prev_core.as_deref(),
            bigrams,
        );
        let (_, bare, _) = split_token_punct(&res.word);
        if !bare.is_empty() {
            total_words += 1;
            if res.verified {
                verified_words += 1;
            }
            prev_core = Some(bare.to_owned());
        }
        if res.changed {
            corrections += 1;
        }
        out_tokens.push(res.word);
    }

    let verified_ratio = if total_words == 0 {
        1.0
    } else {
        verified_words as f32 / total_words as f32
    };

    AsrSentenceRescore {
        text: out_tokens.join(" "),
        corrections,
        verified_words,
        total_words,
        verified_ratio,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repairs_dangling_spaces_and_bengali_confusions_safely() {
        let dict = Dict::embedded();
        let spaced = normalize_voice_orthography("ব াংলা লিখ ি");
        assert_eq!(spaced, "বাংলা লিখি");
        assert_eq!(
            normalize_voice_orthography("কর ে এবং লিখ ি"),
            "করে এবং লিখি"
        );

        // `শবদ` (missing hasanta) -> `শব্দ`, `মানুশ` (শ/ষ) -> `মানুষ`
        let sent = rescore_asr_sentence("আমার শবদ এবং মানুশ", &dict, &[], &[], None);
        assert!(sent.text.contains("শব্দ"), "got {}", sent.text);
        assert!(sent.text.contains("মানুষ"), "got {}", sent.text);
        assert!(sent.verified_ratio > 0.75);

        // Low-confidence valid-dict nasal confusion repairs when strong bigram/freq evidence exists.
        let mut bg = HashMap::new();
        bg.insert(("জিজ্ঞেস".to_owned(), "করুন".to_owned()), 3);
        let fixed = rescore_asr_sentence_with_confidences(
            "জিজ্ঞেস করুম",
            &[0.95, 0.72],
            &dict,
            &[],
            &[],
            Some(&bg),
        );
        assert_eq!(fixed.text, "জিজ্ঞেস করুন");

        // User-added word is never overridden even at low confidence.
        let user_words = vec![("করুম".to_owned(), 5)];
        let kept = rescore_asr_sentence_with_confidences(
            "জিজ্ঞেস করুম",
            &[0.95, 0.72],
            &dict,
            &user_words,
            &[],
            Some(&bg),
        );
        assert_eq!(kept.text, "জিজ্ঞেস করুম");
    }
}
