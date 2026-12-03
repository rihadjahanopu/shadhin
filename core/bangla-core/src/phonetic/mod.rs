use std::collections::HashSet;

use unicode_normalization::UnicodeNormalization;

use crate::dict::Dict;

const HASANTA: char = '\u{09CD}';

#[derive(Debug, Clone, Copy)]
enum Action {
    Vowel { independent: char, kar: char },
    InherentO,
    Consonant(char),
    Cluster(&'static str),
    Sign(&'static str),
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
    Rule { pattern: "OI", action: Action::Vowel { independent: 'ঐ', kar: 'ৈ' } },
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
    Rule { pattern: "ng", action: Action::Sign("ং") },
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
    Rule { pattern: "y", action: Action::Consonant('য') },
    Rule { pattern: "J", action: Action::Consonant('য') },
    Rule { pattern: "r", action: Action::Consonant('র') },
    Rule { pattern: "l", action: Action::Consonant('ল') },
    Rule { pattern: "S", action: Action::Consonant('শ') },
    Rule { pattern: "s", action: Action::Consonant('স') },
    Rule { pattern: "h", action: Action::Consonant('হ') },
    Rule { pattern: "R", action: Action::Consonant('\u{09DC}') },
    Rule { pattern: "Y", action: Action::Consonant('\u{09DF}') },
    Rule { pattern: "w", action: Action::Consonant('ব') },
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
    /// Converts a Romanized ASCII buffer into NFC-normalized Bengali text.
    pub fn transliterate(&self, input: &str) -> String {
        let mut out = String::with_capacity(input.len() * 3);
        let mut idx = 0;
        let mut trailing_consonant: Option<char> = None;

        while idx < input.len() {
            let rest = &input[idx..];
            if let Some((rule, matched_len)) = match_longest_rule(rest) {
                match rule.action {
                    Action::Vowel { independent, kar } => {
                        if trailing_consonant.take().is_some() {
                            out.push(kar);
                        } else {
                            out.push(independent);
                        }
                    }
                    Action::InherentO => {
                        if trailing_consonant.take().is_some() {
                            // Inherent vowel consumed after a consonant; no extra char emitted.
                        } else {
                            out.push('অ');
                        }
                    }
                    Action::Consonant(ch) => {
                        if let Some(prev) = trailing_consonant {
                            if should_auto_conjunct(prev, ch) {
                                out.push(HASANTA);
                            }
                        }
                        out.push(ch);
                        trailing_consonant = Some(ch);
                    }
                    Action::Cluster(cluster) => {
                        out.push_str(cluster);
                        trailing_consonant = cluster.chars().last();
                    }
                    Action::Sign(sign) => {
                        out.push_str(sign);
                        trailing_consonant = None;
                    }
                    Action::Break => {
                        trailing_consonant = None;
                    }
                    Action::Punct(p) => {
                        out.push_str(p);
                        trailing_consonant = None;
                    }
                }
                idx += matched_len;
            } else if let Some(ch) = rest.chars().next() {
                out.push(ch);
                trailing_consonant = None;
                idx += ch.len_utf8();
            } else {
                break;
            }
        }

        out.nfc().collect()
    }

    /// Generates ranked Bengali candidates for `input` using phonetic variants
    /// and bounded dictionary lookup.
    pub fn candidates(&self, input: &str, dict: &Dict, limit: usize) -> Vec<String> {
        if input.is_empty() || limit == 0 {
            return Vec::new();
        }
        let primary = self.transliterate(input);
        let variants = generate_phonetic_variants(self, input, &primary);

        let mut ranked_dict: Vec<(String, u64)> = Vec::new();
        let mut seen = HashSet::new();

        for (v_idx, variant) in variants.iter().enumerate() {
            if let Some(freq) = dict.exact_freq(variant) {
                if seen.insert(variant.clone()) {
                    // Slight preference for primary if frequencies tie closely.
                    let bonus = if v_idx == 0 { 100 } else { 0 };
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

        // Always keep the direct phonetic rendering easily selectable (top slot if no dict hit,
        // or right after dictionary exact phonetic-equivalent hits).
        if emitted.insert(primary.clone()) {
            final_list.push(primary.clone());
        }
        if final_list.len() >= limit {
            final_list.truncate(limit);
            return final_list;
        }

        // Fill remaining slots from prefix searches across primary and top variants,
        // then bounded Levenshtein fuzzy matches.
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

        for cand in dict.fuzzy_matches(&primary, 1, limit) {
            if emitted.insert(cand.word.clone()) {
                final_list.push(cand.word);
            }
            if final_list.len() >= limit {
                break;
            }
        }

        final_list
    }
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

    // Reph (`র` + consonant -> `র্` + consonant).
    if primary.contains('র') {
        let chars: Vec<char> = primary.chars().collect();
        for i in 0..chars.len().saturating_sub(1) {
            if chars[i] == 'র' && is_consonant(chars[i + 1]) {
                let mut reph = String::new();
                for (j, ch) in chars.iter().enumerate() {
                    reph.push(*ch);
                    if j == i {
                        reph.push(HASANTA);
                    }
                }
                push_variant(&mut out, &mut seen, reph);
                break;
            }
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
}
