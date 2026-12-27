//! Bounded Roman-space typo recovery (transpositions, key-bounce dedup, dropped vowels).
//!
//! Invoked strictly as a fallback when exact and FST-guided phonetic beam hits are empty
//! or low-frequency, keeping zero overhead on clean typing and respecting Avro explicit locks.

use std::collections::HashSet;

const MAX_TYPO_CANDIDATES: usize = 20;

/// Generates bounded Roman-space typo-corrected spellings for `raw_ascii`.
pub(crate) fn generate_roman_typos(raw_ascii: &str) -> Vec<(String, f32)> {
    let len = raw_ascii.len();
    if !(4..=20).contains(&len) || !raw_ascii.bytes().all(|b| b.is_ascii_alphabetic()) {
        return Vec::new();
    }

    let mut out: Vec<(String, f32)> = Vec::with_capacity(MAX_TYPO_CANDIDATES);
    let mut seen: HashSet<String> = HashSet::new();
    seen.insert(raw_ascii.to_owned());

    let push = |out: &mut Vec<(String, f32)>, seen: &mut HashSet<String>, s: String, cost: f32| {
        if out.len() < MAX_TYPO_CANDIDATES && seen.insert(s.clone()) {
            out.push((s, cost));
        }
    };

    // Never rewrite explicit Avro `rri` / `rr` (Reph) / `ee` / `oo` markers as typos.
    if raw_ascii.contains("rri")
        || raw_ascii.contains("ee")
        || raw_ascii.contains("oo")
        || raw_ascii.contains("OI")
        || raw_ascii.contains("OU")
    {
        return Vec::new();
    }

    let bytes = raw_ascii.as_bytes();

    // 1. Key-bounce duplicate collapse: word-final bounces (`amarr` -> `amar`, `banglaa` -> `bangla`,
    //    `kemonn` -> `kemon`) are cheaper than medial geminates (`sonni`, `munni`, `rabbi`), which
    //    are frequently intentional Bengali conjuncts or proper names.
    for i in 0..bytes.len().saturating_sub(1) {
        if bytes[i].eq_ignore_ascii_case(&bytes[i + 1]) {
            let mut dedup = String::with_capacity(len - 1);
            dedup.push_str(&raw_ascii[..i]);
            dedup.push_str(&raw_ascii[i + 1..]);
            let cost = if i + 2 == bytes.len() { 0.32 } else { 0.42 };
            push(&mut out, &mut seen, dedup, cost);
        }
    }

    // 2. Adjacent character transpositions (`bnagla` -> `bangla`, `shadhni` -> `shadhin`, `manuhs` -> `manush`).
    for i in 0..bytes.len().saturating_sub(1) {
        if bytes[i] == bytes[i + 1] {
            continue;
        }
        let mut swapped = bytes.to_vec();
        swapped.swap(i, i + 1);
        if let Ok(s) = String::from_utf8(swapped) {
            push(&mut out, &mut seen, s, 0.42);
        }
    }

    // 3. Single dropped vowel insertion between consecutive consonants (`bngla` -> `bangla`).
    let mut vowel_probes = 0usize;
    for i in 0..bytes.len().saturating_sub(1) {
        if vowel_probes >= 6 {
            break;
        }
        if !is_vowel(bytes[i]) && !is_vowel(bytes[i + 1]) {
            for v in ['a', 'i', 'o'] {
                if out.len() >= MAX_TYPO_CANDIDATES || vowel_probes >= 6 {
                    break;
                }
                let mut inserted = String::with_capacity(len + 1);
                inserted.push_str(&raw_ascii[..=i]);
                inserted.push(v);
                inserted.push_str(&raw_ascii[i + 1..]);
                push(&mut out, &mut seen, inserted, 0.48);
                vowel_probes += 1;
            }
        }
    }

    // 4. Dropped `w` in `shadh...` / `sadh...` (`shadhni` -> `swadhin`, `shadhin`).
    if let Some(rest) = raw_ascii.strip_prefix("sha") {
        push(&mut out, &mut seen, format!("swa{rest}"), 0.50);
    }

    out
}

fn is_vowel(b: u8) -> bool {
    matches!(b.to_ascii_lowercase(), b'a' | b'e' | b'i' | b'o' | b'u')
}
