//! Cost-weighted, FST-pruned Bengali phonetic variant search.
//!
//! Expands ambiguous vowel, sibilant, conjunct, Reph, `ri -> ৃ`, and casual Banglish
//! spellings in ascending phonetic edit cost while checking `Dict::has_prefix()` so
//! multi-edit spellings (`পরীক্ষামূলক`, `বিশ্ববিদ্যালয়`, `বিশ্বাস`, `ধন্যবাদ`) are
//! discovered without burning variant budget on impossible non-words.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use crate::dict::Dict;
use crate::phonetic::{is_consonant, PhoneticTransliterator, HASANTA};

const MAX_BEAM_RESULTS: usize = 96;
const MAX_POPPED_STATES: usize = 256;
const MAX_EDIT_COST: f32 = 1.65;

/// Weighted phonetic variant produced by [`expand_phonetic_variants_guided`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WeightedVariant {
    pub word: String,
    pub edit_cost: f32,
}

#[derive(Debug, Clone)]
struct BeamNode {
    word: String,
    cost: f32,
    edits: u8,
}

impl PartialEq for BeamNode {
    fn eq(&self, other: &Self) -> bool {
        self.word == other.word && (self.cost - other.cost).abs() < f32::EPSILON
    }
}

impl Eq for BeamNode {}

impl Ord for BeamNode {
    fn cmp(&self, other: &Self) -> Ordering {
        // Min-heap ordering: smallest cost popped first.
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| other.edits.cmp(&self.edits))
            .then_with(|| other.word.cmp(&self.word))
    }
}

impl PartialOrd for BeamNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Weighted single-step phonetic rewrite rules ordered roughly by naturalness.
const REWRITE_RULES: &[(&str, &str, f32)] = &[
    // Low-cost vowel length & Banglish cluster equivalences.
    ("ি", "ী", 0.12),
    ("ী", "ি", 0.12),
    ("ু", "ূ", 0.14),
    ("ূ", "ু", 0.14),
    ("\u{09CD}রি", "ৃ", 0.14),
    ("রি", "ঋ", 0.18),
    ("র\u{200D}\u{09CD}য", "র\u{09CD}য", 0.05),
    ("\u{09CD}রয", "\u{09CD}র্য", 0.14),
    ("লফ", "ল্ফ", 0.20),
    ("ছয", "ছ্য", 0.20),
    ("কদ", "ক্দ", 0.24),
    ("স", "শ", 0.16),
    ("শ", "স", 0.16),
    ("শ", "ষ", 0.18),
    ("ষ", "শ", 0.18),
    ("স", "ষ", 0.20),
    ("ষ", "স", 0.22),
    ("জ", "য", 0.18),
    ("য", "জ", 0.18),
    ("ন", "ণ", 0.18),
    ("ণ", "ন", 0.18),
    // Common Banglish digraph habits (`dhonnobad` -> `ধন্যবাদ`, `biddaloy` -> `বিদ্যালয়`, `bisswas` -> `বিশ্বাস`).
    ("ন্ন", "ন্য", 0.16),
    ("দ্দ", "দ্য", 0.16),
    ("স্স্ব", "শ্ব", 0.15),
    ("স্স", "শ্ব", 0.18),
    ("স্স", "শ", 0.20),
    ("গ্গয", "জ্ঞ", 0.15),
    ("জ্ঞয", "জ্ঞ", 0.14),
    ("জ্ঞযা", "জ্ঞ", 0.14),
    ("গ্গ", "জ্ঞ", 0.20),
    ("স্ত", "ষ্ট", 0.20),
    ("শ্ত", "ষ্ট", 0.20),
    ("শ্ত", "স্ত", 0.22),
    ("ংক", "ঙ্ক", 0.18),
    ("ংগ", "ঙ্গ", 0.18),
    ("ং", "ঙ", 0.24),
    ("ঙ", "ঙ্গ", 0.26),
    // Dental/retroflex & aspirated confusion pairs.
    ("ত", "ট", 0.24),
    ("ট", "ত", 0.24),
    ("থ", "ঠ", 0.26),
    ("ঠ", "থ", 0.26),
    ("দ", "ড", 0.26),
    ("ড", "দ", 0.26),
    ("ধ", "ঢ", 0.28),
    ("ঢ", "ধ", 0.28),
    ("র", "ড\u{09BC}", 0.22),
    ("ড\u{09BC}", "র", 0.22),
    ("ভ", "ব", 0.25),
    ("ো", "ও", 0.20),
    ("ও", "ো", 0.20),
    ("শ", "শ্ব", 0.24),
    ("স", "স্ব", 0.24),
    ("দ", "দ্ব", 0.26),
    ("ধ", "ধ্ব", 0.26),
    ("জ", "জ্ব", 0.28),
    ("ত", "ত্ব", 0.28),
    ("চ্চ", "চ্ছ", 0.24),
    ("চ", "ছ", 0.26),
    ("ছ", "চ", 0.26),
    ("উ", "ঊ", 0.24),
    ("এ", "অ্যা", 0.26),
    ("ে", "্যা", 0.28),
    ("্স", "্য", 0.24),
    ("্শ", "্য", 0.24),
    ("ক্ষ", "ঃখ", 0.30),
    ("ক্খ", "ঃখ", 0.30),
    ("খ", "খ্য", 0.28),
    ("ি", "ই", 0.24),
    ("ৈ", "ই", 0.28),
    ("ৌ", "উ", 0.28),
    ("ই", "ৈ", 0.28),
    ("উ", "ৌ", 0.28),
    ("অই", "ঐ", 0.24),
    ("অউ", "ঔ", 0.24),
];

/// Runs a bounded FST-guided best-first phonetic expansion rooted at `primary`
/// plus casual `'o' -> 'O'` seeds. Always keeps `primary` at cost `0.0`.
pub(crate) fn expand_phonetic_variants_guided(
    tr: &PhoneticTransliterator,
    dict: &Dict,
    raw_ascii: &str,
    primary: &str,
) -> Vec<WeightedVariant> {
    let mut best_cost: HashMap<String, f32> = HashMap::new();
    let mut heap: BinaryHeap<BeamNode> = BinaryHeap::new();

    let push = |heap: &mut BinaryHeap<BeamNode>,
                best_cost: &mut HashMap<String, f32>,
                word: String,
                cost: f32,
                edits: u8| {
        if word.is_empty() || cost > MAX_EDIT_COST {
            return;
        }
        let better = best_cost.get(&word).is_none_or(|&prev| cost + 1e-4 < prev);
        if better {
            best_cost.insert(word.clone(), cost);
            heap.push(BeamNode { word, cost, edits });
        }
    };

    push(&mut heap, &mut best_cost, primary.to_owned(), 0.0, 0);

    // Seed bounded `'o' -> 'O'` (`ো`) variants so `koro` -> `করো`, `proyojon` -> `প্রয়োজন` start cheap.
    if raw_ascii.contains('o') {
        let mut seeds = 0usize;
        for (idx, ch) in raw_ascii.char_indices() {
            if ch == 'o' && seeds < 5 {
                let mut mutated = String::with_capacity(raw_ascii.len());
                mutated.push_str(&raw_ascii[..idx]);
                mutated.push('O');
                mutated.push_str(&raw_ascii[idx + 1..]);
                let rendered = tr.transliterate(&mutated);
                push(&mut heap, &mut best_cost, rendered, 0.08, 1);
                seeds += 1;
            }
        }
        if raw_ascii.matches('o').count() <= 3 {
            let all_o = tr.transliterate(&raw_ascii.replace('o', "O"));
            push(&mut heap, &mut best_cost, all_o, 0.12, 1);
        }
    }

    // Seed common casual Banglish `gya` / `ggya` endings (`bisheshoggya` -> `বিশেষজ্ঞ`).
    if raw_ascii.ends_with("ggya") || raw_ascii.ends_with("gya") {
        let trimmed = raw_ascii.strip_suffix("ya").unwrap_or(raw_ascii);
        let rendered = tr.transliterate(trimmed);
        push(&mut heap, &mut best_cost, rendered, 0.12, 1);
    }

    let explicit_v = raw_ascii.bytes().any(|b| b == b'v' || b == b'V');
    let mut dict_hits: HashMap<String, f32> = HashMap::new();
    let mut popped = 0usize;

    while let Some(node) = heap.pop() {
        popped += 1;
        if popped > MAX_POPPED_STATES {
            break;
        }
        // Record exact dictionary matches as soon as popped at minimal cost.
        if dict.exact_freq(&node.word).is_some() {
            dict_hits
                .entry(node.word.clone())
                .and_modify(|prev| *prev = prev.min(node.cost))
                .or_insert(node.cost);
        }
        if node.edits >= 4 {
            continue;
        }

        let cur = node.word.as_str();

        // 1. Unjoin auto-conjuncts (`্` -> split) e.g. `debjani` -> `দেবজানি` -> `দেবযানী`.
        if cur.contains(HASANTA) {
            let mut rest = 0usize;
            while let Some(rel) = cur[rest..].find(HASANTA) {
                let abs = rest + rel;
                let mut unjoined = String::with_capacity(cur.len());
                unjoined.push_str(&cur[..abs]);
                unjoined.push_str(&cur[abs + HASANTA.len_utf8()..]);
                let next_cost = node.cost + 0.22;
                if is_promising(dict, cur, &unjoined, abs, node.edits) {
                    push(
                        &mut heap,
                        &mut best_cost,
                        unjoined,
                        next_cost,
                        node.edits + 1,
                    );
                }
                rest = abs + HASANTA.len_utf8();
            }
        }

        // 2. Final `ত` -> `ৎ` (`হঠাত` -> `হঠাৎ`).
        if let Some(stem) = cur.strip_suffix('ত') {
            let mut khanda = stem.to_owned();
            khanda.push('ৎ');
            let next_cost = node.cost + 0.14;
            if dict.exact_freq(&khanda).is_some() || dict.has_prefix(&khanda) {
                push(&mut heap, &mut best_cost, khanda, next_cost, node.edits + 1);
            }
        }

        // 3. Reph insertion (`র` + consonant -> `র্` + consonant).
        if cur.contains('র') {
            let chars: Vec<char> = cur.chars().collect();
            for i in 0..chars.len().saturating_sub(1) {
                if chars[i] == 'র' && is_consonant(chars[i + 1]) {
                    let mut reph = String::with_capacity(cur.len() + 3);
                    for (j, &c) in chars.iter().enumerate() {
                        reph.push(c);
                        if j == i {
                            reph.push(HASANTA);
                        }
                    }
                    let byte_pos = chars[..=i].iter().map(|c| c.len_utf8()).sum::<usize>();
                    if is_promising(dict, cur, &reph, byte_pos, node.edits) {
                        push(
                            &mut heap,
                            &mut best_cost,
                            reph,
                            node.cost + 0.18,
                            node.edits + 1,
                        );
                    }
                }
            }
        }

        // 4. Weighted single-site substitutions pruned by FST prefix validity.
        for &(from, to, step_cost) in REWRITE_RULES {
            if explicit_v && from == "ভ" && to == "ব" {
                continue;
            }
            let mut search_from = 0usize;
            while let Some(rel) = cur[search_from..].find(from) {
                let abs = search_from + rel;
                let mut mutated = String::with_capacity(cur.len() + to.len());
                mutated.push_str(&cur[..abs]);
                mutated.push_str(to);
                mutated.push_str(&cur[abs + from.len()..]);
                let next_cost = node.cost + step_cost;
                if next_cost <= MAX_EDIT_COST
                    && is_promising(dict, cur, &mutated, abs + to.len(), node.edits)
                {
                    push(
                        &mut heap,
                        &mut best_cost,
                        mutated,
                        next_cost,
                        node.edits + 1,
                    );
                }
                search_from = abs + from.len();
            }
        }
    }

    // Merge verified dictionary hits (prioritized) with top low-cost raw variants.
    let mut out: Vec<WeightedVariant> = dict_hits
        .into_iter()
        .map(|(word, edit_cost)| WeightedVariant { word, edit_cost })
        .collect();
    if out.iter().all(|v| v.word != primary) {
        out.push(WeightedVariant {
            word: primary.to_owned(),
            edit_cost: 0.0,
        });
    }
    out.sort_by(|a, b| {
        a.edit_cost
            .total_cmp(&b.edit_cost)
            .then_with(|| a.word.cmp(&b.word))
    });
    out.truncate(MAX_BEAM_RESULTS);
    out
}

/// Checks whether the edited prefix up through the modified character actually exists in the FST
/// (dramatically pruning dead branches while permitting multi-edit fixes past the current site).
fn is_promising(
    dict: &Dict,
    _orig: &str,
    candidate: &str,
    edit_end_byte: usize,
    edits: u8,
) -> bool {
    if dict.exact_freq(candidate).is_some() || dict.has_prefix(candidate) {
        return true;
    }
    if edits >= 3 {
        return false;
    }
    // Slice safely on a UTF-8 char boundary right after the mutated region.
    let mut boundary = edit_end_byte.min(candidate.len());
    while boundary < candidate.len() && !candidate.is_char_boundary(boundary) {
        boundary += 1;
    }
    if boundary == 0 {
        return false;
    }
    // Accept if at least the edited prefix exists in the FST trie so later sites can be repaired.
    dict.has_prefix(&candidate[..boundary])
}
