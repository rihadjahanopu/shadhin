//! Clean-room Bengali inflectional suffix synthesizer (`MIT OR Apache-2.0`).
//!
//! When an inflected word (`stem + suffix`) is absent from the dictionary, splits
//! productive Romanized suffixes (`-gulo`, `-er`, `-der`, `-ke`, `-te`, `-ta`, etc.),
//! resolves the highest-ranked stem in the dictionary, and attaches the canonical
//! NFC Bengali suffix without requiring any external JSON or regex engine.

use crate::dict::Dict;
use crate::phonetic::PhoneticTransliterator;

/// Productive Bengali suffixes ordered strictly from longest Roman tail to shortest.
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
    ("khana", "খানা"),
    ("khani", "খানি"),
    ("tuku", "টুকু"),
    ("derke", "দেরকে"),
    ("der", "দের"),
    ("take", "টাকে"),
    ("tike", "টিকে"),
    ("tate", "টাতে"),
    ("tite", "টিতে"),
    ("tar", "টার"),
    ("tir", "টির"),
    ("tai", "টাই"),
    ("tii", "টিই"),
    ("ta", "টা"),
    ("ti", "টি"),
    ("teo", "তেও"),
    ("keo", "কেও"),
    ("er", "ের"),
    ("te", "তে"),
    ("ke", "কে"),
    ("ra", "রা"),
];

const HASANTA: char = '\u{09CD}';

/// Synthesizes dictionary-validated `stem + suffix` candidates when the Roman
/// buffer ends with a productive Bengali inflectional suffix.
pub(crate) fn synthesize_inflected_candidates(
    raw_ascii: &str,
    dict: &Dict,
    tr: &PhoneticTransliterator,
    limit: usize,
    min_suffix_len: usize,
) -> Vec<String> {
    if raw_ascii.len() < 5 || limit == 0 {
        return Vec::new();
    }

    let mut out = Vec::new();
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

        let stem_cands = tr.direct_dict_stem_candidates(stem_ascii, dict, 3);
        for (stem, _freq) in stem_cands {
            let joined = join_stem_and_suffix(&stem, bn_suffix);
            if !out.contains(&joined) {
                out.push(joined);
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }
    out
}

fn join_stem_and_suffix(stem: &str, suffix: &str) -> String {
    if suffix == "ের" {
        if let Some(last) = stem.chars().last() {
            if is_vowel_or_kar_or_hasanta(last) {
                if matches!(
                    last,
                    'আ' | 'া' | 'ই' | 'ী' | 'এ' | 'ে' | 'ও' | 'ো' | 'উ' | 'ূ'
                ) {
                    return format!("{stem}র");
                }
                return format!("{stem}য\u{09BC}ের");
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
