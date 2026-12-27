//! Clean-room Bengali inflectional suffix synthesizer (`MIT OR Apache-2.0`).
//!
//! When an inflected word (`stem + suffix`) is absent from the dictionary, splits
//! productive Romanized suffixes (`-gulo`, `-er`, `-der`, `-ke`, `-te`, `-ta`, etc.),
//! resolves the highest-ranked stem in the dictionary, and attaches the canonical
//! NFC Bengali suffix without requiring any external JSON or regex engine.

use std::collections::HashMap;

use crate::dict::{fold_bengali_key, Dict};
use crate::phonetic::PhoneticTransliterator;
use crate::smart_cache::SmartCache;

/// Returns the read-only built-in productive suffix catalog for learning & reference UIs.
pub fn productive_suffixes() -> &'static [(&'static str, &'static str)] {
    PRODUCTIVE_SUFFIXES
}

/// Productive Bengali suffixes ordered strictly from longest Roman tail to shortest.
/// Covers plural+case stacking (`-guloteo`, `-derke`), classifiers, emphatics, and case endings.
static PRODUCTIVE_SUFFIXES: &[(&str, &str)] = &[
    ("guloteo", "গুলোতেও"),
    ("gulokeo", "গুলোকেও"),
    ("guloke", "গুলোকে"),
    ("gulote", "গুলোতে"),
    ("gulor", "গুলোর"),
    ("guloi", "গুলোই"),
    ("guloo", "গুলোও"),
    ("gulo", "গুলো"),
    ("gulike", "গুলিকে"),
    ("gulir", "গুলির"),
    ("guli", "গুলি"),
    ("gulake", "গুলাকে"),
    ("gular", "গুলার"),
    ("gula", "গুলা"),
    ("khanai", "খানাই"),
    ("khana", "খানা"),
    ("khani", "খানি"),
    ("tukui", "টুকুই"),
    ("tuku", "টুকু"),
    ("joner", "জনের"),
    ("jonke", "জনকে"),
    ("jon", "জন"),
    ("derke", "দেরকে"),
    ("dero", "দেরও"),
    ("deri", "দেরই"),
    ("der", "দের"),
    ("take", "টাকে"),
    ("tike", "টিকে"),
    ("tate", "টাতে"),
    ("tite", "টিতে"),
    ("tario", "টারও"),
    ("tar", "টার"),
    ("tir", "টির"),
    ("taio", "টাইও"),
    ("tai", "টাই"),
    ("tii", "টিই"),
    ("ta", "টা"),
    ("ti", "টি"),
    ("teo", "তেও"),
    ("tei", "তেই"),
    ("keo", "কেও"),
    ("kei", "কেই"),
    ("eri", "েরই"),
    ("ero", "েরও"),
    ("er", "ের"),
    ("te", "তে"),
    ("ke", "কে"),
    ("ra", "রা"),
    ("eo", "েও"),
    ("oi", "ই"),
    ("mulok", "মূলক"),
    ("jonok", "জনক"),
    ("purno", "পূর্ণ"),
    ("joggo", "যোগ্য"),
    ("shil", "শীল"),
    ("badi", "বাদী"),
    ("heen", "হীন"),
    ("bhabe", "ভাবে"),
];

const HASANTA: char = '\u{09CD}';

/// Synthesizes dictionary- or personal-stem-validated `stem + suffix` candidates when the
/// Roman buffer ends with a productive Bengali inflectional suffix.
pub(crate) fn synthesize_inflected_candidates(
    raw_ascii: &str,
    dict: &Dict,
    user_dict: &HashMap<String, u64>,
    cache: Option<&SmartCache>,
    now_secs: u64,
    tr: &PhoneticTransliterator,
    limit: usize,
    min_suffix_len: usize,
) -> Vec<String> {
    if raw_ascii.len() < 4 || limit == 0 {
        return Vec::new();
    }

    let mut ranked: Vec<(String, u64)> = Vec::new();
    for &(roman_suffix, bn_suffix) in PRODUCTIVE_SUFFIXES {
        if roman_suffix.len() < min_suffix_len {
            continue;
        }
        let Some(stem_ascii) = raw_ascii.strip_suffix(roman_suffix) else {
            continue;
        };
        if stem_ascii.len() < 3 {
            continue;
        }

        // Check user_dict & SmartCache personal stems FIRST so names (`রিয়াদ` -> `রিয়াদের`)
        // and custom domain words (`স্বাধীন` -> `স্বাধীনের`) always win ahead of weaker FST guesses.
        if !user_dict.is_empty() || cache.is_some() {
            for stem_var in tr.variants_with_dict(stem_ascii, dict) {
                let folded = fold_bengali_key(&stem_var);
                let u_freq = user_dict.get(folded.as_ref()).copied().unwrap_or(0);
                let c_bonus = cache
                    .filter(|c| c.contains_stem(folded.as_ref(), now_secs))
                    .map_or(0, |c| {
                        (c.unigram_score(folded.as_ref(), now_secs) as u64) * 5_000
                    });
                if u_freq > 0 || c_bonus > 0 {
                    let joined = join_stem_and_suffix(folded.as_ref(), bn_suffix);
                    let score = u_freq.saturating_add(c_bonus).saturating_add(250_000);
                    push_best(&mut ranked, joined, score);
                }
            }
        }

        let stem_cands = tr.direct_dict_stem_candidates(stem_ascii, dict, 4);
        for (stem, freq) in stem_cands {
            let joined = join_stem_and_suffix(&stem, bn_suffix);
            push_best(&mut ranked, joined, freq);
        }
    }

    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.into_iter().take(limit).map(|(w, _)| w).collect()
}

fn push_best(out: &mut Vec<(String, u64)>, word: String, score: u64) {
    if let Some((_, existing)) = out.iter_mut().find(|(w, _)| w == &word) {
        *existing = (*existing).max(score);
    } else {
        out.push((word, score));
    }
}

fn join_stem_and_suffix(stem: &str, suffix: &str) -> String {
    if matches!(suffix, "ের" | "েরই" | "েরও") {
        let extra = suffix.strip_prefix("ের").unwrap_or("");
        if let Some(last) = stem.chars().last() {
            if is_vowel_or_kar_or_hasanta(last) {
                if matches!(
                    last,
                    'আ' | 'া' | 'ই' | 'ী' | 'এ' | 'ে' | 'ও' | 'ো' | 'উ' | 'ূ'
                ) {
                    return format!("{stem}র{extra}");
                }
                return format!("{stem}য\u{09BC}ের{extra}");
            }
        }
    }
    format!("{stem}{suffix}")
}

fn is_vowel_or_kar_or_hasanta(ch: char) -> bool {
    matches!(
        ch,
        'অ'..='ঔ' | 'া'..='ৌ' | 'ং' | 'ঃ' | 'ঁ' | 'ৎ' | HASANTA
    )
}
