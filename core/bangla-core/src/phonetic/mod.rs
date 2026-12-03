mod confusion;
mod shortcuts;
mod suffix;

pub use confusion::{
    normalize_voice_orthography, rescore_asr_sentence, rescore_asr_word, AsrSentenceRescore,
    AsrWordCorrection,
};
pub use shortcuts::builtin_shortcuts;

use std::collections::HashSet;

use unicode_normalization::UnicodeNormalization;

use crate::config::PhoneticOptions;
use crate::dict::Dict;

const HASANTA: char = '\u{09CD}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PrevState {
    WordStart,
    AfterConsonant(char),
    AfterVowel,
    Other,
}

#[derive(Debug, Clone, Copy)]
enum Action {
    Vowel { independent: char, kar: char },
    InherentO,
    Consonant(char),
    Cluster(&'static str),
    Sign(&'static str),
    ContextualNg,
    ContextualY,
    ContextualW,
    Break,
    Punct(&'static str),
}

struct Rule {
    pattern: &'static str,
    action: Action,
}

// Ordered strictly from longest `pattern` to shortest so longest-prefix match is O(rules) deterministic.
static PHONETIC_RULES: &[Rule] = &[
    // 5-char
    Rule { pattern: "chchh", action: Action::Cluster("চ্ছ") },
    // 4-char
    Rule { pattern: "shch", action: Action::Cluster("শ্চ") },
    // 3-char
    Rule { pattern: "cch", action: Action::Cluster("চ্ছ") },
    Rule { pattern: "chh", action: Action::Consonant('ছ') },
    Rule { pattern: "jjh", action: Action::Cluster("জ্ঝ") },
    Rule { pattern: "jhh", action: Action::Cluster("জ্ঝ") },
    Rule { pattern: "rri", action: Action::Vowel { independent: 'ঋ', kar: 'ৃ' } },
    Rule { pattern: "kSh", action: Action::Cluster("ক্ষ") },
    Rule { pattern: "kkh", action: Action::Cluster("ক্ষ") },
    Rule { pattern: "jNG", action: Action::Cluster("জ্ঞ") },
    Rule { pattern: "nng", action: Action::Cluster("ঙ্গ") },
    Rule { pattern: "ngg", action: Action::Cluster("ঙ্গ") },
    Rule { pattern: "ngk", action: Action::Cluster("ঙ্ক") },
    Rule { pattern: "...", action: Action::Punct("…") },
    // 2-char
    Rule { pattern: ",,", action: Action::Sign("্") },
    Rule { pattern: "..", action: Action::Punct(".") },
    Rule { pattern: "t'", action: Action::Sign("ৎ") },
    Rule { pattern: "OU", action: Action::Vowel { independent: 'ঔ', kar: 'ৌ' } },
    Rule { pattern: "ou", action: Action::Vowel { independent: 'ঔ', kar: 'ৌ' } },
    Rule { pattern: "OI", action: Action::Vowel { independent: 'ঐ', kar: 'ৈ' } },
    Rule { pattern: "oi", action: Action::Vowel { independent: 'ঐ', kar: 'ৈ' } },
    Rule { pattern: "ee", action: Action::Vowel { independent: 'ঈ', kar: 'ী' } },
    Rule { pattern: "oo", action: Action::Vowel { independent: 'উ', kar: 'ু' } },
    Rule { pattern: "kh", action: Action::Consonant('খ') },
    Rule { pattern: "gh", action: Action::Consonant('ঘ') },
    Rule { pattern: "Ng", action: Action::Consonant('ঙ') },
    Rule { pattern: "NG", action: Action::Consonant('ঞ') },
    Rule { pattern: "ch", action: Action::Consonant('চ') },
    Rule { pattern: "jh", action: Action::Consonant('ঝ') },
    Rule { pattern: "Th", action: Action::Consonant('ঠ') },
    Rule { pattern: "Dh", action: Action::Consonant('ঢ') },
    Rule { pattern: "th", action: Action::Consonant('থ') },
    Rule { pattern: "dh", action: Action::Consonant('ধ') },
    Rule { pattern: "ph", action: Action::Consonant('ফ') },
    Rule { pattern: "bh", action: Action::Consonant('ভ') },
    Rule { pattern: "sh", action: Action::Consonant('শ') },
    Rule { pattern: "Sh", action: Action::Consonant('ষ') },
    Rule { pattern: "Rh", action: Action::Consonant('\u{09DD}') },
    Rule { pattern: "ng", action: Action::ContextualNg },
    Rule { pattern: "kx", action: Action::Cluster("ক্ষ") },
    // 1-char vowels & controls
    Rule { pattern: "`", action: Action::Break },
    Rule { pattern: "^", action: Action::Sign("ঁ") },
    Rule { pattern: ":", action: Action::Sign("ঃ") },
    Rule { pattern: ".", action: Action::Punct("।") },
    Rule { pattern: "o", action: Action::InherentO },
    Rule { pattern: "O", action: Action::Vowel { independent: 'ও', kar: 'ো' } },
    Rule { pattern: "a", action: Action::Vowel { independent: 'আ', kar: 'া' } },
    Rule { pattern: "i", action: Action::Vowel { independent: 'ই', kar: 'ি' } },
    Rule { pattern: "I", action: Action::Vowel { independent: 'ঈ', kar: 'ী' } },
    Rule { pattern: "u", action: Action::Vowel { independent: 'উ', kar: 'ু' } },
    Rule { pattern: "U", action: Action::Vowel { independent: 'ঊ', kar: 'ূ' } },
    Rule { pattern: "e", action: Action::Vowel { independent: 'এ', kar: 'ে' } },
    // 1-char consonants
    Rule { pattern: "k", action: Action::Consonant('ক') },
    Rule { pattern: "g", action: Action::Consonant('গ') },
    Rule { pattern: "c", action: Action::Consonant('চ') },
    Rule { pattern: "j", action: Action::Consonant('জ') },
    Rule { pattern: "z", action: Action::Consonant('জ') },
    Rule { pattern: "T", action: Action::Consonant('ট') },
    Rule { pattern: "D", action: Action::Consonant('ড') },
    Rule { pattern: "N", action: Action::Consonant('ণ') },
    Rule { pattern: "t", action: Action::Consonant('ত') },
    Rule { pattern: "d", action: Action::Consonant('দ') },
    Rule { pattern: "n", action: Action::Consonant('ন') },
    Rule { pattern: "p", action: Action::Consonant('প') },
    Rule { pattern: "f", action: Action::Consonant('ফ') },
    Rule { pattern: "b", action: Action::Consonant('ব') },
    Rule { pattern: "v", action: Action::Consonant('ভ') },
    Rule { pattern: "m", action: Action::Consonant('ম') },
    Rule { pattern: "y", action: Action::ContextualY },
    Rule { pattern: "J", action: Action::Consonant('য') },
    Rule { pattern: "r", action: Action::Consonant('র') },
    Rule { pattern: "l", action: Action::Consonant('ল') },
    Rule { pattern: "S", action: Action::Consonant('শ') },
    Rule { pattern: "s", action: Action::Consonant('স') },
    Rule { pattern: "h", action: Action::Consonant('হ') },
    Rule { pattern: "R", action: Action::Consonant('\u{09DC}') },
    Rule { pattern: "Y", action: Action::Consonant('\u{09DF}') },
    Rule { pattern: "w", action: Action::ContextualW },
    Rule { pattern: "x", action: Action::Cluster("ক্স") },
    // Bengali digits
    Rule { pattern: "0", action: Action::Punct("০") },
    Rule { pattern: "1", action: Action::Punct("১") },
    Rule { pattern: "2", action: Action::Punct("২") },
    Rule { pattern: "3", action: Action::Punct("৩") },
    Rule { pattern: "4", action: Action::Punct("৪") },
    Rule { pattern: "5", action: Action::Punct("৫") },
    Rule { pattern: "6", action: Action::Punct("৬") },
    Rule { pattern: "7", action: Action::Punct("৭") },
    Rule { pattern: "8", action: Action::Punct("৮") },
    Rule { pattern: "9", action: Action::Punct("৯") },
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
        let mut out = String::with_capacity(input.len() * 3);
        let mut idx = 0;
        let mut state = PrevState::WordStart;

        while idx < input.len() {
            let rest = &input[idx..];
            if opts.pipe_to_dot && rest.starts_with('|') {
                out.push('.');
                state = PrevState::Other;
                idx += 1;
                continue;
            }
            if let Some((rule, matched_len)) = match_longest_rule(rest) {
                match rule.action {
                    Action::Vowel { independent, kar } => {
                        if matches!(state, PrevState::AfterConsonant(_)) {
                            out.push(kar);
                        } else {
                            out.push(independent);
                        }
                        state = PrevState::AfterVowel;
                    }
                    Action::InherentO => match state {
                        PrevState::AfterConsonant(_) if opts.auto_vowel_forming => {
                            // Inherent vowel consumed after a consonant.
                            state = PrevState::AfterVowel;
                        }
                        PrevState::AfterConsonant(_) => {
                            out.push('অ');
                            state = PrevState::AfterVowel;
                        }
                        PrevState::AfterVowel => {
                            // After another vowel, lowercase `o` represents `ও` (`খাও`, `দিও`).
                            out.push('ও');
                            state = PrevState::AfterVowel;
                        }
                        PrevState::WordStart | PrevState::Other => {
                            out.push('অ');
                            state = PrevState::AfterVowel;
                        }
                    },
                    Action::Consonant(ch) => {
                        push_consonant(&mut out, &mut state, ch);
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
                    Action::ContextualY => {
                        if matches!(state, PrevState::AfterVowel) {
                            // Post-vocalic `y` (`হয়`, `সময়`, `প্রিয়`) maps to `য়`.
                            out.push('\u{09DF}');
                            state = PrevState::AfterConsonant('\u{09DF}');
                        } else {
                            push_consonant(&mut out, &mut state, 'য');
                        }
                    }
                    Action::ContextualW => {
                        if matches!(state, PrevState::AfterVowel) {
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
                        } else {
                            push_consonant(&mut out, &mut state, 'ব');
                        }
                    }
                    Action::Cluster(cluster) => {
                        if let Some(last_ch) = cluster.chars().last() {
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
                        state = PrevState::Other;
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

    pub(crate) fn direct_dict_stem_candidates(
        &self,
        raw_ascii: &str,
        dict: &Dict,
        limit: usize,
    ) -> Vec<(String, u64)> {
        let primary = self.transliterate(raw_ascii);
        let variants = generate_phonetic_variants(self, raw_ascii, &primary);

        let mut ranked_dict: Vec<(String, u64)> = Vec::new();
        let mut seen = HashSet::new();

        for (v_idx, variant) in variants.iter().enumerate() {
            if let Some(freq) = dict.exact_freq(variant) {
                if seen.insert(variant.clone()) {
                    let bonus = if v_idx == 0 { 100 } else { 0 };
                    ranked_dict.push((variant.clone(), freq.saturating_add(bonus)));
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
    /// phonetic variants, productive suffix synthesis, and bounded FST lookup.
    pub fn candidates_with_options(
        &self,
        input: &str,
        dict: &Dict,
        limit: usize,
        opts: PhoneticOptions,
    ) -> Vec<String> {
        if input.is_empty() || limit == 0 {
            return Vec::new();
        }
        let primary = self.transliterate_with_options(input, opts);
        if !opts.dictionary_prediction {
            return vec![primary];
        }
        let variants = generate_phonetic_variants(self, input, &primary);

        let mut ranked_dict: Vec<(String, u64)> = Vec::new();
        let mut seen = HashSet::new();

        if opts.auto_correct {
            for (s_idx, shortcut) in
                shortcuts::shortcut_candidates(input, opts.case_sensitive_shortcuts)
                    .into_iter()
                    .enumerate()
            {
                let freq = dict.exact_freq(&shortcut).unwrap_or(5_000);
                if seen.insert(shortcut.clone()) {
                    // Elevate idiomatic shortcuts slightly only when matching dictionary frequency cleanly.
                    let bonus = if s_idx == 0 { 5_000 } else { 0 };
                    ranked_dict.push((shortcut, freq.saturating_add(bonus)));
                }
            }
        }

        for (v_idx, variant) in variants.iter().enumerate() {
            if let Some(freq) = dict.exact_freq(variant) {
                if seen.insert(variant.clone()) {
                    let mut bonus: u64 = if v_idx == 0 { 100 } else { 0 };
                    if opts.old_style_reph && variant.contains("র\u{09CD}") {
                        bonus = bonus.saturating_add(500);
                    }
                    ranked_dict.push((variant.clone(), freq.saturating_add(bonus)));
                }
            }
        }
        ranked_dict.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let mut final_list: Vec<String> = Vec::with_capacity(limit);
        let mut emitted = HashSet::new();

        for (word, _) in ranked_dict {
            if emitted.insert(word.clone()) {
                final_list.push(word);
            }
            if final_list.len() >= limit {
                return final_list;
            }
        }

        // If whole word missed exact dict hits, synthesize stem + productive inflectional suffix
        // (e.g., `somossagulo` -> `সমস্যা` + `গুলো` = `সমস্যাগুলো`).
        if final_list.is_empty() && opts.enable_suffix_synthesis {
            for inflected in suffix::synthesize_inflected_candidates(input, dict, self, limit) {
                if emitted.insert(inflected.clone()) {
                    final_list.push(inflected);
                }
                if final_list.len() >= limit {
                    return final_list;
                }
            }
        }

        // Keep direct phonetic rendering cleanly selectable.
        if emitted.insert(primary.clone()) {
            final_list.push(primary.clone());
        }
        if final_list.len() >= limit {
            final_list.truncate(limit);
            return final_list;
        }

        // Fill remaining slots from prefix searches across primary and top variants,
        // suffix synthesis, and bounded Levenshtein fuzzy matches.
        let mut prefix_hits = dict.prefix_matches(&primary, limit);
        for alt in variants.iter().skip(1).take(3) {
            for hit in dict.prefix_matches(alt, limit) {
                if prefix_hits.iter().all(|p| p.word != hit.word) {
                    prefix_hits.push(hit);
                }
            }
        }
        prefix_hits.sort_by(|a, b| {
            b.frequency
                .cmp(&a.frequency)
                .then_with(|| a.word.cmp(&b.word))
        });

        for cand in prefix_hits {
            if emitted.insert(cand.word.clone()) {
                final_list.push(cand.word);
            }
            if final_list.len() >= limit {
                return final_list;
            }
        }

        if opts.enable_suffix_synthesis {
            for inflected in suffix::synthesize_inflected_candidates(input, dict, self, limit) {
                if emitted.insert(inflected.clone()) {
                    final_list.push(inflected);
                }
                if final_list.len() >= limit {
                    return final_list;
                }
            }
        }

        let fuzzy_dist = opts.fuzzy_max_distance.min(2);
        if fuzzy_dist > 0 {
            for cand in dict.fuzzy_matches(&primary, fuzzy_dist.into(), limit) {
                if emitted.insert(cand.word.clone()) {
                    final_list.push(cand.word);
                }
                if final_list.len() >= limit {
                    break;
                }
            }
        }

        final_list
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
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u' | b'A' | b'E' | b'I' | b'O' | b'U')
}

fn match_longest_rule(slice: &str) -> Option<(&'static Rule, usize)> {
    for rule in PHONETIC_RULES {
        if slice.starts_with(rule.pattern) {
            return Some((rule, rule.pattern.len()));
        }
    }
    None
}

fn should_auto_conjunct(prev: char, next: char) -> bool {
    // Common productive Bengali conjuncts formed without typing explicit `,,`.
    // `র` + consonant is intentionally NOT auto-joined so `korte` -> `করতে` naturally,
    // while `reph` variants (`কর্তে`, `কর্ম`, `বর্তমান`) are handled via phonetic variants/dict.
    if prev == next
        && matches!(
            prev,
            'ক' | 'গ' | 'চ' | 'জ' | 'ট' | 'ড' | 'ত' | 'দ' | 'ন' | 'প' | 'ব' | 'ম' | 'ল' | 'স'
        )
    {
        return true;
    }

    match (prev, next) {
        // Phalas (post-consonant র, ল, য, ব, ন, ম)
        (
            'ক' | 'খ' | 'গ' | 'ঘ' | 'চ' | 'জ' | 'ট' | 'ড' | 'ত' | 'থ' | 'দ' | 'ধ' | 'প' | 'ফ'
            | 'ব' | 'ভ' | 'ম' | 'শ' | 'ষ' | 'স' | 'হ',
            'র' | 'য',
        ) => true,
        ('ক' | 'গ' | 'প' | 'ফ' | 'ব' | 'ভ' | 'ম' | 'শ' | 'স' | 'হ', 'ল') => true,
        ('ক' | 'গ' | 'চ' | 'ত' | 'দ' | 'ধ' | 'ন' | 'প' | 'ব' | 'ম' | 'ল' | 'শ' | 'স' | 'হ', 'ব') => {
            true
        }
        ('ক' | 'গ' | 'ত' | 'দ' | 'ন' | 'প' | 'ব' | 'ম' | 'ল' | 'শ' | 'ষ' | 'স' | 'হ', 'ম') => {
            true
        }
        ('গ' | 'ত' | 'দ' | 'প' | 'ম' | 'শ' | 'স' | 'হ', 'ন') => true,
        // Nasal + homorganic stops
        ('ঙ', 'ক' | 'খ' | 'গ' | 'ঘ') => true,
        ('ঞ', 'চ' | 'ছ' | 'জ' | 'ঝ') => true,
        ('ণ', 'ট' | 'ঠ' | 'ড' | 'ঢ' | 'ণ') => true,
        ('ন', 'ত' | 'থ' | 'দ' | 'ধ' | 'ট' | 'ড' | 'স') => true,
        ('ম', 'প' | 'ফ' | 'ভ') => true,
        // Sibilant + stop clusters
        ('শ', 'চ' | 'ছ') => true,
        ('ষ', 'ক' | 'ট' | 'ঠ' | 'ণ' | 'প' | 'ফ') => true,
        ('স', 'ক' | 'খ' | 'ত' | 'থ' | 'ট' | 'প' | 'ফ') => true,
        // Common stop clusters
        ('ক', 'ত' | 'ট' | 'ষ' | 'স') => true,
        ('গ', 'ধ') => true,
        ('ত', 'থ') => true,
        ('দ', 'গ' | 'ঘ' | 'ধ' | 'ভ') => true,
        ('প', 'ত' | 'ট' | 'স') => true,
        ('ব', 'জ' | 'দ' | 'ধ') => true,
        ('ল', 'ক' | 'গ' | 'ট' | 'ড' | 'প') => true,
        _ => false,
    }
}

const MAX_VARIANTS: usize = 80;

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
        ("ং", "ঙ্গ"),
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
    ];

    let snapshot = out.clone();
    for base in &snapshot {
        for (from, to) in pairs {
            if out.len() >= MAX_VARIANTS {
                break;
            }
            if base.contains(from) {
                push_variant(&mut out, &mut seen, base.replacen(from, to, 1));
                if base == primary {
                    push_variant(&mut out, &mut seen, base.replace(from, to));
                }
            }
        }
    }

    // Second bounded pass for vowel-length & sibilant disambiguation on already-mutated
    // consonant/cluster stems (e.g., `স্বাধিনতা` -> `স্বাধীনতা`, `জ্বিবন` -> `জীবন`).
    let refine_pairs: &[(&str, &str)] = &[
        ("ি", "ী"),
        ("ী", "ি"),
        ("ু", "ূ"),
        ("ূ", "ু"),
        ("শ", "ষ"),
        ("স", "শ"),
        ("শ", "স"),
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

#[cfg(test)]
mod tests {
    use super::*;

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
        let suru_cands = tr.candidates("suru", &dict, 5);
        assert_eq!(suru_cands.first().map(String::as_str), Some("শুরু"));
        let hothat_cands = tr.candidates("hothat", &dict, 5);
        assert_eq!(hothat_cands.first().map(String::as_str), Some("হঠাৎ"));
        let bhasha_cands = tr.candidates("bhasha", &dict, 5);
        assert_eq!(bhasha_cands.first().map(String::as_str), Some("ভাষা"));
        let sonar_cands = tr.candidates("sonar", &dict, 5);
        assert_eq!(sonar_cands.first().map(String::as_str), Some("সোনার"));

        // IndicCorp V2 (CC-0) expanded vocabulary & equivalence variants:
        assert_eq!(tr.candidates("dukkho", &dict, 5).first().map(String::as_str), Some("দুঃখ"));
        assert_eq!(
            tr.candidates("shadhinota", &dict, 5).first().map(String::as_str),
            Some("স্বাধীনতা")
        );
        assert_eq!(tr.candidates("shokti", &dict, 5).first().map(String::as_str), Some("শক্তি"));
        assert_eq!(tr.candidates("lalrong", &dict, 5).first().map(String::as_str), Some("লালরং"));
        assert_eq!(tr.candidates("ongshocched", &dict, 5).first().map(String::as_str), Some("অংশচ্ছেদ"));
        assert_eq!(
            tr.candidates("baRi", &dict, 5).first().map(String::as_str),
            Some("বাড\u{09BC}ি")
        );
    }

    #[test]
    fn contextual_vowels_glides_diphthongs_and_rephs_work() {
        let tr = PhoneticTransliterator;
        let dict = Dict::embedded();

        // Contextual `y`, `o` after vowel, `w` glide, intervocalic `ng`, lowercase `oi`/`ou`
        assert_eq!(tr.transliterate("hoy"), "হয়");
        assert_eq!(tr.transliterate("somoy"), "সময়");
        assert_eq!(tr.transliterate("priyo"), "প্রিয়");
        assert_eq!(tr.transliterate("khao"), "খাও");
        assert_eq!(tr.transliterate("khawa"), "খাওয়া");
        assert_eq!(tr.transliterate("howa"), "হওয়া");
        assert_eq!(tr.transliterate("rongin"), "রঙিন");
        assert_eq!(tr.transliterate("bangali"), "বাঙালি");
        assert_eq!(tr.transliterate("boishakh"), "বৈশাখ");
        assert_eq!(tr.transliterate("nouka"), "নৌকা");

        // `boi`/`bou` stay authentic alongside `boishakh`/`nouka`
        assert_eq!(tr.candidates("boi", &dict, 5).first().map(String::as_str), Some("বই"));
        assert_eq!(tr.candidates("bou", &dict, 5).first().map(String::as_str), Some("বউ"));

        // Multi-site Reph + shortcuts + productive suffix synthesis
        assert_eq!(tr.candidates("kormokorta", &dict, 5).first().map(String::as_str), Some("কর্মকর্তা"));
        assert_eq!(tr.candidates("durniti", &dict, 5).first().map(String::as_str), Some("দুর্নীতি"));
        assert_eq!(tr.candidates("gyan", &dict, 5).first().map(String::as_str), Some("জ্ঞান"));
        assert_eq!(tr.candidates("byakoron", &dict, 5).first().map(String::as_str), Some("ব্যাকরণ"));
        assert!(tr.candidates("somossagulo", &dict, 5).contains(&"সমস্যাগুলো".to_owned()));
    }
}
