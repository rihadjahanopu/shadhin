//! Avro-aligned Sylheti Phonetic (`ꠍꠤꠟꠐꠤ ꠘꠣꠉꠞꠤ`, Unicode `U+A800..=U+A82C`)
//! transliteration engine, conjunct generator, and bounded FST candidate ranker.
//!
//! Enforces strict `#![deny(unsafe_code)]`, zero `.unwrap()`/`.expect()`, and bounded
//! `Levenshtein::new_with_limit` fuzzy queries (`<= 32` UTF-8 bytes, `<= 10_000` states).

pub mod conjuncts;
pub mod convert;

pub use conjuncts::{search_syloti_conjuncts, SylotiConjunctEntry, SYLOTI_CONJUNCT_CATALOG};
pub use convert::{
    bengali_to_syloti, contains_syloti_nagri, is_syloti_char, is_syloti_combining_mark,
    is_syloti_consonant, is_valid_syloti_word, SYLOTI_A, SYLOTI_ALT_HASANTA, SYLOTI_ANUSVARA,
    SYLOTI_BHO, SYLOTI_BO, SYLOTI_CHO, SYLOTI_CO, SYLOTI_DDHO, SYLOTI_DDO, SYLOTI_DHO, SYLOTI_DO,
    SYLOTI_DVISVARA, SYLOTI_E, SYLOTI_GHO, SYLOTI_GO, SYLOTI_HASANTA, SYLOTI_HO, SYLOTI_I,
    SYLOTI_JHO, SYLOTI_JO, SYLOTI_KHO, SYLOTI_KO, SYLOTI_LO, SYLOTI_MO, SYLOTI_NO, SYLOTI_O,
    SYLOTI_PHO, SYLOTI_PO, SYLOTI_RO, SYLOTI_RRO, SYLOTI_SIGN_A, SYLOTI_SIGN_E, SYLOTI_SIGN_I,
    SYLOTI_SIGN_OO, SYLOTI_SIGN_U, SYLOTI_SO, SYLOTI_THO, SYLOTI_TO, SYLOTI_TTHO, SYLOTI_TTO,
    SYLOTI_U,
};

use std::collections::{HashMap, HashSet};

use unicode_normalization::UnicodeNormalization;

use crate::config::PhoneticOptions;
use crate::dict::Dict;
use crate::phonetic::{classify_codemix, CandidateSource, CodeMixKind, ScoredCandidate};
use crate::smart_cache::SmartCache;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PrevState {
    WordStart,
    AfterConsonant,
    AfterExplicitHasanta,
    AfterInherentO,
    AfterVowel,
    Other,
}

#[derive(Debug, Clone, Copy)]
enum SylAction {
    Vowel { independent: char, matra: char },
    DiphthongOI,
    DiphthongOU,
    InherentO,
    Consonant(char),
    Cluster(&'static str),
    Sign(&'static str),
    ContextualNg,
    ContextualY,
    ContextualW,
    ForcedJophola,
    Reph,
    Hasanta,
    AltHasanta,
    Punct(&'static str),
}

struct SylRule {
    pattern: &'static str,
    action: SylAction,
}

/// Ordered strictly longest-prefix-first for deterministic O(rules) matching.
/// Follows Avro Phonetic muscle memory mapped cleanly onto Syloti Nagri (`U+A800..=U+A82C`).
static SYLOTI_RULES: &[SylRule] = &[
    // 5-char & 4-char
    SylRule {
        pattern: "chchh",
        action: SylAction::Cluster("ꠌ꠆ꠍ"),
    },
    SylRule {
        pattern: "chch",
        action: SylAction::Cluster("ꠌ꠆ꠌ"),
    },
    // 3-char
    SylRule {
        pattern: "kkh",
        action: SylAction::Cluster("ꠇ꠆ꠇ"),
    },
    SylRule {
        pattern: "jNG",
        action: SylAction::Cluster("ꠉ꠆ꠉ"),
    },
    SylRule {
        pattern: "rri",
        action: SylAction::Cluster("ꠞꠤ"),
    },
    SylRule {
        pattern: "shh",
        action: SylAction::Consonant(SYLOTI_SO),
    },
    SylRule {
        pattern: "Chh",
        action: SylAction::Consonant(SYLOTI_CHO),
    },
    SylRule {
        pattern: "chh",
        action: SylAction::Consonant(SYLOTI_CHO),
    },
    SylRule {
        pattern: "TTh",
        action: SylAction::Consonant(SYLOTI_TTHO),
    },
    SylRule {
        pattern: "DDh",
        action: SylAction::Consonant(SYLOTI_DDHO),
    },
    SylRule {
        pattern: "tth",
        action: SylAction::Consonant(SYLOTI_THO),
    },
    SylRule {
        pattern: "ddh",
        action: SylAction::Cluster("ꠖ꠆ꠗ"),
    },
    SylRule {
        pattern: "...",
        action: SylAction::Punct("…"),
    },
    SylRule {
        pattern: "t``",
        action: SylAction::Cluster("ꠔ꠬"),
    },
    SylRule {
        pattern: "ngg",
        action: SylAction::Cluster("ꠋꠉ"),
    },
    SylRule {
        pattern: "ngk",
        action: SylAction::Cluster("ꠋꠇ"),
    },
    // 2-char digraphs & Avro signs
    SylRule {
        pattern: "aa",
        action: SylAction::Vowel {
            independent: SYLOTI_A,
            matra: SYLOTI_SIGN_A,
        },
    },
    SylRule {
        pattern: "ee",
        action: SylAction::Vowel {
            independent: SYLOTI_I,
            matra: SYLOTI_SIGN_I,
        },
    },
    SylRule {
        pattern: "ii",
        action: SylAction::Vowel {
            independent: SYLOTI_I,
            matra: SYLOTI_SIGN_I,
        },
    },
    SylRule {
        pattern: "oo",
        action: SylAction::Vowel {
            independent: SYLOTI_U,
            matra: SYLOTI_SIGN_U,
        },
    },
    SylRule {
        pattern: "uu",
        action: SylAction::Vowel {
            independent: SYLOTI_U,
            matra: SYLOTI_SIGN_U,
        },
    },
    SylRule {
        pattern: "OI",
        action: SylAction::DiphthongOI,
    },
    SylRule {
        pattern: "oi",
        action: SylAction::DiphthongOI,
    },
    SylRule {
        pattern: "OU",
        action: SylAction::DiphthongOU,
    },
    SylRule {
        pattern: "ou",
        action: SylAction::DiphthongOU,
    },
    SylRule {
        pattern: "kh",
        action: SylAction::Consonant(SYLOTI_KHO),
    },
    SylRule {
        pattern: "gh",
        action: SylAction::Consonant(SYLOTI_GHO),
    },
    SylRule {
        pattern: "ch",
        action: SylAction::Consonant(SYLOTI_CO),
    },
    SylRule {
        pattern: "jh",
        action: SylAction::Consonant(SYLOTI_JHO),
    },
    SylRule {
        pattern: "Th",
        action: SylAction::Consonant(SYLOTI_TTHO),
    },
    SylRule {
        pattern: "Dh",
        action: SylAction::Consonant(SYLOTI_DDHO),
    },
    SylRule {
        pattern: "th",
        action: SylAction::Consonant(SYLOTI_THO),
    },
    SylRule {
        pattern: "dh",
        action: SylAction::Consonant(SYLOTI_DHO),
    },
    SylRule {
        pattern: "ph",
        action: SylAction::Consonant(SYLOTI_PHO),
    },
    SylRule {
        pattern: "bh",
        action: SylAction::Consonant(SYLOTI_BHO),
    },
    SylRule {
        pattern: "sh",
        action: SylAction::Consonant(SYLOTI_SO),
    },
    SylRule {
        pattern: "Sh",
        action: SylAction::Consonant(SYLOTI_SO),
    },
    SylRule {
        pattern: "Rh",
        action: SylAction::Consonant(SYLOTI_RRO),
    },
    SylRule {
        pattern: "ng",
        action: SylAction::ContextualNg,
    },
    SylRule {
        pattern: "Ng",
        action: SylAction::Sign("ꠋ"),
    },
    SylRule {
        pattern: "NG",
        action: SylAction::Sign("ꠋ"),
    },
    SylRule {
        pattern: "rr",
        action: SylAction::Reph,
    },
    SylRule {
        pattern: ",,",
        action: SylAction::Hasanta,
    },
    SylRule {
        pattern: ".`",
        action: SylAction::Punct("."),
    },
    SylRule {
        pattern: "||",
        action: SylAction::Punct("꠩"),
    },
    // 1-char vowels
    SylRule {
        pattern: "a",
        action: SylAction::Vowel {
            independent: SYLOTI_A,
            matra: SYLOTI_SIGN_A,
        },
    },
    SylRule {
        pattern: "A",
        action: SylAction::Vowel {
            independent: SYLOTI_A,
            matra: SYLOTI_SIGN_A,
        },
    },
    SylRule {
        pattern: "i",
        action: SylAction::Vowel {
            independent: SYLOTI_I,
            matra: SYLOTI_SIGN_I,
        },
    },
    SylRule {
        pattern: "I",
        action: SylAction::Vowel {
            independent: SYLOTI_I,
            matra: SYLOTI_SIGN_I,
        },
    },
    SylRule {
        pattern: "u",
        action: SylAction::Vowel {
            independent: SYLOTI_U,
            matra: SYLOTI_SIGN_U,
        },
    },
    SylRule {
        pattern: "U",
        action: SylAction::Vowel {
            independent: SYLOTI_U,
            matra: SYLOTI_SIGN_U,
        },
    },
    SylRule {
        pattern: "e",
        action: SylAction::Vowel {
            independent: SYLOTI_E,
            matra: SYLOTI_SIGN_E,
        },
    },
    SylRule {
        pattern: "E",
        action: SylAction::Vowel {
            independent: SYLOTI_E,
            matra: SYLOTI_SIGN_E,
        },
    },
    SylRule {
        pattern: "o",
        action: SylAction::InherentO,
    },
    SylRule {
        pattern: "O",
        action: SylAction::Vowel {
            independent: SYLOTI_O,
            matra: SYLOTI_SIGN_OO,
        },
    },
    // 1-char consonants
    SylRule {
        pattern: "k",
        action: SylAction::Consonant(SYLOTI_KO),
    },
    SylRule {
        pattern: "K",
        action: SylAction::Consonant(SYLOTI_KHO),
    },
    SylRule {
        pattern: "q",
        action: SylAction::Consonant(SYLOTI_KO),
    },
    SylRule {
        pattern: "Q",
        action: SylAction::Consonant(SYLOTI_KHO),
    },
    SylRule {
        pattern: "g",
        action: SylAction::Consonant(SYLOTI_GO),
    },
    SylRule {
        pattern: "G",
        action: SylAction::Consonant(SYLOTI_GHO),
    },
    SylRule {
        pattern: "c",
        action: SylAction::Consonant(SYLOTI_CO),
    },
    SylRule {
        pattern: "C",
        action: SylAction::Consonant(SYLOTI_CHO),
    },
    SylRule {
        pattern: "j",
        action: SylAction::Consonant(SYLOTI_JO),
    },
    SylRule {
        pattern: "J",
        action: SylAction::Consonant(SYLOTI_JHO),
    },
    SylRule {
        pattern: "z",
        action: SylAction::Consonant(SYLOTI_JO),
    },
    SylRule {
        pattern: "Z",
        action: SylAction::ForcedJophola,
    },
    SylRule {
        pattern: "T",
        action: SylAction::Consonant(SYLOTI_TTO),
    },
    SylRule {
        pattern: "D",
        action: SylAction::Consonant(SYLOTI_DDO),
    },
    SylRule {
        pattern: "t",
        action: SylAction::Consonant(SYLOTI_TO),
    },
    SylRule {
        pattern: "d",
        action: SylAction::Consonant(SYLOTI_DO),
    },
    SylRule {
        pattern: "n",
        action: SylAction::Consonant(SYLOTI_NO),
    },
    SylRule {
        pattern: "N",
        action: SylAction::Consonant(SYLOTI_NO),
    },
    SylRule {
        pattern: "p",
        action: SylAction::Consonant(SYLOTI_PO),
    },
    SylRule {
        pattern: "P",
        action: SylAction::Consonant(SYLOTI_PHO),
    },
    SylRule {
        pattern: "f",
        action: SylAction::Consonant(SYLOTI_PHO),
    },
    SylRule {
        pattern: "F",
        action: SylAction::Consonant(SYLOTI_PHO),
    },
    SylRule {
        pattern: "b",
        action: SylAction::Consonant(SYLOTI_BO),
    },
    SylRule {
        pattern: "B",
        action: SylAction::Consonant(SYLOTI_BHO),
    },
    SylRule {
        pattern: "v",
        action: SylAction::Consonant(SYLOTI_BHO),
    },
    SylRule {
        pattern: "V",
        action: SylAction::Consonant(SYLOTI_BHO),
    },
    SylRule {
        pattern: "m",
        action: SylAction::Consonant(SYLOTI_MO),
    },
    SylRule {
        pattern: "M",
        action: SylAction::Consonant(SYLOTI_MO),
    },
    SylRule {
        pattern: "r",
        action: SylAction::Consonant(SYLOTI_RO),
    },
    SylRule {
        pattern: "R",
        action: SylAction::Consonant(SYLOTI_RRO),
    },
    SylRule {
        pattern: "l",
        action: SylAction::Consonant(SYLOTI_LO),
    },
    SylRule {
        pattern: "L",
        action: SylAction::Consonant(SYLOTI_LO),
    },
    SylRule {
        pattern: "s",
        action: SylAction::Consonant(SYLOTI_SO),
    },
    SylRule {
        pattern: "S",
        action: SylAction::Consonant(SYLOTI_SO),
    },
    SylRule {
        pattern: "h",
        action: SylAction::Consonant(SYLOTI_HO),
    },
    SylRule {
        pattern: "H",
        action: SylAction::Consonant(SYLOTI_HO),
    },
    SylRule {
        pattern: "w",
        action: SylAction::ContextualW,
    },
    SylRule {
        pattern: "W",
        action: SylAction::ContextualW,
    },
    SylRule {
        pattern: "y",
        action: SylAction::ContextualY,
    },
    SylRule {
        pattern: "Y",
        action: SylAction::ContextualY,
    },
    SylRule {
        pattern: "x",
        action: SylAction::Cluster("ꠇ꠆ꠡ"),
    },
    SylRule {
        pattern: "X",
        action: SylAction::Cluster("ꠇ꠆ꠡ"),
    },
    // Explicit killer / punctuation / Bengali digits (Unicode standard for Syloti Nagri)
    SylRule {
        pattern: "`",
        action: SylAction::AltHasanta,
    },
    SylRule {
        pattern: ".",
        action: SylAction::Punct("।"),
    },
    SylRule {
        pattern: "|",
        action: SylAction::Punct("꠨"),
    },
    SylRule {
        pattern: "$",
        action: SylAction::Punct("৳"),
    },
    SylRule {
        pattern: "0",
        action: SylAction::Punct("০"),
    },
    SylRule {
        pattern: "1",
        action: SylAction::Punct("১"),
    },
    SylRule {
        pattern: "2",
        action: SylAction::Punct("২"),
    },
    SylRule {
        pattern: "3",
        action: SylAction::Punct("৩"),
    },
    SylRule {
        pattern: "4",
        action: SylAction::Punct("৪"),
    },
    SylRule {
        pattern: "5",
        action: SylAction::Punct("৫"),
    },
    SylRule {
        pattern: "6",
        action: SylAction::Punct("৬"),
    },
    SylRule {
        pattern: "7",
        action: SylAction::Punct("৭"),
    },
    SylRule {
        pattern: "8",
        action: SylAction::Punct("৮"),
    },
    SylRule {
        pattern: "9",
        action: SylAction::Punct("৯"),
    },
];

/// Common Indic Number Forms (`U+A830..=U+A839`) exposed as non-forcing `#2+` suggestions
/// when users type fractions (never hijacking plain math at `#1`).
const INDIC_FRACTION_HINTS: &[(&str, &str)] = &[
    ("1/4", "꠰"),
    ("1/2", "꠱"),
    ("3/4", "꠲"),
    ("1/16", "꠳"),
    ("1/8", "꠴"),
    ("3/16", "꠵"),
];

fn is_ascii_vowel(b: u8) -> bool {
    matches!(
        b,
        b'a' | b'e' | b'i' | b'o' | b'u' | b'A' | b'E' | b'I' | b'O' | b'U'
    )
}

fn match_syloti_rule(slice: &str) -> Option<(&'static SylRule, usize)> {
    for rule in SYLOTI_RULES {
        if slice.starts_with(rule.pattern) {
            // Treat `rr` as Reph only before a consonant; before a vowel let `r` + `r` run.
            if matches!(rule.action, SylAction::Reph)
                && slice.as_bytes().get(2).is_some_and(|&b| is_ascii_vowel(b))
            {
                continue;
            }
            return Some((rule, rule.pattern.len()));
        }
    }
    None
}

/// Avro-aligned Sylheti Phonetic transliterator and bounded FST candidate ranker.
#[derive(Debug, Default, Clone, Copy)]
pub struct SylotiTransliterator;

impl SylotiTransliterator {
    /// Transliterates ASCII Roman input into NFC Syloti Nagri (`U+A800..=U+A82C`).
    pub fn transliterate(&self, input: &str) -> String {
        self.transliterate_with_options(input, PhoneticOptions::default())
    }

    /// Transliterates ASCII Roman input honoring `auto_vowel_forming` and `pipe_to_dot`.
    pub fn transliterate_with_options(&self, input: &str, opts: PhoneticOptions) -> String {
        let mut out = String::with_capacity(input.len() * 3);
        let mut pos = 0usize;
        let mut prev = PrevState::WordStart;

        while pos < input.len() {
            let rest = &input[pos..];
            if opts.pipe_to_dot && rest.starts_with('|') && !rest.starts_with("||") {
                out.push('.');
                prev = PrevState::WordStart;
                pos += 1;
                continue;
            }

            let Some((rule, consumed)) = match_syloti_rule(rest) else {
                if let Some(ch) = rest.chars().next() {
                    out.push(ch);
                    prev = if ch.is_whitespace() || ch.is_ascii_punctuation() {
                        PrevState::WordStart
                    } else {
                        PrevState::Other
                    };
                    pos += ch.len_utf8();
                } else {
                    break;
                }
                continue;
            };

            match rule.action {
                SylAction::Vowel { independent, matra } => {
                    if prev == PrevState::AfterConsonant {
                        out.push(matra);
                    } else {
                        out.push(independent);
                    }
                    prev = PrevState::AfterVowel;
                }
                SylAction::DiphthongOI => {
                    if prev == PrevState::AfterConsonant {
                        out.push(SYLOTI_DVISVARA);
                    } else {
                        out.push(SYLOTI_O);
                        out.push(SYLOTI_I);
                    }
                    prev = PrevState::AfterVowel;
                }
                SylAction::DiphthongOU => {
                    if prev == PrevState::AfterConsonant {
                        out.push(SYLOTI_SIGN_OO);
                        out.push(SYLOTI_U);
                    } else {
                        out.push(SYLOTI_O);
                        out.push(SYLOTI_U);
                    }
                    prev = PrevState::AfterVowel;
                }
                SylAction::InherentO => {
                    if prev == PrevState::AfterConsonant && opts.auto_vowel_forming {
                        prev = PrevState::AfterInherentO;
                    } else {
                        out.push(SYLOTI_O);
                        prev = PrevState::AfterVowel;
                    }
                }
                SylAction::Consonant(ch) => {
                    if prev == PrevState::AfterConsonant {
                        out.push(SYLOTI_HASANTA);
                    }
                    out.push(ch);
                    prev = PrevState::AfterConsonant;
                }
                SylAction::Cluster(seq) => {
                    let starts_with_cons = seq.chars().next().is_some_and(is_syloti_consonant);
                    if prev == PrevState::AfterConsonant && starts_with_cons {
                        out.push(SYLOTI_HASANTA);
                    }
                    out.push_str(seq);
                    prev = match seq.chars().last() {
                        Some(last) if is_syloti_consonant(last) => PrevState::AfterConsonant,
                        Some(SYLOTI_SIGN_I) | Some(SYLOTI_SIGN_A) | Some(SYLOTI_SIGN_U)
                        | Some(SYLOTI_SIGN_E) | Some(SYLOTI_SIGN_OO) => PrevState::AfterVowel,
                        _ => PrevState::Other,
                    };
                }
                SylAction::Sign(sig) => {
                    out.push_str(sig);
                    prev = PrevState::Other;
                }
                SylAction::ContextualNg => {
                    out.push(SYLOTI_ANUSVARA);
                    prev = PrevState::Other;
                }
                SylAction::ContextualW => {
                    if prev == PrevState::AfterConsonant {
                        out.push(SYLOTI_HASANTA);
                        out.push(SYLOTI_BO);
                        prev = PrevState::AfterConsonant;
                    } else if prev == PrevState::WordStart {
                        out.push(SYLOTI_O);
                        prev = PrevState::AfterVowel;
                    } else {
                        out.push(SYLOTI_BO);
                        prev = PrevState::AfterConsonant;
                    }
                }
                SylAction::ContextualY => {
                    if prev == PrevState::WordStart {
                        out.push(SYLOTI_JO);
                        prev = PrevState::AfterConsonant;
                    } else if prev == PrevState::AfterConsonant {
                        out.push(SYLOTI_HASANTA);
                        out.push(SYLOTI_JO);
                        prev = PrevState::AfterConsonant;
                    } else {
                        out.push(SYLOTI_E);
                        prev = PrevState::AfterVowel;
                    }
                }
                SylAction::ForcedJophola => {
                    if prev == PrevState::AfterConsonant {
                        out.push(SYLOTI_HASANTA);
                    }
                    out.push(SYLOTI_JO);
                    prev = PrevState::AfterConsonant;
                }
                SylAction::Reph => {
                    if prev == PrevState::AfterConsonant {
                        out.push(SYLOTI_HASANTA);
                    }
                    out.push(SYLOTI_RO);
                    out.push(SYLOTI_HASANTA);
                    prev = PrevState::AfterExplicitHasanta;
                }
                SylAction::Hasanta => {
                    if !out.ends_with(SYLOTI_HASANTA) && !out.is_empty() {
                        out.push(SYLOTI_HASANTA);
                    }
                    prev = PrevState::AfterExplicitHasanta;
                }
                SylAction::AltHasanta => {
                    if prev == PrevState::AfterConsonant {
                        out.push(SYLOTI_ALT_HASANTA);
                        prev = PrevState::Other;
                    } else {
                        // Acts as vowel-break if placed after a vowel or sign.
                        prev = PrevState::Other;
                    }
                }
                SylAction::Punct(p) => {
                    out.push_str(p);
                    prev = PrevState::WordStart;
                }
            }
            pos += consumed;
        }

        out.nfc().collect()
    }

    /// Generates ranked Syloti Nagri candidates honoring `Literal-First / Suggest Only`,
    /// live URL/email/acronym pass-through, `ꠡ <-> ꠍ` alternates, and bounded FST search.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn scored_candidates_with_context(
        &self,
        input: &str,
        dict: &Dict,
        user_dict: &HashMap<String, u64>,
        cache: Option<&mut SmartCache>,
        now_secs: u64,
        limit: usize,
        opts: PhoneticOptions,
    ) -> Vec<ScoredCandidate> {
        if input.is_empty() || limit == 0 {
            return Vec::new();
        }
        let primary = self.transliterate_with_options(input, opts);
        if !opts.dictionary_prediction {
            return vec![ScoredCandidate {
                word: primary,
                source: CandidateSource::ExactPrimary,
                edit_cost: 0.0,
                dict_freq: 0,
            }];
        }

        let mut out: Vec<ScoredCandidate> = Vec::with_capacity(limit * 2);
        let mut emitted: HashSet<String> = HashSet::with_capacity(limit * 2);

        let codemix = if opts.smart_english_passthrough {
            classify_codemix(input)
        } else {
            None
        };
        if codemix == Some(CodeMixKind::Primary) && emitted.insert(input.to_owned()) {
            out.push(ScoredCandidate {
                word: input.to_owned(),
                source: CandidateSource::CodeMixPrimary,
                edit_cost: 0.0,
                dict_freq: 0,
            });
        }

        let primary_freq = dict
            .exact_freq(&primary)
            .unwrap_or_else(|| user_dict.get(&primary).copied().unwrap_or(0));
        if emitted.insert(primary.clone()) {
            out.push(ScoredCandidate {
                word: primary.clone(),
                source: CandidateSource::ExactPrimary,
                edit_cost: 0.0,
                dict_freq: primary_freq,
            });
        }

        // Surface Indic Number Form hints at #2+ without hijacking plain fractions at #1.
        for &(raw_frac, glyph) in INDIC_FRACTION_HINTS {
            if input == raw_frac && emitted.insert(glyph.to_owned()) {
                out.push(ScoredCandidate {
                    word: glyph.to_owned(),
                    source: CandidateSource::BeamVariant,
                    edit_cost: 0.05,
                    dict_freq: 500,
                });
            }
        }

        // Low-cost Syloti phonetic variants (`ꠡ <-> ꠍ`, `o -> O`, `kkh -> ꠈ`, `꠆ <-> ꠬`).
        let variants = expand_syloti_variants(self, input, &primary, opts);
        for (variant, cost) in variants {
            let freq = dict
                .exact_freq(&variant)
                .unwrap_or_else(|| user_dict.get(&variant).copied().unwrap_or(0));
            if freq > 0 && emitted.insert(variant.clone()) {
                out.push(ScoredCandidate {
                    word: variant,
                    source: CandidateSource::BeamVariant,
                    edit_cost: cost,
                    dict_freq: freq,
                });
            }
        }

        if codemix == Some(CodeMixKind::Secondary) && emitted.insert(input.to_owned()) {
            out.push(ScoredCandidate {
                word: input.to_owned(),
                source: CandidateSource::CodeMixSecondary,
                edit_cost: 0.0,
                dict_freq: 0,
            });
        }

        // Prefix & bounded fuzzy completions from `syloti_seed.fst` (`<= 32` UTF-8 bytes,
        // edit distance `<= 2`, DFA state cap `<= 10_000` enforced inside `Dict::fuzzy_matches`).
        if primary.chars().count() >= 2 && codemix != Some(CodeMixKind::Primary) {
            if let Some(sc) = cache {
                for (w, _) in sc.prefix_matches(&primary, limit, now_secs) {
                    if is_valid_syloti_word(&w) && emitted.insert(w.clone()) {
                        let df = dict.exact_freq(&w).unwrap_or(0);
                        out.push(ScoredCandidate {
                            word: w,
                            source: CandidateSource::Prefix,
                            edit_cost: 0.35,
                            dict_freq: df,
                        });
                    }
                }
            }
            for dc in dict.prefix_matches(&primary, limit) {
                if emitted.insert(dc.word.clone()) {
                    out.push(ScoredCandidate {
                        word: dc.word,
                        source: CandidateSource::Prefix,
                        edit_cost: 0.4,
                        dict_freq: dc.frequency,
                    });
                }
            }
            if opts.fuzzy_max_distance > 0 && out.len() < limit {
                for dc in dict.fuzzy_matches(&primary, u32::from(opts.fuzzy_max_distance), limit) {
                    if emitted.insert(dc.word.clone()) {
                        out.push(ScoredCandidate {
                            word: dc.word,
                            source: CandidateSource::Fuzzy,
                            edit_cost: 0.75,
                            dict_freq: dc.frequency,
                        });
                    }
                }
            }
        }

        // Respect Literal-First mode (`character_mode_default == true`) strictly; in Smart
        // Dictionary mode, sort authentic dictionary matches ahead of raw unknown spellings.
        if !opts.character_mode_default {
            out.sort_by(|a, b| {
                let rank = |s: &ScoredCandidate| -> (u8, i64) {
                    match s.source {
                        CandidateSource::CodeMixPrimary => (0, 0),
                        CandidateSource::ExactPrimary if s.dict_freq > 0 => {
                            (1, -(s.dict_freq as i64))
                        }
                        CandidateSource::BeamVariant if s.dict_freq > 0 => {
                            (1, -(s.dict_freq as i64))
                        }
                        CandidateSource::ExactPrimary => (2, 0),
                        CandidateSource::CodeMixSecondary => (3, 0),
                        CandidateSource::Prefix => (4, -(s.dict_freq as i64)),
                        CandidateSource::Fuzzy => (5, -(s.dict_freq as i64)),
                        _ => (6, 0),
                    }
                };
                rank(a).cmp(&rank(b))
            });
        }
        out.truncate(limit);
        out
    }
}

fn expand_syloti_variants(
    tr: &SylotiTransliterator,
    input: &str,
    primary: &str,
    opts: PhoneticOptions,
) -> Vec<(String, f32)> {
    let mut out = Vec::with_capacity(8);
    let mut seen = HashSet::new();
    let mut push = |w: String, cost: f32| {
        if w != primary && !w.is_empty() && seen.insert(w.clone()) {
            out.push((w, cost));
        }
    };

    // Real-world Sylheti `s` (`ꠡ` <-> `ꠍ`) alternate (`sileT` -> `ꠍꠤꠟꠦꠐ`, `siloTi` -> `ꠍꠤꠟꠐꠤ`).
    if primary.contains(SYLOTI_SO) {
        push(primary.replace(SYLOTI_SO, "ꠍ"), 0.08);
        if let Some(idx) = primary.find(SYLOTI_SO) {
            let mut single = primary.to_owned();
            single.replace_range(idx..idx + SYLOTI_SO.len_utf8(), "ꠍ");
            push(single, 0.08);
        }
    }
    if primary.contains(SYLOTI_CHO) {
        push(primary.replace(SYLOTI_CHO, "ꠡ"), 0.12);
    }
    // `o` -> `O` (`ꠧ`) Avro habit parity (e.g. `koro` -> `ꠇꠞꠧ`, `balo` -> `ꠛꠣꠟꠧ`).
    if input.contains('o') {
        push(
            tr.transliterate_with_options(&input.replace('o', "O"), opts),
            0.15,
        );
        push(
            tr.transliterate_with_options(&input.replacen('o', "O", 1), opts),
            0.15,
        );
    }
    // `siloTi` / `sylhet` common `ꠇ꠆ꠇ` <-> `ꠈ` initial kkh alternate.
    if primary.starts_with("ꠇ꠆ꠇ") {
        push(primary.replacen("ꠇ꠆ꠇ", "ꠈ", 1), 0.10);
    }
    // `꠆` <-> `꠬` alternate hasanta & `ꠞ` <-> `ꠠ`.
    if primary.contains(SYLOTI_HASANTA) {
        push(primary.replace(SYLOTI_HASANTA, "꠬"), 0.18);
    }
    if primary.contains("ꠠ") {
        push(primary.replace("ꠠ", "ꠞ"), 0.18);
    }
    if primary.contains(SYLOTI_PO) {
        push(primary.replacen(SYLOTI_PO, "ꠚ", 1), 0.16);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transliterates_avro_aligned_sylheti_and_all_conjunct_catalog_entries() {
        let tr = SylotiTransliterator;
        assert_eq!(tr.transliterate("amar"), "ꠀꠝꠣꠞ");
        assert_eq!(tr.transliterate("bangla"), "ꠛꠣꠋꠟꠣ");
        assert_eq!(tr.transliterate("sOnar"), "ꠡꠧꠘꠣꠞ");
        assert_eq!(tr.transliterate("chiloTi"), "ꠌꠤꠟꠐꠤ");
        assert_eq!(tr.transliterate("chilOTi"), "ꠌꠤꠟꠧꠐꠤ");
        assert_eq!(tr.transliterate("chhiloTi"), "ꠍꠤꠟꠐꠤ");
        assert_eq!(tr.transliterate("kto"), "ꠇ꠆ꠔ");
        assert_eq!(tr.transliterate("koto"), "ꠇꠔ");
        assert_eq!(tr.transliterate("rlo"), "ꠞ꠆ꠟ");
        assert_eq!(tr.transliterate("k,,t"), "ꠇ꠆ꠔ");
        assert_eq!(tr.transliterate("t``"), "ꠔ꠬");
        assert_eq!(tr.transliterate("kOI"), "ꠇꠂ");
        assert_eq!(tr.transliterate("2026"), "২০২৬");
        assert_eq!(tr.transliterate("ami."), "ꠀꠝꠤ।");
        assert_eq!(tr.transliterate("ami..."), "ꠀꠝꠤ…");

        for entry in SYLOTI_CONJUNCT_CATALOG {
            let out = tr.transliterate(entry.roman);
            assert_eq!(
                out, entry.glyph,
                "conjunct catalog entry `{}` (`{}`) must round-trip cleanly",
                entry.roman, entry.meaning
            );
        }
        assert!(SYLOTI_CONJUNCT_CATALOG.len() >= 60);
    }

    #[test]
    fn literal_first_and_sibilant_alternates_behave_safely() {
        let tr = SylotiTransliterator;
        let dict = Dict::from_vec({
            let mut buf = Vec::new();
            buf.extend_from_slice(crate::dict::SYLOTI_FST_MAGIC);
            let mut map = fst::MapBuilder::memory();
            map.insert("ꠍꠤꠟꠐꠤ".as_bytes(), 500_000).expect("ins");
            buf.extend_from_slice(&map.into_inner().expect("inner"));
            buf
        })
        .expect("syl dict");
        let empty_user = HashMap::new();

        // Default Literal-First keeps raw `ꠡꠤꠟꠐꠤ` at #1 and surfaces `ꠍꠤꠟꠐꠤ` at #2+.
        let lit = tr.scored_candidates_with_context(
            "siloTi",
            &dict,
            &empty_user,
            None,
            0,
            5,
            PhoneticOptions::default(),
        );
        assert_eq!(lit.first().map(|c| c.word.as_str()), Some("ꠡꠤꠟꠐꠤ"));
        assert!(lit.iter().skip(1).any(|c| c.word == "ꠍꠤꠟꠐꠤ"));

        // Smart Dictionary mode promotes `ꠍꠤꠟꠐꠤ` to #1 cleanly.
        let smart_opts = PhoneticOptions {
            character_mode_default: false,
            ..PhoneticOptions::default()
        };
        let smart =
            tr.scored_candidates_with_context("siloTi", &dict, &empty_user, None, 0, 5, smart_opts);
        assert_eq!(smart.first().map(|c| c.word.as_str()), Some("ꠍꠤꠟꠐꠤ"));
    }
}
