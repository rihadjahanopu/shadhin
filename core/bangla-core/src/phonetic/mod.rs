mod beam;
mod codemix;
mod confusion;
pub mod guide;
mod shortcuts;
mod suffix;
mod typo;

pub use codemix::{classify_codemix, CodeMixKind};
pub use confusion::{
    normalize_voice_orthography, rescore_asr_sentence, rescore_asr_sentence_with_confidences,
    rescore_asr_word, rescore_asr_word_with_confidence, AsrSentenceRescore, AsrWordCorrection,
};
pub use guide::{
    CaseContrastEntry, ConsonantGroup, ConsonantKeyEntry, ContextRuleCard, MistakeTrickEntry,
    PracticeDrill, SpecialSignEntry, StarterWordEntry, VowelGuideEntry, CASE_CONTRASTS,
    CONSONANT_GROUPS, CONTEXT_RULES, MISTAKE_TRICKS, PRACTICE_DRILLS, SPECIAL_SIGNS, STARTER_WORDS,
    VOWEL_GUIDE,
};
pub use shortcuts::builtin_shortcuts;
pub use suffix::productive_suffixes;

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use unicode_normalization::UnicodeNormalization;

use crate::config::PhoneticOptions;
use crate::dict::Dict;
use crate::smart_cache::SmartCache;

const HASANTA: char = '\u{09CD}';

/// Origin metadata carried from transliteration/beam/typo stages into `predict.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CandidateSource {
    CodeMixPrimary,
    CodeMixSecondary,
    Shortcut,
    ExactPrimary,
    BeamVariant,
    Inflected,
    Prefix,
    RomanTypo,
    Fuzzy,
}

/// Rich candidate record carrying edit cost and FST frequency for blended ranking.
#[derive(Debug, Clone)]
pub(crate) struct ScoredCandidate {
    pub word: String,
    pub source: CandidateSource,
    pub edit_cost: f32,
    pub dict_freq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PrevState {
    WordStart,
    AfterConsonant(char),
    AfterReph,
    AfterExplicitHasanta,
    AfterInherentO,
    AfterVowel,
    Other,
}

#[derive(Debug, Clone, Copy)]
enum Action {
    Vowel { independent: char, kar: char },
    ForcedKar(char),
    ForcedEmpty,
    InherentO,
    Consonant(char),
    UnjoinedConsonant(char),
    Cluster(&'static str),
    Sign(&'static str),
    ContextualNg,
    ContextualY,
    ContextualW,
    ContextualAZ,
    ForcedJophola,
    Reph,
    Break,
    Punct(&'static str),
}

struct Rule {
    pattern: &'static str,
    action: Action,
}

// Ordered strictly from longest `pattern` to shortest so longest-prefix match is O(rules) deterministic.
// Follows the official `Bangla Typing with Avro Phonetic` (OmicronLab) specification.
static PHONETIC_RULES: &[Rule] = &[
    // 5-char
    Rule {
        pattern: "chchh",
        action: Action::Cluster("চ্ছ"),
    },
    Rule {
        pattern: "shchh",
        action: Action::Cluster("শ্ছ"),
    },
    // 4-char
    Rule {
        pattern: "rri`",
        action: Action::ForcedKar('ৃ'),
    },
    Rule {
        pattern: "shch",
        action: Action::Cluster("শ্ছ"),
    },
    Rule {
        pattern: "nchh",
        action: Action::Cluster("ঞ্ছ"),
    },
    // 3-char
    Rule {
        pattern: "OI`",
        action: Action::ForcedKar('ৈ'),
    },
    Rule {
        pattern: "OU`",
        action: Action::ForcedKar('ৌ'),
    },
    Rule {
        pattern: "ee`",
        action: Action::ForcedKar('ী'),
    },
    Rule {
        pattern: "oo`",
        action: Action::ForcedKar('ু'),
    },
    Rule {
        pattern: "t``",
        action: Action::Sign("ৎ"),
    },
    Rule {
        pattern: "cch",
        action: Action::Cluster("চ্ছ"),
    },
    Rule {
        pattern: "chh",
        action: Action::Consonant('ছ'),
    },
    Rule {
        pattern: "jjh",
        action: Action::Cluster("জ্ঝ"),
    },
    Rule {
        pattern: "jhh",
        action: Action::Cluster("জ্ঝ"),
    },
    Rule {
        pattern: "rri",
        action: Action::Vowel {
            independent: 'ঋ',
            kar: 'ৃ',
        },
    },
    Rule {
        pattern: "kSh",
        action: Action::Cluster("ক্ষ"),
    },
    Rule {
        pattern: "kkh",
        action: Action::Cluster("ক্ষ"),
    },
    Rule {
        pattern: "jNG",
        action: Action::Cluster("জ্ঞ"),
    },
    Rule {
        pattern: "nch",
        action: Action::Cluster("ঞ্ছ"),
    },
    Rule {
        pattern: "njh",
        action: Action::Cluster("ঞ্ঝ"),
    },
    Rule {
        pattern: "shc",
        action: Action::Cluster("শ্চ"),
    },
    Rule {
        pattern: "...",
        action: Action::Punct("…"),
    },
    // 2-char forced kars & escaped punctuation
    Rule {
        pattern: "o`",
        action: Action::ForcedEmpty,
    },
    Rule {
        pattern: "a`",
        action: Action::ForcedKar('া'),
    },
    Rule {
        pattern: "i`",
        action: Action::ForcedKar('ি'),
    },
    Rule {
        pattern: "I`",
        action: Action::ForcedKar('ী'),
    },
    Rule {
        pattern: "u`",
        action: Action::ForcedKar('ু'),
    },
    Rule {
        pattern: "U`",
        action: Action::ForcedKar('ূ'),
    },
    Rule {
        pattern: "e`",
        action: Action::ForcedKar('ে'),
    },
    Rule {
        pattern: "O`",
        action: Action::ForcedKar('ো'),
    },
    Rule {
        pattern: ".`",
        action: Action::Punct("."),
    },
    Rule {
        pattern: ":`",
        action: Action::Punct(":"),
    },
    Rule {
        pattern: ",,",
        action: Action::Sign("্"),
    },
    Rule {
        pattern: "..",
        action: Action::Punct("."),
    },
    // 2-char vowels, glides & conjuncts
    Rule {
        pattern: "OU",
        action: Action::Vowel {
            independent: 'ঔ',
            kar: 'ৌ',
        },
    },
    Rule {
        pattern: "OI",
        action: Action::Vowel {
            independent: 'ঐ',
            kar: 'ৈ',
        },
    },
    Rule {
        pattern: "ee",
        action: Action::Vowel {
            independent: 'ঈ',
            kar: 'ী',
        },
    },
    Rule {
        pattern: "oo",
        action: Action::Vowel {
            independent: 'উ',
            kar: 'ু',
        },
    },
    Rule {
        pattern: "aZ",
        action: Action::ContextualAZ,
    },
    Rule {
        pattern: "rr",
        action: Action::Reph,
    },
    Rule {
        pattern: "kh",
        action: Action::Consonant('খ'),
    },
    Rule {
        pattern: "gh",
        action: Action::Consonant('ঘ'),
    },
    Rule {
        pattern: "Ng",
        action: Action::Consonant('ঙ'),
    },
    Rule {
        pattern: "NG",
        action: Action::Consonant('ঞ'),
    },
    Rule {
        pattern: "ch",
        action: Action::Consonant('ছ'),
    },
    Rule {
        pattern: "jh",
        action: Action::Consonant('ঝ'),
    },
    Rule {
        pattern: "Th",
        action: Action::Consonant('ঠ'),
    },
    Rule {
        pattern: "Dh",
        action: Action::Consonant('ঢ'),
    },
    Rule {
        pattern: "th",
        action: Action::Consonant('থ'),
    },
    Rule {
        pattern: "dh",
        action: Action::Consonant('ধ'),
    },
    Rule {
        pattern: "ph",
        action: Action::Consonant('ফ'),
    },
    Rule {
        pattern: "bh",
        action: Action::Consonant('ভ'),
    },
    Rule {
        pattern: "sh",
        action: Action::Consonant('শ'),
    },
    Rule {
        pattern: "Sh",
        action: Action::Consonant('ষ'),
    },
    Rule {
        pattern: "Rh",
        action: Action::Consonant('\u{09DD}'),
    },
    Rule {
        pattern: "ng",
        action: Action::ContextualNg,
    },
    Rule {
        pattern: "kx",
        action: Action::Cluster("ক্ষ"),
    },
    Rule {
        pattern: "gg",
        action: Action::Cluster("জ্ঞ"),
    },
    Rule {
        pattern: "nk",
        action: Action::Cluster("ঙ্ক"),
    },
    Rule {
        pattern: "nc",
        action: Action::Cluster("ঞ্চ"),
    },
    Rule {
        pattern: "nj",
        action: Action::Cluster("ঞ্জ"),
    },
    Rule {
        pattern: "Nn",
        action: Action::Cluster("ণ্ণ"),
    },
    // 1-char vowels & controls
    Rule {
        pattern: "`",
        action: Action::Break,
    },
    Rule {
        pattern: "^",
        action: Action::Sign("ঁ"),
    },
    Rule {
        pattern: ":",
        action: Action::Sign("ঃ"),
    },
    Rule {
        pattern: ".",
        action: Action::Punct("।"),
    },
    Rule {
        pattern: "$",
        action: Action::Punct("৳"),
    },
    Rule {
        pattern: "o",
        action: Action::InherentO,
    },
    Rule {
        pattern: "O",
        action: Action::Vowel {
            independent: 'ও',
            kar: 'ো',
        },
    },
    Rule {
        pattern: "a",
        action: Action::Vowel {
            independent: 'আ',
            kar: 'া',
        },
    },
    Rule {
        pattern: "i",
        action: Action::Vowel {
            independent: 'ই',
            kar: 'ি',
        },
    },
    Rule {
        pattern: "I",
        action: Action::Vowel {
            independent: 'ঈ',
            kar: 'ী',
        },
    },
    Rule {
        pattern: "u",
        action: Action::Vowel {
            independent: 'উ',
            kar: 'ু',
        },
    },
    Rule {
        pattern: "U",
        action: Action::Vowel {
            independent: 'ঊ',
            kar: 'ূ',
        },
    },
    Rule {
        pattern: "e",
        action: Action::Vowel {
            independent: 'এ',
            kar: 'ে',
        },
    },
    // 1-char consonants
    Rule {
        pattern: "k",
        action: Action::Consonant('ক'),
    },
    Rule {
        pattern: "q",
        action: Action::Consonant('ক'),
    },
    Rule {
        pattern: "g",
        action: Action::Consonant('গ'),
    },
    Rule {
        pattern: "c",
        action: Action::Consonant('চ'),
    },
    Rule {
        pattern: "j",
        action: Action::Consonant('জ'),
    },
    Rule {
        pattern: "z",
        action: Action::Consonant('য'),
    },
    Rule {
        pattern: "T",
        action: Action::Consonant('ট'),
    },
    Rule {
        pattern: "D",
        action: Action::Consonant('ড'),
    },
    Rule {
        pattern: "N",
        action: Action::Consonant('ণ'),
    },
    Rule {
        pattern: "t",
        action: Action::Consonant('ত'),
    },
    Rule {
        pattern: "d",
        action: Action::Consonant('দ'),
    },
    Rule {
        pattern: "n",
        action: Action::Consonant('ন'),
    },
    Rule {
        pattern: "p",
        action: Action::Consonant('প'),
    },
    Rule {
        pattern: "f",
        action: Action::Consonant('ফ'),
    },
    Rule {
        pattern: "b",
        action: Action::Consonant('ব'),
    },
    Rule {
        pattern: "v",
        action: Action::Consonant('ভ'),
    },
    Rule {
        pattern: "m",
        action: Action::Consonant('ম'),
    },
    Rule {
        pattern: "y",
        action: Action::ContextualY,
    },
    Rule {
        pattern: "J",
        action: Action::Cluster("\u{099C}\u{09BC}"),
    },
    Rule {
        pattern: "Z",
        action: Action::ForcedJophola,
    },
    Rule {
        pattern: "r",
        action: Action::Consonant('র'),
    },
    Rule {
        pattern: "l",
        action: Action::Consonant('ল'),
    },
    Rule {
        pattern: "S",
        action: Action::Consonant('শ'),
    },
    Rule {
        pattern: "s",
        action: Action::Consonant('স'),
    },
    Rule {
        pattern: "h",
        action: Action::Consonant('হ'),
    },
    Rule {
        pattern: "R",
        action: Action::Consonant('\u{09DC}'),
    },
    Rule {
        pattern: "Y",
        action: Action::UnjoinedConsonant('\u{09DF}'),
    },
    Rule {
        pattern: "w",
        action: Action::ContextualW,
    },
    Rule {
        pattern: "x",
        action: Action::Cluster("ক্স"),
    },
    // Bengali digits
    Rule {
        pattern: "0",
        action: Action::Punct("০"),
    },
    Rule {
        pattern: "1",
        action: Action::Punct("১"),
    },
    Rule {
        pattern: "2",
        action: Action::Punct("২"),
    },
    Rule {
        pattern: "3",
        action: Action::Punct("৩"),
    },
    Rule {
        pattern: "4",
        action: Action::Punct("৪"),
    },
    Rule {
        pattern: "5",
        action: Action::Punct("৫"),
    },
    Rule {
        pattern: "6",
        action: Action::Punct("৬"),
    },
    Rule {
        pattern: "7",
        action: Action::Punct("৭"),
    },
    Rule {
        pattern: "8",
        action: Action::Punct("৮"),
    },
    Rule {
        pattern: "9",
        action: Action::Punct("৯"),
    },
];

/// Clean-room Bengali phonetic transliterator and candidate ranker.
#[derive(Debug, Default, Clone, Copy)]
pub struct PhoneticTransliterator;

impl PhoneticTransliterator {
    /// Converts a Romanized ASCII buffer into NFC-normalized Bengali text using
    /// default phonetic options.
    pub fn transliterate(&self, input: &str) -> String {
        self.transliterate_with_options(input, PhoneticOptions::default())
    }

    /// Converts a Romanized ASCII buffer into NFC-normalized Bengali text using
    /// explicit `PhoneticOptions`.
    pub fn transliterate_with_options(&self, input: &str, opts: PhoneticOptions) -> String {
        let normalized = normalize_avro_phonetic_case(input);
        let mut out = String::with_capacity(normalized.len() * 3);
        let mut idx = 0;
        let mut state = PrevState::WordStart;

        while idx < normalized.len() {
            let rest = &normalized[idx..];
            if opts.pipe_to_dot && rest.starts_with('|') {
                out.push('.');
                state = PrevState::Other;
                idx += 1;
                continue;
            }
            if let Some((rule, matched_len)) = match_longest_rule(rest, state) {
                match rule.action {
                    Action::Vowel { independent, kar } => {
                        if matches!(state, PrevState::AfterConsonant(_)) {
                            out.push(kar);
                        } else if independent == 'আ'
                            && matches!(state, PrevState::AfterVowel | PrevState::AfterInherentO)
                        {
                            // Avro Rule 2: vowel/kar followed by `a` emits `য়া` (`samia` -> `সামিয়া`).
                            out.push('\u{09DF}');
                            out.push('া');
                        } else {
                            out.push(independent);
                        }
                        state = PrevState::AfterVowel;
                    }
                    Action::ForcedKar(kar) => {
                        out.push(kar);
                        state = PrevState::AfterVowel;
                    }
                    Action::ForcedEmpty => {
                        state = PrevState::Other;
                    }
                    Action::InherentO => match state {
                        PrevState::AfterConsonant(_) if opts.auto_vowel_forming => {
                            // Inherent vowel consumed after a consonant.
                            state = PrevState::AfterInherentO;
                        }
                        PrevState::AfterConsonant(_) => {
                            out.push('অ');
                            state = PrevState::AfterVowel;
                        }
                        PrevState::AfterVowel | PrevState::AfterInherentO => {
                            // After another vowel, lowercase `o` represents `ও` (`খাও`, `দিও`, `কও`).
                            out.push('ও');
                            state = PrevState::AfterVowel;
                        }
                        PrevState::WordStart
                        | PrevState::Other
                        | PrevState::AfterReph
                        | PrevState::AfterExplicitHasanta => {
                            out.push('অ');
                            state = PrevState::AfterVowel;
                        }
                    },
                    Action::Consonant(ch) => {
                        push_consonant(&mut out, &mut state, ch);
                    }
                    Action::UnjoinedConsonant(ch) => {
                        out.push(ch);
                        state = PrevState::AfterConsonant(ch);
                    }
                    Action::ContextualNg => {
                        let next_is_vowel = rest
                            .as_bytes()
                            .get(matched_len)
                            .is_some_and(|&b| is_ascii_vowel(b));
                        if next_is_vowel {
                            // Intervocalic `ng` (`রঙিন`, `বাঙালি`) maps to `ঙ`.
                            out.push('ঙ');
                            state = PrevState::AfterConsonant('ঙ');
                        } else {
                            out.push('ং');
                            state = PrevState::Other;
                        }
                    }
                    Action::ContextualY => match state {
                        PrevState::AfterVowel | PrevState::AfterInherentO => {
                            // Post-vocalic `y` (`হয়`, `সময়`, `প্রিয়`, `কয়`) maps to `য়`.
                            out.push('\u{09DF}');
                            state = PrevState::AfterConsonant('\u{09DF}');
                        }
                        PrevState::AfterConsonant('র') if out.ends_with("\u{09CD}র") => {
                            // r-phala + `y` (`bry` -> `ব্র্য`, `Try` -> `ট্র্য`, `daridryo` -> `দারিদ্র্য`).
                            // Bare `র + y` stays unjoined so words like `bor`/`kor` + `y` never form Reph.
                            out.push(HASANTA);
                            out.push('য');
                            state = PrevState::AfterConsonant('য');
                        }
                        PrevState::AfterConsonant(_) => {
                            push_consonant(&mut out, &mut state, 'য');
                        }
                        PrevState::AfterReph | PrevState::AfterExplicitHasanta => {
                            // Official Avro `rry` (`arryo` -> `আর্য`) and explicit `,,y` (`m,,y` -> `ম্য`).
                            out.push('য');
                            state = PrevState::AfterConsonant('য');
                        }
                        PrevState::WordStart | PrevState::Other => {
                            // Word-initial `y` (`yahoo` -> `ইয়াহু`) maps to `ইয়`.
                            out.push('ই');
                            out.push('\u{09DF}');
                            state = PrevState::AfterConsonant('\u{09DF}');
                        }
                    },
                    Action::ContextualW => match state {
                        PrevState::AfterVowel | PrevState::AfterInherentO => {
                            let next_is_vowel = rest
                                .as_bytes()
                                .get(matched_len)
                                .is_some_and(|&b| is_ascii_vowel(b));
                            if next_is_vowel {
                                // Intervocalic glide (`খাওয়া`, `হওয়া`, `দেওয়া`) -> `ওয়`.
                                out.push('ও');
                                out.push('\u{09DF}');
                                state = PrevState::AfterConsonant('\u{09DF}');
                            } else {
                                out.push('ও');
                                state = PrevState::AfterVowel;
                            }
                        }
                        PrevState::AfterConsonant(_) => {
                            push_consonant(&mut out, &mut state, 'ব');
                        }
                        PrevState::AfterReph | PrevState::AfterExplicitHasanta => {
                            // Official Avro `rrw` (`arrw` -> `আর্ব`) and explicit `,,w` (`k,,w` -> `ক্ব`).
                            out.push('ব');
                            state = PrevState::AfterConsonant('ব');
                        }
                        PrevState::WordStart | PrevState::Other => {
                            // Word-initial `w` (`wajib` -> `ওয়াজিব`, `wakto` -> `ওয়াক্ত`).
                            out.push('ও');
                            state = PrevState::AfterVowel;
                        }
                    },
                    Action::ContextualAZ => {
                        // Word-start / post-break `aZ` (`aZDmin` -> `অ্যাডমিন`, `aZromeTik` -> `অ্যারোমেটিক`).
                        out.push_str("অ\u{09CD}য\u{09BE}");
                        state = PrevState::AfterVowel;
                    }
                    Action::ForcedJophola => match state {
                        PrevState::AfterConsonant('র') if out.ends_with("\u{09CD}র") => {
                            // r-phala + জ-ফলা omits ZWJ to match `bn_words.tsv` (`ব্র্যান্ড`, `ট্র্যাক`, `প্র্যাকটিস`).
                            out.push(HASANTA);
                            out.push('য');
                            state = PrevState::AfterConsonant('য');
                        }
                        PrevState::AfterConsonant('র') => {
                            // Standalone `র‍্য` requires ZWJ (`U+200D`) so shapers do not form Reph (`র্য`).
                            out.push('\u{200D}');
                            out.push(HASANTA);
                            out.push('য');
                            state = PrevState::AfterConsonant('য');
                        }
                        PrevState::AfterReph | PrevState::AfterExplicitHasanta => {
                            out.push('য');
                            state = PrevState::AfterConsonant('য');
                        }
                        PrevState::AfterVowel
                            if out.ends_with('া')
                                && out.chars().rev().nth(1).is_some_and(is_consonant) =>
                        {
                            // Avoid invalid `C + া + ্ + য` (`বা্য`); reorder to `C + ্ + য + া` (`ব্যা`).
                            // Insert ZWJ strictly after standalone `র` (`raZ` -> `র‍্যা`), never after r-phala (`braZ` -> `ব্র্যা`).
                            out.pop();
                            if out.ends_with('র') && !out.ends_with("\u{09CD}র") {
                                out.push('\u{200D}');
                            }
                            out.push(HASANTA);
                            out.push('য');
                            out.push('া');
                            state = PrevState::AfterVowel;
                        }
                        _ => {
                            out.push(HASANTA);
                            out.push('য');
                            state = PrevState::AfterConsonant('য');
                        }
                    },
                    Action::Reph => {
                        // Official Avro `rr` -> Reph (`র্`) before consonant or end-of-word (`orrko` -> `অর্ক`).
                        out.push('র');
                        out.push(HASANTA);
                        state = PrevState::AfterReph;
                    }
                    Action::Cluster(cluster) => {
                        if rule.pattern == "J" && !opts.jo_nukta_shift_j {
                            push_consonant(&mut out, &mut state, 'জ');
                        } else if let Some(last_ch) = cluster.chars().last() {
                            if let Some(first_ch) = cluster.chars().next() {
                                if let PrevState::AfterConsonant(prev) = state {
                                    if should_auto_conjunct(prev, first_ch) {
                                        out.push(HASANTA);
                                    }
                                }
                            }
                            out.push_str(cluster);
                            state = PrevState::AfterConsonant(last_ch);
                        } else {
                            state = PrevState::Other;
                        }
                    }
                    Action::Sign(sign) => {
                        out.push_str(sign);
                        state = if sign == "্" {
                            PrevState::AfterExplicitHasanta
                        } else {
                            PrevState::Other
                        };
                    }
                    Action::Break => {
                        state = PrevState::Other;
                    }
                    Action::Punct(p) => {
                        out.push_str(p);
                        state = if p == "।" || p == "." {
                            PrevState::WordStart
                        } else {
                            PrevState::Other
                        };
                    }
                }
                idx += matched_len;
            } else if let Some(ch) = rest.chars().next() {
                out.push(ch);
                state = if ch.is_whitespace() {
                    PrevState::WordStart
                } else {
                    PrevState::Other
                };
                idx += ch.len_utf8();
            } else {
                break;
            }
        }

        out.nfc().collect()
    }

    pub(crate) fn variants(&self, input: &str) -> Vec<String> {
        let primary = self.transliterate(input);
        generate_phonetic_variants(self, input, &primary)
    }

    pub(crate) fn variants_with_dict(&self, input: &str, dict: &Dict) -> Vec<String> {
        let primary = self.transliterate(input);
        let mut out: Vec<String> =
            beam::expand_phonetic_variants_guided(self, dict, input, &primary)
                .into_iter()
                .map(|v| v.word)
                .collect();
        if !out.contains(&primary) {
            out.insert(0, primary);
        }
        out
    }

    pub(crate) fn direct_dict_stem_candidates(
        &self,
        raw_ascii: &str,
        dict: &Dict,
        limit: usize,
    ) -> Vec<(String, u64)> {
        if raw_ascii.is_empty() || limit == 0 {
            return Vec::new();
        }
        let primary = self.transliterate(raw_ascii);
        let variants = beam::expand_phonetic_variants_guided(self, dict, raw_ascii, &primary);

        let mut ranked_dict: Vec<(String, u64)> = Vec::with_capacity(variants.len());
        let mut seen = HashSet::with_capacity(variants.len());

        for (v_idx, variant) in variants.into_iter().enumerate() {
            if let Some(freq) = dict.exact_freq(&variant.word) {
                if seen.insert(variant.word.clone()) {
                    let bonus = if v_idx == 0 { 100 } else { 0 };
                    ranked_dict.push((variant.word, freq.saturating_add(bonus)));
                }
            }
        }
        ranked_dict.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked_dict.truncate(limit);
        ranked_dict
    }

    /// Generates ranked Bengali candidates using default `PhoneticOptions`.
    pub fn candidates(&self, input: &str, dict: &Dict, limit: usize) -> Vec<String> {
        self.candidates_with_options(input, dict, limit, PhoneticOptions::default())
    }

    /// Generates ranked Bengali candidates for `input` using contextual shortcuts,
    /// FST-guided phonetic beam search, productive suffix synthesis, and bounded fuzzy lookup.
    pub fn candidates_with_options(
        &self,
        input: &str,
        dict: &Dict,
        limit: usize,
        opts: PhoneticOptions,
    ) -> Vec<String> {
        let empty_user = HashMap::new();
        self.scored_candidates_with_context(input, dict, &empty_user, None, 0, limit, opts)
            .into_iter()
            .take(limit)
            .map(|c| c.word)
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn scored_candidates_with_context(
        &self,
        input: &str,
        dict: &Dict,
        user_dict: &HashMap<String, u64>,
        cache: Option<&SmartCache>,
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

        let beam_variants = beam::expand_phonetic_variants_guided(self, dict, input, &primary);
        let mut out: Vec<ScoredCandidate> = Vec::with_capacity(limit * 2);
        let mut emitted: HashSet<String> = HashSet::with_capacity(limit * 2);

        // Check Banglish/English code-mix pass-through before Bengali ranking.
        // Honor the dedicated `smart_english_passthrough` toggle independently of
        // `character_mode_default` so URLs, emails, identifiers, and acronyms keep
        // working in the default Literal-First mode (and users can toggle it off anytime).
        let codemix = if opts.smart_english_passthrough {
            codemix::classify_codemix(input)
        } else {
            None
        };
        if codemix == Some(codemix::CodeMixKind::Primary) && emitted.insert(input.to_owned()) {
            out.push(ScoredCandidate {
                word: input.to_owned(),
                source: CandidateSource::CodeMixPrimary,
                edit_cost: 0.0,
                dict_freq: 0,
            });
        }

        let mut has_shortcut = false;
        if opts.auto_correct {
            for (s_idx, shortcut) in
                shortcuts::shortcut_candidates(input, opts.case_sensitive_shortcuts)
                    .into_iter()
                    .enumerate()
            {
                let freq = dict.exact_freq(&shortcut).unwrap_or(5_000);
                if emitted.insert(shortcut.clone()) {
                    has_shortcut = true;
                    out.push(ScoredCandidate {
                        word: shortcut,
                        source: CandidateSource::Shortcut,
                        edit_cost: if s_idx == 0 { 0.0 } else { 0.05 },
                        dict_freq: freq,
                    });
                }
            }
        }

        let primary_freq = dict.exact_freq(&primary).unwrap_or(0);
        let single_rule = is_single_phonetic_rule(input);
        let short_syllable = input.len() <= 3 && !has_shortcut;
        let explicit_exact_primary = has_explicit_avro_marker(input) && primary_freq > 0;
        let explicit_hasanta = input.contains(",,");
        let pure_conjunct_stem = is_pure_conjunct_stem(&primary);
        let explicit_initial_o =
            input.starts_with('o') && primary.starts_with('অ') && primary_freq > 0;
        let max_rival_beam_freq = beam_variants
            .iter()
            .filter(|bv| bv.word != primary && bv.edit_cost <= 0.25)
            .filter_map(|bv| dict.exact_freq(&bv.word))
            .max()
            .unwrap_or(0);
        // Never silently hijack a literal word that already exists at real frequency in the
        // dictionary (e.g. `সনি` vs `শনি`), while still normalizing ultra-rare corpus variants
        // when a canonical spelling is >= 10x more common (`সুরু` -> `শুরু`, `সহর` -> `শহর`).
        let literal_dict_word = primary_freq > 0
            && !has_shortcut
            && max_rival_beam_freq < primary_freq.saturating_mul(10);
        let lock_primary_first = opts.character_mode_default
            || single_rule
            || short_syllable
            || explicit_exact_primary
            || explicit_hasanta
            || pure_conjunct_stem
            || explicit_initial_o
            || literal_dict_word;

        if lock_primary_first {
            if let Some(pos) = out.iter().position(|c| c.word == primary) {
                let primary_entry = out.remove(pos);
                out.insert(0, primary_entry);
            } else if emitted.insert(primary.clone()) {
                out.insert(
                    0,
                    ScoredCandidate {
                        word: primary.clone(),
                        source: CandidateSource::ExactPrimary,
                        edit_cost: 0.0,
                        dict_freq: primary_freq,
                    },
                );
            }
        }

        let mut beam_hits: Vec<(String, f32, u64)> = Vec::new();
        for bv in &beam_variants {
            if let Some(freq) = dict.exact_freq(&bv.word) {
                beam_hits.push((bv.word.clone(), bv.edit_cost, freq));
            } else if let Some(&u_freq) = user_dict.get(&bv.word) {
                beam_hits.push((
                    bv.word.clone(),
                    bv.edit_cost,
                    u_freq.saturating_add(500_000),
                ));
            }
        }
        // Also check unpruned phonetic variants against `user_dict` so custom words
        // absent from `bn_seed.fst` (e.g. `koTlin` -> `কোটলিন`) are never pruned by beam search.
        if !user_dict.is_empty() {
            for variant in generate_phonetic_variants(self, input, &primary) {
                if let Some(&u_freq) = user_dict.get(&variant) {
                    if beam_hits.iter().all(|(w, _, _)| w != &variant) {
                        beam_hits.push((variant, 0.05, u_freq.saturating_add(500_000)));
                    }
                }
            }
        }
        beam_hits.sort_by(|a, b| {
            let mut sa = (1.0 + a.2 as f64).ln() - f64::from(a.1) * 4.5;
            let mut sb = (1.0 + b.2 as f64).ln() - f64::from(b.1) * 4.5;
            if opts.old_style_reph {
                if a.0.contains("র\u{09CD}") {
                    sa += 0.5;
                }
                if b.0.contains("র\u{09CD}") {
                    sb += 0.5;
                }
            }
            sb.total_cmp(&sa).then_with(|| a.0.cmp(&b.0))
        });

        let has_strong_exact = beam_hits
            .iter()
            .any(|(_, cost, freq)| *cost <= 0.25 && *freq >= 200);
        for (word, cost, freq) in &beam_hits {
            if emitted.insert(word.clone()) {
                out.push(ScoredCandidate {
                    word: word.clone(),
                    source: if word == &primary {
                        CandidateSource::ExactPrimary
                    } else {
                        CandidateSource::BeamVariant
                    },
                    edit_cost: *cost,
                    dict_freq: *freq,
                });
            }
        }

        if codemix == Some(codemix::CodeMixKind::Secondary) && emitted.insert(input.to_owned()) {
            out.push(ScoredCandidate {
                word: input.to_owned(),
                source: CandidateSource::CodeMixSecondary,
                edit_cost: 0.0,
                dict_freq: 0,
            });
        }

        if opts.enable_suffix_synthesis {
            let min_suf = if beam_hits.is_empty() && !has_shortcut {
                2
            } else {
                3
            };
            for inflected in suffix::synthesize_inflected_candidates(
                input, dict, user_dict, cache, now_secs, self, limit, min_suf,
            ) {
                if emitted.insert(inflected.clone()) {
                    let df = dict.exact_freq(&inflected).unwrap_or(0);
                    out.push(ScoredCandidate {
                        word: inflected,
                        source: CandidateSource::Inflected,
                        edit_cost: 0.10,
                        dict_freq: df,
                    });
                }
            }
        }

        if emitted.insert(primary.clone()) {
            out.push(ScoredCandidate {
                word: primary.clone(),
                source: CandidateSource::ExactPrimary,
                edit_cost: 0.0,
                dict_freq: primary_freq,
            });
        }

        // Bounded Roman-space typo recovery when exact/beam hits are missing or weak.
        // Kept enabled in Literal-First mode too so smart typo guesses surface safely at #2+.
        if !explicit_hasanta
            && !input.contains('`')
            && !has_shortcut
            && (!has_strong_exact || beam_hits.is_empty())
        {
            let mut typo_hits: Vec<(String, f32, u64)> = Vec::new();
            for (cand_roman, typo_cost) in typo::generate_roman_typos(input) {
                let cand_primary = self.transliterate(&cand_roman);
                for bv in
                    beam::expand_phonetic_variants_guided(self, dict, &cand_roman, &cand_primary)
                        .into_iter()
                        .take(8)
                {
                    if let Some(freq) = dict.exact_freq(&bv.word) {
                        if freq >= 500 {
                            typo_hits.push((bv.word, typo_cost + bv.edit_cost * 0.5, freq));
                        }
                    }
                }
            }
            typo_hits.sort_by(|a, b| {
                let sa = (1.0 + a.2 as f64).ln() - f64::from(a.1) * 4.0;
                let sb = (1.0 + b.2 as f64).ln() - f64::from(b.1) * 4.0;
                sb.total_cmp(&sa).then_with(|| a.0.cmp(&b.0))
            });
            for (word, cost, freq) in typo_hits.into_iter().take(limit) {
                if emitted.insert(word.clone()) {
                    out.push(ScoredCandidate {
                        word,
                        source: CandidateSource::RomanTypo,
                        edit_cost: cost,
                        dict_freq: freq,
                    });
                }
            }
        }

        let mut prefix_hits = dict.prefix_matches(&primary, limit);
        for bv in beam_variants.iter().take(3) {
            if bv.word != primary {
                for hit in dict.prefix_matches(&bv.word, limit) {
                    if prefix_hits.iter().all(|p| p.word != hit.word) {
                        prefix_hits.push(hit);
                    }
                }
            }
        }
        prefix_hits.sort_by(|a, b| {
            b.frequency
                .cmp(&a.frequency)
                .then_with(|| a.word.cmp(&b.word))
        });
        for cand in prefix_hits.into_iter().take(limit) {
            if emitted.insert(cand.word.clone()) {
                out.push(ScoredCandidate {
                    word: cand.word,
                    source: CandidateSource::Prefix,
                    edit_cost: 0.25,
                    dict_freq: cand.frequency,
                });
            }
        }

        let fuzzy_dist = opts.fuzzy_max_distance.min(2);
        if fuzzy_dist > 0 && out.len() < limit.saturating_mul(2) {
            for cand in dict.fuzzy_matches(&primary, fuzzy_dist.into(), limit) {
                if emitted.insert(cand.word.clone()) {
                    out.push(ScoredCandidate {
                        word: cand.word,
                        source: CandidateSource::Fuzzy,
                        edit_cost: 0.65,
                        dict_freq: cand.frequency,
                    });
                }
            }
        }

        out
    }
}

fn push_consonant(out: &mut String, state: &mut PrevState, ch: char) {
    if let PrevState::AfterConsonant(prev) = *state {
        if should_auto_conjunct(prev, ch) {
            out.push(HASANTA);
        }
    }
    out.push(ch);
    *state = PrevState::AfterConsonant(ch);
}

const fn is_ascii_vowel(b: u8) -> bool {
    matches!(
        b,
        b'a' | b'e' | b'i' | b'o' | b'u' | b'A' | b'E' | b'I' | b'O' | b'U'
    )
}

/// Normalizes non-case-sensitive uppercase ASCII letters to lowercase while preserving
/// Avro Phonetic's case-sensitive uppercase characters (`D, I, J, N, O, R, S, T, U, Y, Z`
/// and `G` inside `NG`).
fn normalize_avro_phonetic_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        let lower = match b {
            b'A' | b'B' | b'C' | b'E' | b'F' | b'H' | b'K' | b'L' | b'M' | b'P' | b'Q' | b'V'
            | b'W' | b'X' => b + 32,
            b'G' => {
                if i > 0 && bytes[i - 1] == b'N' {
                    b'G'
                } else {
                    b'g'
                }
            }
            _ => b,
        };
        out.push(lower as char);
    }
    out
}

fn is_single_phonetic_rule(raw_ascii: &str) -> bool {
    let normalized = normalize_avro_phonetic_case(raw_ascii);
    !normalized.is_empty()
        && matches!(
            match_longest_rule(&normalized, PrevState::WordStart),
            Some((_, len)) if len == normalized.len()
        )
}

fn has_explicit_avro_marker(raw_ascii: &str) -> bool {
    raw_ascii.bytes().any(|b| {
        matches!(
            b,
            b'D' | b'I'
                | b'J'
                | b'N'
                | b'O'
                | b'R'
                | b'S'
                | b'T'
                | b'U'
                | b'Y'
                | b'Z'
                | b'v'
                | b'V'
                | b'z'
                | b'q'
                | b'Q'
        )
    }) || raw_ascii.contains("ee")
        || raw_ascii.contains("oo")
        || raw_ascii.contains("rri")
}

fn phonetic_rule_buckets() -> &'static [Vec<usize>; 128] {
    static BUCKETS: OnceLock<Box<[Vec<usize>; 128]>> = OnceLock::new();
    BUCKETS.get_or_init(|| {
        let mut buckets: Box<[Vec<usize>; 128]> = Box::new(std::array::from_fn(|_| Vec::new()));
        for (idx, rule) in PHONETIC_RULES.iter().enumerate() {
            if let Some(&first) = rule.pattern.as_bytes().first() {
                if let Some(bucket) = buckets.get_mut(usize::from(first)) {
                    bucket.push(idx);
                }
            }
        }
        buckets
    })
}

fn match_longest_rule(slice: &str, state: PrevState) -> Option<(&'static Rule, usize)> {
    let first = *slice.as_bytes().first()?;
    let bucket = phonetic_rule_buckets().get(usize::from(first))?;
    for &idx in bucket {
        let Some(rule) = PHONETIC_RULES.get(idx) else {
            continue;
        };
        if slice.starts_with(rule.pattern) {
            if matches!(rule.action, Action::ContextualAZ)
                && !matches!(state, PrevState::WordStart | PrevState::Other)
            {
                continue;
            }
            if matches!(rule.action, Action::Reph)
                && slice.as_bytes().get(2).is_some_and(|&b| is_ascii_vowel(b))
            {
                continue;
            }
            return Some((rule, rule.pattern.len()));
        }
    }
    None
}

fn should_auto_conjunct(prev: char, next: char) -> bool {
    // Common productive Bengali conjuncts formed without typing explicit `,,`, aligned with
    // `Bangla Typing with Avro Phonetic.pdf` pages 14-17.
    if prev == next
        && matches!(
            prev,
            'ক' | 'চ'
                | 'জ'
                | 'ট'
                | 'ড'
                | 'ত'
                | 'দ'
                | 'ন'
                | 'প'
                | 'ব'
                | 'ম'
                | 'য'
                | 'ল'
                | 'স'
        )
    {
        return true;
    }

    match (prev, next) {
        // Phalas (post-consonant র, য, ল, ব, ন, ম), matched strictly against PDF pages 14-17.
        (
            'ক' | 'খ' | 'গ' | 'ঘ' | 'চ' | 'জ' | 'ট' | 'ড' | 'ঢ' | 'ত' | 'থ' | 'দ' | 'ধ' | 'প' | 'ফ'
            | 'ব' | 'ভ' | 'ম' | 'শ' | 'ষ' | 'স' | 'হ',
            'র' | 'য',
        ) => true,
        ('ছ' | 'ঠ', 'র') => true,
        ('ছ' | 'ঝ' | 'ঞ' | 'ঠ' | 'ণ' | 'ন' | 'য' | 'ল', 'য') => true,
        ('ক' | 'গ' | 'প' | 'ফ' | 'ব' | 'ভ' | 'ম' | 'শ' | 'স' | 'হ', 'ল') => {
            true
        }
        (
            'ক' | 'গ' | 'চ' | 'ছ' | 'জ' | 'ঞ' | 'ট' | 'ণ' | 'ত' | 'থ' | 'দ' | 'ধ' | 'ন' | 'প' | 'ব'
            | 'ম' | 'ল' | 'শ' | 'ষ' | 'স' | 'হ',
            'ব',
        ) => true,
        (
            'ক' | 'গ' | 'ঙ' | 'ট' | 'ণ' | 'ত' | 'দ' | 'ধ' | 'ন' | 'প' | 'ব' | 'ম' | 'ল' | 'শ' | 'ষ'
            | 'স' | 'হ',
            'ম',
        ) => true,
        ('গ' | 'ঘ' | 'ত' | 'দ' | 'ধ' | 'ন' | 'প' | 'ম' | 'শ' | 'স' | 'হ', 'ন') => {
            true
        }
        ('গ' | 'হ', 'ণ') => true,
        // Nasal + homorganic stops
        ('ঙ', 'ক' | 'খ' | 'গ' | 'ঘ') => true,
        ('ঞ', 'চ' | 'ছ' | 'জ' | 'ঝ') => true,
        ('ণ', 'ট' | 'ঠ' | 'ড' | 'ঢ' | 'ণ') => true,
        ('ন', 'ত' | 'থ' | 'দ' | 'ধ' | 'ট' | 'ঠ' | 'ড' | 'স') => true,
        ('ম', 'প' | 'ফ' | 'থ' | 'ভ') => true,
        // Sibilant + stop clusters
        ('শ', 'চ' | 'ছ' | 'ত') => true,
        ('ষ', 'ক' | 'ট' | 'ঠ' | 'ণ' | 'প' | 'ফ') => true,
        ('স', 'ক' | 'খ' | 'ত' | 'থ' | 'ট' | 'প' | 'ফ') => true,
        // Common stop & liquid clusters
        ('ক', 'ত' | 'ট' | 'ষ' | 'স') => true,
        ('গ', 'ধ') => true,
        ('চ', 'ছ' | 'ঞ') => true,
        ('ত', 'থ') => true,
        ('দ', 'গ' | 'ঘ' | 'ধ' | 'ভ') => true,
        ('প', 'ত' | 'ট' | 'স') => true,
        ('ব', 'জ' | 'দ' | 'ধ') => true,
        ('ল', 'ক' | 'গ' | 'ট' | 'ড' | 'ধ' | 'প' | 'ভ') => true,
        _ => false,
    }
}

const MAX_VARIANTS: usize = 96;
const STAGE1_VARIANT_CAP: usize = 64;

fn push_variant(out: &mut Vec<String>, seen: &mut HashSet<String>, candidate: String) {
    if out.len() < MAX_VARIANTS && seen.insert(candidate.clone()) {
        out.push(candidate);
    }
}

fn generate_phonetic_variants(
    tr: &PhoneticTransliterator,
    raw_ascii: &str,
    primary: &str,
) -> Vec<String> {
    let mut out = Vec::with_capacity(MAX_VARIANTS);
    let mut seen = HashSet::new();

    push_variant(&mut out, &mut seen, primary.to_owned());

    // Bounded casual-Banglish `'o'` -> `'O'` (`ো`) expansion for single/double `'o'` occurrences.
    if raw_ascii.contains('o') {
        let mut bases = Vec::with_capacity(6);
        let single_o = raw_ascii.replacen('o', "O", 1);
        bases.push(tr.transliterate(&single_o));
        if raw_ascii.matches('o').count() <= 3 {
            bases.push(tr.transliterate(&raw_ascii.replace('o', "O")));
        }
        for (idx, ch) in raw_ascii.char_indices() {
            if ch == 'o' && bases.len() < 6 {
                let mut mutated = String::with_capacity(raw_ascii.len());
                mutated.push_str(&raw_ascii[..idx]);
                mutated.push('O');
                mutated.push_str(&raw_ascii[idx + 1..]);
                bases.push(tr.transliterate(&mutated));
            }
        }
        for b in bases {
            push_variant(&mut out, &mut seen, b);
        }
    }

    // Casual multi-char Banglish `ri`/`rri` recovery (`krishi`->`কৃষি`, `bristi`->`বৃষ্টি`, `ritu`->`ঋতু`)
    // runs ahead of unjoin/pairs so `ৃ`-stems are always visible to Stage 2 refinement.
    if raw_ascii.len() >= 4 {
        let ri_snapshot = out.clone();
        for base in &ri_snapshot {
            if out.len() >= STAGE1_VARIANT_CAP {
                break;
            }
            if base.contains("\u{09CD}রি") {
                push_variant(&mut out, &mut seen, base.replacen("\u{09CD}রি", "ৃ", 1));
            }
            if base.contains("রি") {
                push_variant(&mut out, &mut seen, base.replacen("রি", "ঋ", 1));
            }
        }
    }

    // Unjoin auto-conjuncts (`্` -> split) BEFORE Stage 1/2 phonetic equivalence expansion so
    // stems like `debjani` (`দেব্জানি` -> `দেবজানি`) can expand `জ->য` + `ি->ী` into `দেবযানী`
    // without getting starved by `MAX_VARIANTS`.
    if primary.contains(HASANTA) {
        let mut rest_idx = 0usize;
        while let Some(pos) = primary[rest_idx..].find(HASANTA) {
            if out.len() >= STAGE1_VARIANT_CAP {
                break;
            }
            let abs = rest_idx + pos;
            let mut unjoined = String::with_capacity(primary.len());
            unjoined.push_str(&primary[..abs]);
            unjoined.push_str(&primary[abs + HASANTA.len_utf8()..]);
            push_variant(&mut out, &mut seen, unjoined.clone());
            // Also handle `ট`/`ত` equivalence after unjoining (e.g., `ekTa` -> `একটা`, `Kolkata` -> `কলকাতা`).
            if unjoined.contains('ত') && out.len() < STAGE1_VARIANT_CAP {
                push_variant(&mut out, &mut seen, unjoined.replacen('ত', "ট", 1));
            }
            rest_idx = abs + HASANTA.len_utf8();
        }
        if primary.matches(HASANTA).count() >= 2 && out.len() < STAGE1_VARIANT_CAP {
            push_variant(&mut out, &mut seen, primary.replace(HASANTA, ""));
        }
    }

    // Single-substitution phonetic equivalences covering common Bengali orthography ambiguities.
    let pairs: &[(&str, &str)] = &[
        ("স", "শ"),
        ("শ", "স"),
        ("শ", "ষ"),
        ("ষ", "শ"),
        ("স", "ষ"),
        ("জ", "য"),
        ("য", "জ"),
        ("ন", "ণ"),
        ("ণ", "ন"),
        ("ত", "ট"),
        ("ট", "ত"),
        ("থ", "ঠ"),
        ("ঠ", "থ"),
        ("দ", "ড"),
        ("ড", "দ"),
        ("ধ", "ঢ"),
        ("ঢ", "ধ"),
        ("ি", "ী"),
        ("ী", "ি"),
        ("ু", "ূ"),
        ("ূ", "ু"),
        ("ি", "ই"),
        ("র", "ড\u{09BC}"),
        ("ড\u{09BC}", "র"),
        ("ং", "ঙ"),
        ("ংক", "ঙ্ক"),
        ("ংগ", "ঙ্গ"),
        ("ঙ", "ঙ্গ"),
        ("খ", "খ্য"),
        ("গ্গ", "জ্ঞ"),
        ("ভ", "ব"),
        ("ো", "ও"),
        ("ও", "ো"),
        ("ক্ষ", "ঃখ"),
        ("ক্খ", "ঃখ"),
        ("শ", "শ্ব"),
        ("শ", "স্ব"),
        ("স", "স্ব"),
        ("দ", "দ্ব"),
        ("ধ", "ধ্ব"),
        ("জ", "জ্ব"),
        ("ত", "ত্ব"),
        ("চ্চ", "চ্ছ"),
        ("চ", "ছ"),
        ("ছ", "চ"),
        ("উ", "ঊ"),
        ("এ", "অ্যা"),
        ("ে", "্যা"),
        ("্স", "্য"),
        ("্শ", "্য"),
        ("ৈ", "ই"),
        ("ৌ", "উ"),
        ("ই", "ৈ"),
        ("উ", "ৌ"),
        ("অই", "ঐ"),
        ("অউ", "ঔ"),
    ];

    let explicit_v = raw_ascii.bytes().any(|b| b == b'v' || b == b'V');
    let snapshot = out.clone();
    for base in &snapshot {
        for (from, to) in pairs {
            // Reserve headroom inside `MAX_VARIANTS` so Stage 2 (`স্ত`->`ষ্ট`, `ি`->`ী`),
            // final `ত`->`ৎ`, and Reph variants are never starved.
            if out.len() >= STAGE1_VARIANT_CAP {
                break;
            }
            if explicit_v && *from == "ভ" && *to == "ব" {
                continue;
            }
            if base.contains(from) {
                push_variant(&mut out, &mut seen, base.replacen(from, to, 1));
                if base == primary && out.len() < STAGE1_VARIANT_CAP {
                    push_variant(&mut out, &mut seen, base.replace(from, to));
                }
            }
        }
    }

    // Second bounded pass for vowel-length & sibilant disambiguation on already-mutated
    // consonant/cluster stems (e.g., `স্বাধিনতা` -> `স্বাধীনতা`, `জ্বিবন` -> `জীবন`, `কৃষি`).
    let refine_pairs: &[(&str, &str)] = &[
        ("ি", "ী"),
        ("ী", "ি"),
        ("ু", "ূ"),
        ("ূ", "ু"),
        ("শ", "ষ"),
        ("ষ", "শ"),
        ("স", "শ"),
        ("শ", "স"),
        ("স", "ষ"),
        ("স্ত", "ষ্ট"),
        ("শ্ত", "ষ্ট"),
    ];
    let stage2_snapshot = out.clone();
    for base in &stage2_snapshot {
        for (from, to) in refine_pairs {
            if out.len() >= MAX_VARIANTS {
                break;
            }
            if base.contains(from) {
                push_variant(&mut out, &mut seen, base.replacen(from, to, 1));
            }
        }
        if let Some(stem) = base.strip_suffix('ি') {
            if out.len() < MAX_VARIANTS {
                push_variant(&mut out, &mut seen, format!("{stem}ী"));
            }
        }
    }

    // Word-final `ত` -> `ৎ` across already-generated variants (e.g., `হঠাত` -> `হঠাৎ`).
    let snapshot_for_khanda = out.clone();
    for base in snapshot_for_khanda {
        if out.len() >= MAX_VARIANTS {
            break;
        }
        if let Some(trimmed) = base.strip_suffix('ত') {
            push_variant(&mut out, &mut seen, format!("{trimmed}ৎ"));
        }
    }

    // Reph (`র` + consonant -> `র্` + consonant) across all candidate sites + combined all-reph.
    if primary.contains('র') {
        let chars: Vec<char> = primary.chars().collect();
        let mut reph_indices = Vec::new();
        for i in 0..chars.len().saturating_sub(1) {
            if chars[i] == 'র' && is_consonant(chars[i + 1]) {
                reph_indices.push(i);
            }
        }
        for &site in &reph_indices {
            if out.len() >= MAX_VARIANTS {
                break;
            }
            let mut reph = String::with_capacity(primary.len() + 3);
            for (j, ch) in chars.iter().enumerate() {
                reph.push(*ch);
                if j == site {
                    reph.push(HASANTA);
                }
            }
            push_variant(&mut out, &mut seen, reph.clone());
            // Refine vowel length (`ি` <-> `ী`) on reph candidate (e.g., `দুর্নীতি`, `আশীর্বাদ`).
            for (from, to) in [("ি", "ী"), ("ী", "ি")] {
                if reph.contains(from) {
                    push_variant(&mut out, &mut seen, reph.replacen(from, to, 1));
                }
            }
        }
        if reph_indices.len() >= 2 && out.len() < MAX_VARIANTS {
            let mut all_reph = String::with_capacity(primary.len() + reph_indices.len() * 3);
            for (j, ch) in chars.iter().enumerate() {
                all_reph.push(*ch);
                if reph_indices.contains(&j) {
                    all_reph.push(HASANTA);
                }
            }
            push_variant(&mut out, &mut seen, all_reph);
        }
    }

    out
}

fn is_consonant(ch: char) -> bool {
    matches!(ch, 'ক'..='হ' | '\u{09DC}' | '\u{09DD}' | '\u{09DF}')
}

fn is_pure_conjunct_stem(word: &str) -> bool {
    word.contains(HASANTA)
        && word
            .chars()
            .all(|ch| ch == HASANTA || ch == '\u{09BC}' || is_consonant(ch))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn smart_dict_opts() -> PhoneticOptions {
        PhoneticOptions {
            character_mode_default: false,
            ..PhoneticOptions::default()
        }
    }

    fn dict_cands(
        tr: &PhoneticTransliterator,
        input: &str,
        dict: &Dict,
        limit: usize,
    ) -> Vec<String> {
        tr.candidates_with_options(input, dict, limit, smart_dict_opts())
    }

    #[test]
    fn transliterates_common_bengali_phrases() {
        let tr = PhoneticTransliterator;
        assert_eq!(tr.transliterate("ami"), "আমি");
        assert_eq!(tr.transliterate("bangla"), "বাংলা");
        assert_eq!(tr.transliterate("bangladesh"), "বাংলাদেশ");
        assert_eq!(tr.transliterate("amar sOnar bangla"), "আমার সোনার বাংলা");
        assert_eq!(tr.transliterate("kaj ki korte pari"), "কাজ কি করতে পারি");
        assert_eq!(tr.transliterate("bondhu"), "বন্ধু");
        assert_eq!(tr.transliterate("shanto"), "শান্ত");
        assert_eq!(tr.transliterate("prothom"), "প্রথম");
    }

    #[test]
    fn handles_explicit_hasanta_break_and_special_clusters() {
        let tr = PhoneticTransliterator;
        assert_eq!(tr.transliterate("bak,,"), "বাক্");
        assert_eq!(tr.transliterate("k`a"), "কআ");
        assert_eq!(tr.transliterate("kkhoma"), "ক্ষমা");
        assert_eq!(tr.transliterate("jNGan"), "জ্ঞান");
        assert_eq!(tr.transliterate("krriShi"), "কৃষি");
        assert_eq!(tr.transliterate("0123456789"), "০১২৩৪৫৬৭৮৯");
        assert_eq!(tr.transliterate("aRa"), "আড\u{09BC}া");
        assert_eq!(tr.transliterate("bhaSha"), "ভা\u{09B7}া");
    }

    #[test]
    fn dictionary_ranking_lifts_authentic_spelling() {
        let tr = PhoneticTransliterator;
        let dict = Dict::embedded();
        let suru_cands = dict_cands(&tr, "suru", &dict, 5);
        assert_eq!(suru_cands.first().map(String::as_str), Some("শুরু"));
        let hothat_cands = dict_cands(&tr, "hothat", &dict, 5);
        assert_eq!(hothat_cands.first().map(String::as_str), Some("হঠাৎ"));
        let bhasha_cands = dict_cands(&tr, "bhasha", &dict, 5);
        assert_eq!(bhasha_cands.first().map(String::as_str), Some("ভাষা"));
        let sonar_cands = dict_cands(&tr, "sonar", &dict, 5);
        assert_eq!(sonar_cands.first().map(String::as_str), Some("সোনার"));

        // IndicCorp V2 (CC-0) expanded vocabulary & equivalence variants:
        assert_eq!(
            dict_cands(&tr, "dukkho", &dict, 5)
                .first()
                .map(String::as_str),
            Some("দুঃখ")
        );
        assert_eq!(
            dict_cands(&tr, "shadhinota", &dict, 5)
                .first()
                .map(String::as_str),
            Some("স্বাধীনতা")
        );
        assert_eq!(
            dict_cands(&tr, "shokti", &dict, 5)
                .first()
                .map(String::as_str),
            Some("শক্তি")
        );
        assert_eq!(
            dict_cands(&tr, "lalrong", &dict, 5)
                .first()
                .map(String::as_str),
            Some("লালরং")
        );
        assert_eq!(
            dict_cands(&tr, "ongshocched", &dict, 5)
                .first()
                .map(String::as_str),
            Some("অংশচ্ছেদ")
        );
        assert_eq!(
            dict_cands(&tr, "baRi", &dict, 5)
                .first()
                .map(String::as_str),
            Some("বাড\u{09BC}ি")
        );

        // Auto-conjunct unjoin runs before equivalence/vowel expansion so `debjani` finds `দেবযানী`.
        let debjani_cands = dict_cands(&tr, "debjani", &dict, 9);
        assert!(
            debjani_cands.iter().any(|c| c == "দেবযানী"),
            "expected দেবযানী in debjani candidates: {debjani_cands:?}"
        );
        assert!(
            debjani_cands.iter().any(|c| c == "দেব্জানি"),
            "expected দেব্জানি preserved in debjani candidates: {debjani_cands:?}"
        );
        assert_eq!(
            dict_cands(&tr, "sobji", &dict, 5)
                .first()
                .map(String::as_str),
            Some("সবজি")
        );
        let kobja_cands = dict_cands(&tr, "kobja", &dict, 5);
        assert!(kobja_cands.iter().any(|c| c == "কব্জা"));
        assert!(kobja_cands.iter().any(|c| c == "কবজা"));
        assert_eq!(
            dict_cands(&tr, "deb,,jani", &dict, 5)
                .first()
                .map(String::as_str),
            Some("দেব্জানি")
        );
    }

    #[test]
    fn contextual_vowels_glides_diphthongs_and_rephs_work() {
        let tr = PhoneticTransliterator;
        let dict = Dict::embedded();

        // Contextual `y`, `o` after vowel, `w` glide, intervocalic `ng`, official Avro `OI`/`OU`
        assert_eq!(tr.transliterate("hoy"), "হয়");
        assert_eq!(tr.transliterate("somoy"), "সময়");
        assert_eq!(tr.transliterate("priyo"), "প্রিয়");
        assert_eq!(tr.transliterate("khao"), "খাও");
        assert_eq!(tr.transliterate("khawa"), "খাওয়া");
        assert_eq!(tr.transliterate("howa"), "হওয়া");
        assert_eq!(tr.transliterate("rongin"), "রঙিন");
        assert_eq!(tr.transliterate("bangali"), "বাঙালি");
        assert_eq!(tr.transliterate("bOIshakh"), "বৈশাখ");
        assert_eq!(tr.transliterate("nOUka"), "নৌকা");
        assert_eq!(tr.transliterate("boi"), "বই");
        assert_eq!(tr.transliterate("bou"), "বউ");

        // Casual lowercase `boishakh`/`nouka` still lift `বৈশাখ`/`নৌকা` via dictionary variants
        assert_eq!(
            dict_cands(&tr, "boishakh", &dict, 5)
                .first()
                .map(String::as_str),
            Some("বৈশাখ")
        );
        assert_eq!(
            dict_cands(&tr, "nouka", &dict, 5)
                .first()
                .map(String::as_str),
            Some("নৌকা")
        );
        assert_eq!(
            dict_cands(&tr, "boi", &dict, 5).first().map(String::as_str),
            Some("বই")
        );
        assert_eq!(
            dict_cands(&tr, "bou", &dict, 5).first().map(String::as_str),
            Some("বউ")
        );

        // Multi-site Reph + shortcuts + productive suffix synthesis
        assert_eq!(
            dict_cands(&tr, "kormokorta", &dict, 5)
                .first()
                .map(String::as_str),
            Some("কর্মকর্তা")
        );
        assert_eq!(
            dict_cands(&tr, "durniti", &dict, 5)
                .first()
                .map(String::as_str),
            Some("দুর্নীতি")
        );
        assert_eq!(
            dict_cands(&tr, "gyan", &dict, 5)
                .first()
                .map(String::as_str),
            Some("জ্ঞান")
        );
        assert_eq!(
            dict_cands(&tr, "byakoron", &dict, 5)
                .first()
                .map(String::as_str),
            Some("ব্যাকরণ")
        );
        assert!(dict_cands(&tr, "somossagulo", &dict, 5).contains(&"সমস্যাগুলো".to_owned()));
    }

    #[test]
    fn official_avro_pdf_parity_rules_and_conjuncts() {
        let tr = PhoneticTransliterator;

        // Rule 1 & Special vowel rules (PDF pp. 3-5)
        assert_eq!(tr.transliterate("onek"), "অনেক");
        assert_eq!(tr.transliterate("omor"), "অমর");
        assert_eq!(tr.transliterate("amar"), "আমার");
        assert_eq!(tr.transliterate("iti"), "ইতি");
        assert_eq!(tr.transliterate("Igol"), "ঈগল");
        assert_eq!(tr.transliterate("eegol"), "ঈগল");
        assert_eq!(tr.transliterate("ujan"), "উজান");
        assert_eq!(tr.transliterate("oojan"), "উজান");
        assert_eq!(tr.transliterate("Unocollish"), "ঊনচল্লিশ");
        assert_eq!(tr.transliterate("rriju"), "ঋজু");
        assert_eq!(tr.transliterate("grriho"), "গৃহ");
        assert_eq!(tr.transliterate("OIrabot"), "ঐরাবত");
        assert_eq!(tr.transliterate("kOI"), "কৈ");
        assert_eq!(tr.transliterate("OtoprOto"), "ওতপ্রোত");
        assert_eq!(tr.transliterate("OUpodeshik"), "ঔপদেশিক");
        assert_eq!(tr.transliterate("bOU"), "বৌ");
        assert_eq!(tr.transliterate("ek`i"), "একই");
        assert_eq!(tr.transliterate("`o `a `i `I"), "অ আ ই ঈ");
        assert_eq!(
            tr.transliterate("o` a` i` I` e` OI` O` OU` rri`"),
            " া ি ী ে ৈ ো ৌ ৃ"
        );

        // Case-insensitive non-special capitals & q->ক (PDF + Avro 5)
        assert_eq!(tr.transliterate("Amar"), "আমার");
        assert_eq!(tr.transliterate("Bangladesh"), "বাংলাদেশ");
        assert_eq!(tr.transliterate("Khulna"), "খুলনা");
        assert_eq!(tr.transliterate("Kolkata"), "কল\u{09CD}কাতা");
        assert_eq!(
            dict_cands(&tr, "Kolkata", &Dict::embedded(), 5)
                .first()
                .map(String::as_str),
            Some("কলকাতা")
        );
        assert_eq!(tr.transliterate("Feni Pabna GOpal"), "ফেনি পাবনা গোপাল");
        assert_eq!(
            dict_cands(&tr, "Gopal", &Dict::embedded(), 5)
                .first()
                .map(String::as_str),
            Some("গোপাল")
        );
        assert_eq!(
            dict_cands(&tr, "kinte", &Dict::embedded(), 5)
                .first()
                .map(String::as_str),
            Some("কিনতে")
        );
        assert_eq!(
            dict_cands(&tr, "ekTa", &Dict::embedded(), 5)
                .first()
                .map(String::as_str),
            Some("একটা")
        );
        assert_eq!(tr.transliterate("qurani Q"), "কুরানি ক");

        // Rule 2 & 3 Consonants, z/Z/J/c/ch/y/Y/w/t`` (PDF pp. 6-8)
        assert_eq!(tr.transliterate("caca"), "চাচা");
        assert_eq!(tr.transliterate("chobi"), "ছবি");
        assert_eq!(tr.transliterate("ache"), "আছে");
        assert_eq!(tr.transliterate("mach"), "মাছ");
        assert_eq!(tr.transliterate("zodi"), "যদি");
        assert_eq!(tr.transliterate("J"), "\u{099C}\u{09BC}");
        assert_eq!(tr.transliterate("yahoo"), "ইয\u{09BC}াহু");
        assert_eq!(tr.transliterate("Ya"), "য\u{09BC}া");
        assert_eq!(tr.transliterate("samia"), "সামিয\u{09BC}া");
        assert_eq!(tr.transliterate("t``"), "ৎ");
        assert_eq!(tr.transliterate("hoThat``"), "হঠাৎ");
        assert_eq!(tr.transliterate("bishwo"), "বিশ্ব");
        assert_eq!(tr.transliterate("udwayI"), "উদ্বায\u{09BC}ী");
        assert_eq!(tr.transliterate("ambia"), "আম্বিয\u{09BC}া");
        assert_eq!(tr.transliterate("balb"), "বাল্ব");
        assert_eq!(tr.transliterate("wajib"), "ওয়াজিব");
        assert_eq!(tr.transliterate("bybohar"), "ব্যবহার");
        assert_eq!(tr.transliterate("aZDmin"), "অ্যাডমিন");
        assert_eq!(tr.transliterate("aZromeTik"), "অ্যারমেটিক");
        assert_eq!(tr.transliterate("aZrOmeTik"), "অ্যারোমেটিক");
        assert_eq!(tr.transliterate("prosonno"), "প্রসন্ন");
        assert_eq!(tr.transliterate("podma"), "পদ্মা");
        assert_eq!(tr.transliterate("orrko"), "অর্ক");
        assert_eq!(tr.transliterate("arrtonad"), "আর্তনাদ");
        assert_eq!(tr.transliterate("orrthohIn"), "অর্থহীন");
        assert_eq!(tr.transliterate("$ . .` : :`"), "৳ । . ঃ :");

        // Rule 4 & Pages 14-17 Conjuncts
        assert_eq!(tr.transliterate("okkhor"), "অক্ষর");
        assert_eq!(tr.transliterate("brahmoN"), "ব্রাহ্মণ");
        assert_eq!(tr.transliterate("onto"), "অন্ত");
        assert_eq!(tr.transliterate("biggo"), "বিজ্ঞ");
        assert_eq!(tr.transliterate("sombol"), "সম্বল");
        assert_eq!(tr.transliterate("ag`lano"), "আগলান");
        assert_eq!(tr.transliterate("ag`lanO"), "আগলানো");
        assert!(tr
            .candidates("ag`lano", &Dict::embedded(), 5)
            .contains(&"আগলানো".to_owned()));
        assert_eq!(tr.transliterate("ek`Ta"), "একটা");
        assert_eq!(tr.transliterate("am`ra"), "আমরা");
        assert_eq!(tr.transliterate("glOb"), "গ্লোব");
        assert_eq!(tr.transliterate("okTOpas"), "অক্টোপাস");

        // Full PDF Table Sample across all cluster groups (pages 14-17)
        for (roman, bn) in [
            ("kk", "ক্ক"),
            ("kT", "ক্ট"),
            ("kt", "ক্ত"),
            ("ktr", "ক্ত্র"),
            ("kw", "ক্ব"),
            ("km", "ক্ম"),
            ("ky", "ক্য"),
            ("kr", "ক্র"),
            ("kl", "ক্ল"),
            ("kkh", "ক্ষ"),
            ("kx", "ক্ষ"),
            ("kkhw", "ক্ষ্ব"),
            ("kkhN", "ক্ষ্ণ"),
            ("kkhm", "ক্ষ্ম"),
            ("kkhy", "ক্ষ্য"),
            ("ks", "ক্স"),
            ("khy", "খ্য"),
            ("khr", "খ্র"),
            ("gN", "গ্ণ"),
            ("gdh", "গ্ধ"),
            ("gn", "গ্ন"),
            ("gny", "গ্ন্য"),
            ("gw", "গ্ব"),
            ("gm", "গ্ম"),
            ("gy", "গ্য"),
            ("gr", "গ্র"),
            ("gl", "গ্ল"),
            ("ghn", "ঘ্ন"),
            ("ghy", "ঘ্য"),
            ("ghr", "ঘ্র"),
            ("nk", "ঙ্ক"),
            ("Ngk", "ঙ্ক"),
            ("Ngkkh", "ঙ্ক্ষ"),
            ("Ngkh", "ঙ্খ"),
            ("Ngg", "ঙ্গ"),
            ("Nggy", "ঙ্গ্য"),
            ("Nggh", "ঙ্ঘ"),
            ("Ngghr", "ঙ্ঘ্র"),
            ("Ngm", "ঙ্ম"),
            ("cc", "চ্চ"),
            ("cch", "চ্ছ"),
            ("cchw", "চ্ছ্ব"),
            ("cchr", "চ্ছ্র"),
            ("cNG", "চ্ঞ"),
            ("cy", "চ্য"),
            ("jj", "জ্জ"),
            ("jjw", "জ্জ্ব"),
            ("jjh", "জ্ঝ"),
            ("gg", "জ্ঞ"),
            ("jNG", "জ্ঞ"),
            ("jw", "জ্ব"),
            ("jy", "জ্য"),
            ("jr", "জ্র"),
            ("nc", "ঞ্চ"),
            ("nch", "ঞ্ছ"),
            ("nj", "ঞ্জ"),
            ("njh", "ঞ্ঝ"),
            ("TT", "ট্ট"),
            ("Tw", "ট্ব"),
            ("Tm", "ট্ম"),
            ("Ty", "ট্য"),
            ("Tr", "ট্র"),
            ("DD", "ড্ড"),
            ("Dy", "ড্য"),
            ("Dr", "ড্র"),
            ("Dhy", "ঢ্য"),
            ("Dhr", "ঢ্র"),
            ("NT", "ণ্ট"),
            ("NTh", "ণ্ঠ"),
            ("ND", "ণ্ড"),
            ("NDr", "ণ্ড্র"),
            ("NDh", "ণ্ঢ"),
            ("Nn", "ণ্ণ"),
            ("Nw", "ণ্ব"),
            ("Nm", "ণ্ম"),
            ("Ny", "ণ্য"),
            ("tt", "ত্ত"),
            ("ttw", "ত্ত্ব"),
            ("tth", "ত্থ"),
            ("tn", "ত্ন"),
            ("tw", "ত্ব"),
            ("tm", "ত্ম"),
            ("tmy", "ত্ম্য"),
            ("ty", "ত্য"),
            ("tr", "ত্র"),
            ("thw", "থ্ব"),
            ("thy", "থ্য"),
            ("thr", "থ্র"),
            ("dg", "দ্গ"),
            ("dgh", "দ্ঘ"),
            ("dd", "দ্দ"),
            ("ddw", "দ্দ্ব"),
            ("ddh", "দ্ধ"),
            ("dw", "দ্ব"),
            ("dv", "দ্ভ"),
            ("dbh", "দ্ভ"),
            ("dm", "দ্ম"),
            ("dy", "দ্য"),
            ("dr", "দ্র"),
            ("dhn", "ধ্ন"),
            ("dhw", "ধ্ব"),
            ("dhm", "ধ্ম"),
            ("dhy", "ধ্য"),
            ("dhr", "ধ্র"),
            ("nT", "ন্ট"),
            ("nTh", "ন্ঠ"),
            ("nD", "ন্ড"),
            ("nt", "ন্ত"),
            ("ntw", "ন্ত্ব"),
            ("ntr", "ন্ত্র"),
            ("nth", "ন্থ"),
            ("nd", "ন্দ"),
            ("ndw", "ন্দ্ব"),
            ("ndr", "ন্দ্র"),
            ("ndh", "ন্ধ"),
            ("ndhr", "ন্ধ্র"),
            ("nn", "ন্ন"),
            ("nw", "ন্ব"),
            ("nm", "ন্ম"),
            ("ny", "ন্য"),
            ("ns", "ন্স"),
            ("pT", "প্ট"),
            ("pt", "প্ত"),
            ("pn", "প্ন"),
            ("pp", "প্প"),
            ("py", "প্য"),
            ("pr", "প্র"),
            ("pl", "প্ল"),
            ("ps", "প্স"),
            ("fr", "ফ্র"),
            ("fl", "ফ্ল"),
            ("bj", "ব্জ"),
            ("bd", "ব্দ"),
            ("bdh", "ব্ধ"),
            ("bb", "ব্ব"),
            ("by", "ব্য"),
            ("br", "ব্র"),
            ("bl", "ব্ল"),
            ("vy", "ভ্য"),
            ("vr", "ভ্র"),
            ("vl", "ভ্ল"),
            ("mth", "ম্থ"),
            ("mn", "ম্ন"),
            ("mp", "ম্প"),
            ("mpr", "ম্প্র"),
            ("mf", "ম্ফ"),
            ("mb", "ম্ব"),
            ("mv", "ম্ভ"),
            ("mvr", "ম্ভ্র"),
            ("mm", "ম্ম"),
            ("my", "ম্য"),
            ("mr", "ম্র"),
            ("ml", "ম্ল"),
            ("zy", "য্য"),
            ("lk", "ল্ক"),
            ("lg", "ল্গ"),
            ("lT", "ল্ট"),
            ("lD", "ল্ড"),
            ("ldh", "ল্ধ"),
            ("lp", "ল্প"),
            ("lb", "ল্ব"),
            ("lv", "ল্ভ"),
            ("lm", "ল্ম"),
            ("ly", "ল্য"),
            ("ll", "ল্ল"),
            ("shc", "শ্চ"),
            ("Sc", "শ্চ"),
            ("shch", "শ্ছ"),
            ("Sch", "শ্ছ"),
            ("sht", "শ্ত"),
            ("shn", "শ্ন"),
            ("shw", "শ্ব"),
            ("shm", "শ্ম"),
            ("shy", "শ্য"),
            ("shr", "শ্র"),
            ("shl", "শ্ল"),
            ("Shk", "ষ্ক"),
            ("Shkr", "ষ্ক্র"),
            ("ShT", "ষ্ট"),
            ("ShTr", "ষ্ট্র"),
            ("ShTh", "ষ্ঠ"),
            ("ShThy", "ষ্ঠ্য"),
            ("ShN", "ষ্ণ"),
            ("Shp", "ষ্প"),
            ("Shpr", "ষ্প্র"),
            ("Shph", "ষ্ফ"),
            ("Shw", "ষ্ব"),
            ("Shm", "ষ্ম"),
            ("sk", "স্ক"),
            ("skr", "স্ক্র"),
            ("sT", "স্ট"),
            ("sTr", "স্ট্র"),
            ("skh", "স্খ"),
            ("st", "স্ত"),
            ("stw", "স্ত্ব"),
            ("sty", "স্ত্য"),
            ("sth", "স্থ"),
            ("sthy", "স্থ্য"),
            ("sn", "স্ন"),
            ("sp", "স্প"),
            ("sf", "স্ফ"),
            ("sw", "স্ব"),
            ("sm", "স্ম"),
            ("sy", "স্য"),
            ("sr", "স্র"),
            ("sl", "স্ল"),
            ("skl", "স্ক্ল"),
            ("hN", "হ্ণ"),
            ("hn", "হ্ন"),
            ("hw", "হ্ব"),
            ("hm", "হ্ম"),
            ("hy", "হ্য"),
            ("hr", "হ্র"),
            ("hl", "হ্ল"),
            ("hrri", "হৃ"),
            ("rrky", "র্ক্য"),
            ("ucchrito", "উচ্ছ্রিত"),
            ("bighno", "বিঘ্ন"),
            ("prrithwI", "পৃথ্বী"),
            // Additional PDF pp. 14-17 alias coverage
            ("kZ", "ক্য"),
            ("kxw", "ক্ষ্ব"),
            ("kxN", "ক্ষ্ণ"),
            ("kxm", "ক্ষ্ম"),
            ("kxy", "ক্ষ্য"),
            ("kxZ", "ক্ষ্য"),
            ("gny", "গ্ন্য"),
            ("gnZ", "গ্ন্য"),
            ("Ngky", "ঙ্ক্য"),
            ("Ngkx", "ঙ্ক্ষ"),
            ("NggZ", "ঙ্গ্য"),
            ("Ngghy", "ঙ্ঘ্য"),
            ("NGc", "ঞ্চ"),
            ("NGch", "ঞ্ছ"),
            ("NGj", "ঞ্জ"),
            ("NGjh", "ঞ্ঝ"),
            ("phr", "ফ্র"),
            ("phl", "ফ্ল"),
            ("bhr", "ভ্র"),
            ("bhl", "ভ্ল"),
            ("mph", "ম্ফ"),
            ("mw", "ম্ব"),
            ("mbh", "ম্ভ"),
            ("mbhr", "ম্ভ্র"),
            ("lw", "ল্ব"),
            ("lbh", "ল্ভ"),
            ("Sc", "শ্চ"),
            ("Sch", "শ্ছ"),
            ("St", "শ্ত"),
            ("Sn", "শ্ন"),
            ("Sw", "শ্ব"),
            ("Sm", "শ্ম"),
            ("Sy", "শ্য"),
            ("SZ", "শ্য"),
            ("Sr", "শ্র"),
            ("Sl", "শ্ল"),
            ("ShTZ", "ষ্ট্য"),
            ("ShThZ", "ষ্ঠ্য"),
            ("Shf", "ষ্ফ"),
            ("stZ", "স্ত্য"),
            ("sthZ", "স্থ্য"),
            ("hZ", "হ্য"),
            // Reph before y/w/Z, ZWJ `র‍্য`, non-greedy ng*, strict `t'`, and `baZ`/`kaZ` safety
            ("arryo", "আর্য"),
            ("karryo", "কার্য"),
            ("surryo", "সুর্য"),
            ("arrw", "আর্ব"),
            ("rrZ", "র্য"),
            ("rZab", "র\u{200D}\u{09CD}\u{09AF}াব"),
            ("rZom", "র\u{200D}\u{09CD}\u{09AF}ম"),
            ("ngk", "ংক"),
            ("ngkh", "ংখ"),
            ("ngkkh", "ংক্ষ"),
            ("ngg", "ংগ"),
            ("nggh", "ংঘ"),
            ("nng", "নং"),
            ("t'", "ত'"),
            ("baZ", "ব্যা"),
            ("kaZ", "ক্যা"),
            ("baZTa", "ব্যাটা"),
            // raZ ZWJ, r-phala + y/Z dictionary parity, explicit ,, before y/w/Z, and collision-free conjuncts
            ("raZ", "র\u{200D}\u{09CD}\u{09AF}\u{09BE}"),
            ("braZ", "ব্র্যা"),
            ("brZanD", "ব্র্যান্ড"),
            ("prZakTis", "প্র্যাক্টিস"),
            ("TrZak", "ট্র্যাক"),
            ("grZanD", "গ্র্যান্ড"),
            ("bry", "ব্র্য"),
            ("Try", "ট্র্য"),
            ("gry", "গ্র্য"),
            ("dry", "দ্র্য"),
            ("try", "ত্র্য"),
            ("kry", "ক্র্য"),
            ("pry", "প্র্য"),
            ("daridryo", "দারিদ্র্য"),
            ("bOIcitryo", "বৈচিত্র্য"),
            ("k,,Z", "ক্য"),
            ("d,,Z", "দ্য"),
            ("b,,Z", "ব্য"),
            ("t,,Z", "ত্য"),
            ("r,,Z", "র্য"),
            ("m,,y", "ম্য"),
            ("r,,y", "র্য"),
            ("k,,w", "ক্ব"),
            ("m,,w", "ম্ব"),
            ("k,,a", "ক্আ"),
            ("k,,", "ক্"),
            ("chya", "ছ্যা"),
            ("cchy", "চ্ছ্য"),
            ("shchy", "শ্ছ্য"),
            ("nchy", "ঞ্ছ্য"),
            ("jhya^Ta", "ঝ্যাঁটা"),
            ("ggy", "জ্ঞ্য"),
            ("jNGy", "জ্ঞ্য"),
            ("ggw", "জ্ঞ্ব"),
            ("jNGw", "জ্ঞ্ব"),
            ("cNGy", "চ্ঞ্য"),
            ("ShThr", "ষ্ঠ্র"),
            ("ekdin", "একদিন"),
            ("Dolfin", "ডলফিন"),
            ("nIlfamarI", "নীলফামারী"),
            ("choy", "ছয়"),
        ] {
            assert_eq!(tr.transliterate(roman), bn, "failed for cluster `{roman}`");
        }

        // Shift+J Jo+Nukta toggle (Avro 5 PDF p. 11)
        let plain_j = PhoneticOptions {
            jo_nukta_shift_j: false,
            ..PhoneticOptions::default()
        };
        assert_eq!(tr.transliterate_with_options("J", plain_j), "জ");
        assert_eq!(tr.transliterate_with_options("Ja", plain_j), "জা");
        assert_eq!(tr.transliterate("J"), "\u{099C}\u{09BC}");

        // Dictionary ranking on non-greedy ng* inputs & clean-room `sir` shortcut
        let dict = Dict::embedded();
        assert_eq!(
            dict_cands(&tr, "songkha", &dict, 5)
                .first()
                .map(String::as_str),
            Some("সংখ্যা")
        );
        assert_eq!(
            dict_cands(&tr, "songkhyok", &dict, 5)
                .first()
                .map(String::as_str),
            Some("সংখ্যক")
        );
        let ongko = dict_cands(&tr, "ongko", &dict, 5);
        assert!(ongko.iter().any(|c| c == "অঙ্ক"), "got {ongko:?}");
        assert!(ongko.iter().any(|c| c == "অংক"), "got {ongko:?}");
        assert_eq!(
            dict_cands(&tr, "bongo", &dict, 5)
                .first()
                .map(String::as_str),
            Some("বঙ্গ")
        );
        assert_eq!(
            dict_cands(&tr, "sir", &dict, 5).first().map(String::as_str),
            Some("স্যার")
        );
        assert_eq!(
            tr.candidates_with_options("sir", &dict, 5, plain_j_char_mode())
                .first()
                .map(String::as_str),
            Some("সির")
        );
        // `ল্ফ` stays out of auto-conjunct (protects `ডলফিন`/`নীলফামারী`) but beam surfaces `উল্ফ`/`শেল্ফ`.
        let ulf = dict_cands(&tr, "ulf", &dict, 5);
        assert!(ulf.iter().any(|c| c == "উল্ফ"), "got {ulf:?}");
        let shelf = dict_cands(&tr, "shelf", &dict, 5);
        assert!(shelf.iter().any(|c| c == "শেল্ফ"), "got {shelf:?}");
        assert_eq!(
            dict_cands(&tr, "ekdin", &dict, 5)
                .first()
                .map(String::as_str),
            Some("একদিন")
        );
        assert_eq!(
            dict_cands(&tr, "dolfin", &dict, 5)
                .first()
                .map(String::as_str),
            Some("ডলফিন")
        );
        assert_eq!(
            dict_cands(&tr, "brZanD", &dict, 5)
                .first()
                .map(String::as_str),
            Some("ব্র্যান্ড")
        );
        assert_eq!(
            dict_cands(&tr, "daridryo", &dict, 5)
                .first()
                .map(String::as_str),
            Some("দারিদ্র্য")
        );
        assert!(tr
            .candidates("prZakTis", &dict, 5)
            .iter()
            .any(|c| c == "প্র্যাকটিস"));
    }

    fn plain_j_char_mode() -> PhoneticOptions {
        PhoneticOptions {
            character_mode_default: true,
            ..PhoneticOptions::default()
        }
    }

    #[test]
    fn bucketed_rule_lookup_matches_linear_scan_exactly() {
        fn linear_ref(slice: &str, state: PrevState) -> Option<(&'static Rule, usize)> {
            for rule in PHONETIC_RULES {
                if slice.starts_with(rule.pattern) {
                    if matches!(rule.action, Action::ContextualAZ)
                        && !matches!(state, PrevState::WordStart | PrevState::Other)
                    {
                        continue;
                    }
                    if matches!(rule.action, Action::Reph)
                        && slice.as_bytes().get(2).is_some_and(|&b| is_ascii_vowel(b))
                    {
                        continue;
                    }
                    return Some((rule, rule.pattern.len()));
                }
            }
            None
        }

        let states = [
            PrevState::WordStart,
            PrevState::AfterConsonant('ক'),
            PrevState::AfterReph,
            PrevState::AfterExplicitHasanta,
            PrevState::AfterInherentO,
            PrevState::AfterVowel,
            PrevState::Other,
        ];
        for rule in PHONETIC_RULES {
            assert!(!rule.pattern.is_empty() && rule.pattern.is_ascii());
            for suffix in ["", "a", "k", "x"] {
                let sample = format!("{}{suffix}", rule.pattern);
                for &st in &states {
                    let fast = match_longest_rule(&sample, st).map(|(r, len)| (r.pattern, len));
                    let expected = linear_ref(&sample, st).map(|(r, len)| (r.pattern, len));
                    assert_eq!(fast, expected, "mismatch for {sample:?} in state {st:?}");
                }
            }
        }
    }
}
