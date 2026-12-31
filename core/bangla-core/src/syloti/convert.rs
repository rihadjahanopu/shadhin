//! Deterministic pure-Rust Bengali (`U+0980..=U+09FF`) to Syloti Nagri (`U+A800..=U+A82C`)
//! script converter and token validator (`#![deny(unsafe_code)]`, zero panics).

use crate::dict::fold_bengali_key;
use unicode_normalization::UnicodeNormalization;

pub const SYLOTI_A: char = '\u{A800}';
pub const SYLOTI_I: char = '\u{A801}';
pub const SYLOTI_DVISVARA: char = '\u{A802}';
pub const SYLOTI_U: char = '\u{A803}';
pub const SYLOTI_E: char = '\u{A804}';
pub const SYLOTI_O: char = '\u{A805}';
pub const SYLOTI_HASANTA: char = '\u{A806}';
pub const SYLOTI_KO: char = '\u{A807}';
pub const SYLOTI_KHO: char = '\u{A808}';
pub const SYLOTI_GO: char = '\u{A809}';
pub const SYLOTI_GHO: char = '\u{A80A}';
pub const SYLOTI_ANUSVARA: char = '\u{A80B}';
pub const SYLOTI_CO: char = '\u{A80C}';
pub const SYLOTI_CHO: char = '\u{A80D}';
pub const SYLOTI_JO: char = '\u{A80E}';
pub const SYLOTI_JHO: char = '\u{A80F}';
pub const SYLOTI_TTO: char = '\u{A810}';
pub const SYLOTI_TTHO: char = '\u{A811}';
pub const SYLOTI_DDO: char = '\u{A812}';
pub const SYLOTI_DDHO: char = '\u{A813}';
pub const SYLOTI_TO: char = '\u{A814}';
pub const SYLOTI_THO: char = '\u{A815}';
pub const SYLOTI_DO: char = '\u{A816}';
pub const SYLOTI_DHO: char = '\u{A817}';
pub const SYLOTI_NO: char = '\u{A818}';
pub const SYLOTI_PO: char = '\u{A819}';
pub const SYLOTI_PHO: char = '\u{A81A}';
pub const SYLOTI_BO: char = '\u{A81B}';
pub const SYLOTI_BHO: char = '\u{A81C}';
pub const SYLOTI_MO: char = '\u{A81D}';
pub const SYLOTI_RO: char = '\u{A81E}';
pub const SYLOTI_LO: char = '\u{A81F}';
pub const SYLOTI_RRO: char = '\u{A820}';
pub const SYLOTI_SO: char = '\u{A821}';
pub const SYLOTI_HO: char = '\u{A822}';
pub const SYLOTI_SIGN_A: char = '\u{A823}';
pub const SYLOTI_SIGN_I: char = '\u{A824}';
pub const SYLOTI_SIGN_U: char = '\u{A825}';
pub const SYLOTI_SIGN_E: char = '\u{A826}';
pub const SYLOTI_SIGN_OO: char = '\u{A827}';
pub const SYLOTI_ALT_HASANTA: char = '\u{A82C}';

/// Returns `true` if `ch` belongs to the Syloti Nagri Unicode script block (`U+A800..=U+A82C`).
pub fn is_syloti_char(ch: char) -> bool {
    matches!(ch, '\u{A800}'..='\u{A827}' | '\u{A82C}')
}

/// Returns `true` if `text` contains any code point inside the Unicode Syloti Nagri block (`U+A800..=U+A82F`).
pub fn contains_syloti_nagri(text: &str) -> bool {
    text.chars().any(|ch| matches!(ch, '\u{A800}'..='\u{A82F}'))
}

/// Returns `true` if `ch` is a Syloti Nagri consonant letter (`U+A807..=U+A822` excluding `U+A80B`).
pub fn is_syloti_consonant(ch: char) -> bool {
    matches!(ch, '\u{A807}'..='\u{A80A}' | '\u{A80C}'..='\u{A822}')
}

/// Returns `true` if `ch` is a Syloti Nagri dependent combining sign/matra or hasanta.
pub fn is_syloti_combining_mark(ch: char) -> bool {
    matches!(
        ch,
        '\u{A802}' | '\u{A806}' | '\u{A80B}' | '\u{A823}'..='\u{A827}' | '\u{A82C}'
    )
}

/// Returns `true` if `word` is a clean NFC Syloti Nagri lexicon token (length `>= 2` chars,
/// no leading combining marks, no trailing joining `U+A806`, allows word-final `U+A82C`).
pub fn is_valid_syloti_word(word: &str) -> bool {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if is_syloti_combining_mark(first) {
        return false;
    }
    let mut len = 1usize;
    let mut last = first;
    if !is_syloti_char(first) {
        return false;
    }
    for ch in chars {
        if !is_syloti_char(ch) {
            return false;
        }
        len += 1;
        last = ch;
    }
    len >= 2 && last != SYLOTI_HASANTA
}

fn is_bn_consonant(ch: char) -> bool {
    matches!(ch, '\u{0995}'..='\u{09B9}' | '\u{09CE}')
}

fn is_bn_matra(ch: char) -> bool {
    matches!(ch, '\u{09BE}'..='\u{09CC}')
}

fn map_bn_consonant(ch: char) -> Option<char> {
    match ch {
        'ক' => Some(SYLOTI_KO),
        'খ' => Some(SYLOTI_KHO),
        'গ' => Some(SYLOTI_GO),
        'ঘ' => Some(SYLOTI_GHO),
        'ঙ' => Some(SYLOTI_ANUSVARA),
        'চ' => Some(SYLOTI_CO),
        'ছ' => Some(SYLOTI_CHO),
        'জ' | 'য' => Some(SYLOTI_JO),
        'ঝ' => Some(SYLOTI_JHO),
        'ঞ' | 'ণ' | 'ন' => Some(SYLOTI_NO),
        'ট' => Some(SYLOTI_TTO),
        'ঠ' => Some(SYLOTI_TTHO),
        'ড' => Some(SYLOTI_DDO),
        'ঢ' => Some(SYLOTI_DDHO),
        'ত' => Some(SYLOTI_TO),
        'থ' => Some(SYLOTI_THO),
        'দ' => Some(SYLOTI_DO),
        'ধ' => Some(SYLOTI_DHO),
        'প' => Some(SYLOTI_PO),
        'ফ' => Some(SYLOTI_PHO),
        'ব' => Some(SYLOTI_BO),
        'ভ' => Some(SYLOTI_BHO),
        'ম' => Some(SYLOTI_MO),
        'র' => Some(SYLOTI_RO),
        'ল' => Some(SYLOTI_LO),
        'শ' | 'ষ' | 'স' => Some(SYLOTI_SO),
        'হ' => Some(SYLOTI_HO),
        _ => None,
    }
}

fn push_ya_nukta_with_optional_matra(out: &mut String, next_matra: Option<char>) {
    match next_matra {
        Some('া') => {
            out.push(SYLOTI_A);
        }
        Some('ি' | 'ী') => {
            out.push(SYLOTI_I);
        }
        Some('ু' | 'ূ') => {
            out.push(SYLOTI_U);
        }
        Some('ে') => {
            out.push(SYLOTI_E);
        }
        Some('ৈ') => {
            out.push(SYLOTI_O);
            out.push(SYLOTI_I);
        }
        Some('ো') => {
            out.push(SYLOTI_O);
        }
        Some('ৌ') => {
            out.push(SYLOTI_O);
            out.push(SYLOTI_U);
        }
        Some('ৃ') => {
            out.push(SYLOTI_RO);
            out.push(SYLOTI_SIGN_I);
        }
        Some(_) | None => {
            out.push(SYLOTI_E);
        }
    }
}

/// Converts NFC-normalized Bengali text into Syloti Nagri Unicode (`U+A800..=U+A82C`),
/// preserving spaces, punctuation, digits, and non-Bengali tokens verbatim.
///
/// Key orthographic mappings:
/// - `ক্ষ` -> `ꠈ` (word-initial) or `ꠇ꠆ꠇ` (medial/final)
/// - `জ্ঞ` -> `ꠉ꠆ꠉ`
/// - `ড়` / `ঢ়` -> `ꠠ` (`U+A820`)
/// - `য়` + vowel matra -> independent Syloti vowel (`নিয়ে` -> `ꠘꠤꠄ`, `আয়` -> `ꠀꠄ`)
/// - `ঐ`/`ৈ` -> `ꠅꠁ`/`ꠂ` (`U+A802` Dvisvara), `ঔ`/`ৌ` -> `ꠅꠃ`/`ꠧꠃ`
/// - `ৎ` -> `ꠔ꠬` (`U+A82C` Alternate Hasanta)
/// - Bengali Hasanta (`U+09CD`) -> `꠆` (`U+A806`) between consonants, `꠬` (`U+A82C`) word-finally
/// - `শ`/`ষ`/`স` -> `ꠡ`, `ন`/`ণ`/`ঞ` -> `ꠘ`, `ঙ`/`ং` -> `ꠋ`, `ই`/`ঈ` -> `ꠁ`, `উ`/`ঊ` -> `ꠃ`
pub fn bengali_to_syloti(input: &str) -> String {
    let folded = fold_bengali_key(input);
    let chars: Vec<char> = folded.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    let mut at_word_start = true;
    let mut prev_is_syl_cons = false;

    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();
        let next2 = chars.get(i + 2).copied();

        // Preserve non-Bengali characters cleanly (spaces, ASCII, Syloti, digits `০-৯`, `।`).
        if matches!(ch, '\u{09E6}'..='\u{09EF}' | '।' | '॥' | '৳') {
            out.push(ch);
            at_word_start = !ch.is_alphanumeric();
            prev_is_syl_cons = false;
            i += 1;
            continue;
        }
        if !matches!(ch, '\u{0980}'..='\u{09FF}' | '\u{200C}' | '\u{200D}') {
            out.push(ch);
            at_word_start = ch.is_whitespace() || ch.is_ascii_punctuation();
            prev_is_syl_cons = false;
            i += 1;
            continue;
        }

        // Strip stray joiners and Bengali-only diacritics absent in Syloti Nagri.
        if matches!(ch, '\u{200C}' | '\u{200D}' | 'ঁ' | 'ঃ' | '\u{09BC}') {
            i += 1;
            continue;
        }

        // র‍্য (`র` + ZWJ + `্` + `য`) -> `ꠞ꠆ꠎ`.
        if ch == 'র'
            && next == Some('\u{200D}')
            && next2 == Some('\u{09CD}')
            && chars.get(i + 3) == Some(&'য')
        {
            out.push(SYLOTI_RO);
            out.push(SYLOTI_HASANTA);
            out.push(SYLOTI_JO);
            i += 4;
            at_word_start = false;
            prev_is_syl_cons = true;
            continue;
        }

        // ক্ষ (`ক্‌ষ`) -> `ꠈ` (word-initial) or `ꠇ꠆ꠇ` (medial/final).
        if ch == 'ক' && next == Some('\u{09CD}') && next2 == Some('ষ') {
            if at_word_start {
                out.push(SYLOTI_KHO);
            } else {
                out.push(SYLOTI_KO);
                out.push(SYLOTI_HASANTA);
                out.push(SYLOTI_KO);
            }
            i += 3;
            at_word_start = false;
            prev_is_syl_cons = true;
            continue;
        }

        // জ্ঞ (`জ্‌ঞ`) -> `ꠉ꠆ꠉ`.
        if ch == 'জ' && next == Some('\u{09CD}') && next2 == Some('ঞ') {
            out.push(SYLOTI_GO);
            out.push(SYLOTI_HASANTA);
            out.push(SYLOTI_GO);
            i += 3;
            at_word_start = false;
            prev_is_syl_cons = true;
            continue;
        }

        // Nukta letters: `ড়`/`ঢ়` -> `ꠠ`, `য়` -> independent vowel / glide (never invalid V+matra).
        if matches!(ch, 'ড' | 'ঢ') && next == Some('\u{09BC}') {
            out.push(SYLOTI_RRO);
            i += 2;
            at_word_start = false;
            prev_is_syl_cons = true;
            continue;
        }
        if ch == 'য' && next == Some('\u{09BC}') {
            let opt_matra = next2.filter(|&c| is_bn_matra(c));
            push_ya_nukta_with_optional_matra(&mut out, opt_matra);
            i += if opt_matra.is_some() { 3 } else { 2 };
            at_word_start = false;
            prev_is_syl_cons = false;
            continue;
        }

        // Independent vowels.
        match ch {
            'অ' | 'ও' => {
                out.push(SYLOTI_O);
                at_word_start = false;
                prev_is_syl_cons = false;
                i += 1;
                continue;
            }
            'আ' => {
                out.push(SYLOTI_A);
                at_word_start = false;
                prev_is_syl_cons = false;
                i += 1;
                continue;
            }
            'ই' | 'ঈ' => {
                out.push(SYLOTI_I);
                at_word_start = false;
                prev_is_syl_cons = false;
                i += 1;
                continue;
            }
            'উ' | 'ঊ' => {
                out.push(SYLOTI_U);
                at_word_start = false;
                prev_is_syl_cons = false;
                i += 1;
                continue;
            }
            'এ' => {
                out.push(SYLOTI_E);
                at_word_start = false;
                prev_is_syl_cons = false;
                i += 1;
                continue;
            }
            'ঐ' => {
                out.push(SYLOTI_O);
                out.push(SYLOTI_I);
                at_word_start = false;
                prev_is_syl_cons = false;
                i += 1;
                continue;
            }
            'ঔ' => {
                out.push(SYLOTI_O);
                out.push(SYLOTI_U);
                at_word_start = false;
                prev_is_syl_cons = false;
                i += 1;
                continue;
            }
            'ঋ' => {
                out.push(SYLOTI_RO);
                out.push(SYLOTI_SIGN_I);
                at_word_start = false;
                prev_is_syl_cons = false;
                i += 1;
                continue;
            }
            'ং' => {
                out.push(SYLOTI_ANUSVARA);
                at_word_start = false;
                prev_is_syl_cons = false;
                i += 1;
                continue;
            }
            'ৎ' => {
                out.push(SYLOTI_TO);
                out.push(SYLOTI_ALT_HASANTA);
                at_word_start = false;
                prev_is_syl_cons = false;
                i += 1;
                continue;
            }
            '\u{09CD}' => {
                // Joining virama between consonants (`U+A806`), non-joining pure killer word-finally (`U+A82C`).
                if prev_is_syl_cons {
                    if next.is_some_and(is_bn_consonant) {
                        out.push(SYLOTI_HASANTA);
                    } else {
                        out.push(SYLOTI_ALT_HASANTA);
                    }
                }
                at_word_start = false;
                prev_is_syl_cons = false;
                i += 1;
                continue;
            }
            _ => {}
        }

        // Dependent vowel signs (matras) — emit independent vowel if orphaned after non-consonant.
        if is_bn_matra(ch) {
            match ch {
                'া' => out.push(if prev_is_syl_cons {
                    SYLOTI_SIGN_A
                } else {
                    SYLOTI_A
                }),
                'ি' | 'ী' => out.push(if prev_is_syl_cons {
                    SYLOTI_SIGN_I
                } else {
                    SYLOTI_I
                }),
                'ু' | 'ূ' => out.push(if prev_is_syl_cons {
                    SYLOTI_SIGN_U
                } else {
                    SYLOTI_U
                }),
                'ে' => out.push(if prev_is_syl_cons {
                    SYLOTI_SIGN_E
                } else {
                    SYLOTI_E
                }),
                'ৈ' => {
                    if prev_is_syl_cons {
                        out.push(SYLOTI_DVISVARA);
                    } else {
                        out.push(SYLOTI_O);
                        out.push(SYLOTI_I);
                    }
                }
                'ো' => out.push(if prev_is_syl_cons {
                    SYLOTI_SIGN_OO
                } else {
                    SYLOTI_O
                }),
                'ৌ' => {
                    if prev_is_syl_cons {
                        out.push(SYLOTI_SIGN_OO);
                        out.push(SYLOTI_U);
                    } else {
                        out.push(SYLOTI_O);
                        out.push(SYLOTI_U);
                    }
                }
                'ৃ' => {
                    if prev_is_syl_cons {
                        out.push(SYLOTI_HASANTA);
                    }
                    out.push(SYLOTI_RO);
                    out.push(SYLOTI_SIGN_I);
                }
                _ => {}
            }
            at_word_start = false;
            prev_is_syl_cons = false;
            i += 1;
            continue;
        }

        // Standard Bengali consonants -> Syloti Nagri consonants.
        if let Some(syl) = map_bn_consonant(ch) {
            out.push(syl);
            at_word_start = false;
            prev_is_syl_cons = is_syloti_consonant(syl);
            i += 1;
            continue;
        }

        i += 1;
    }

    out.nfc().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_bengali_core_words_and_special_rules_to_syloti() {
        assert_eq!(bengali_to_syloti("আমার"), "ꠀꠝꠣꠞ");
        assert_eq!(bengali_to_syloti("বাংলা"), "ꠛꠣꠋꠟꠣ");
        assert_eq!(bengali_to_syloti("সোনার"), "ꠡꠧꠘꠣꠞ");
        assert_eq!(bengali_to_syloti("কৈ"), "ꠇꠂ");
        assert_eq!(bengali_to_syloti("বৈশাখ"), "ꠛꠂꠡꠣꠈ");
        assert_eq!(bengali_to_syloti("ক্ষমা"), "ꠈꠝꠣ");
        assert_eq!(bengali_to_syloti("শিক্ষা"), "ꠡꠤꠇ꠆ꠇꠣ");
        assert_eq!(bengali_to_syloti("বিজ্ঞান"), "ꠛꠤꠉ꠆ꠉꠣꠘ");
        assert_eq!(bengali_to_syloti("হঠাৎ"), "ꠢꠑꠣꠔ꠬");
        assert_eq!(bengali_to_syloti("বাড়ি"), "ꠛꠣꠠꠤ");
        assert_eq!(bengali_to_syloti("নিয়ে"), "ꠘꠤꠄ");
        assert_eq!(bengali_to_syloti("সকাল ২০২৬"), "ꠡꠇꠣꠟ ২০২৬");
        assert!(is_valid_syloti_word("ꠍꠤꠟꠐꠤ"));
        assert!(is_valid_syloti_word("ꠢꠑꠣꠔ꠬"));
        assert!(!is_valid_syloti_word("꠆ꠇ"));
        assert!(!is_valid_syloti_word("ꠇ꠆"));
        assert!(!is_valid_syloti_word("বাংলা"));
    }
}
