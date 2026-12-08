//! Multi-signal Bengali word-guessing & next-word prediction engine combining
//! persistent frecency (`SmartCache`), bigram/trigram context, prefix matching,
//! corpus FST weights (`Dict`), and session recency/overlay priorities.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet, VecDeque};

use crate::config::PhoneticOptions;
use crate::dict::{fold_bengali_key, Dict};
use crate::smart_cache::{is_learnable_token, SmartCache};

/// High-frequency fallback Bengali next-word priors used only before personal history warms up.
const SEED_NEXT_WORD_PRIORS: &[(&str, &[&str])] = &[
    ("আমি", &["ভালো", "জানি", "আজ", "কাজ", "এখন"]),
    ("আমার", &["নাম", "বাংলাদেশ", "দেশ", "মনে", "কাজ"]),
    ("আমরা", &["সবাই", "বাংলা", "কাজ", "একসাথে"]),
    ("আপনি", &["কেমন", "কোথায়", "কবে", "কি"]),
    ("আপনার", &["নাম", "কাজ", "সাথে", "সাহায্য"]),
    ("তুমি", &["কেমন", "কোথায়", "কি", "আমার"]),
    ("তোমার", &["নাম", "কাজ", "সাথে", "জন্য"]),
    ("কেমন", &["আছেন", "আছো", "লাগছে", "হয়েছে"]),
    ("বাংলাদেশ", &["একটি", "আমাদের", "সরকার", "ক্রিকেট"]),
    ("বাংলা", &["ভাষা", "লিখতে", "সফটওয়্যার", "টাইপিং"]),
    ("ধন্যবাদ", &["সবাইকে", "আপনাকে", "ভাই", "বন্ধু"]),
    ("ভালো", &["আছি", "আছেন", "লাগছে", "হবে"]),
    ("এখন", &["আমি", "সময়", "কাজ", "থেকে"]),
    ("আজ", &["আমি", "সকালে", "রাতে", "বাংলা"]),
    ("কী", &["খবর", "করছো", "করছেন", "হয়েছে"]),
    ("কি", &["খবর", "করতে", "জানেন", "হবে"]),
];

/// Input context bundle passed to [`rank_phonetic_candidates`].
pub struct PhoneticGuessInput<'a> {
    pub raw_buffer: &'a str,
    pub base_candidates: Vec<String>,
    pub variants: &'a [String],
    pub dict: &'a Dict,
    pub cache: &'a mut SmartCache,
    pub user_dict: &'a HashMap<String, u64>,
    pub session_bigrams: &'a HashMap<(String, String), u64>,
    pub recent_picks: &'a VecDeque<String>,
    pub prev2: Option<&'a str>,
    pub prev1: Option<&'a str>,
    pub autocorrect_hit: Option<&'a str>,
    pub opts: PhoneticOptions,
    pub max_candidates: usize,
    pub now_secs: u64,
}

#[derive(Default)]
struct CandidateFeatures {
    word: String,
    is_base: bool,
    is_phonetic_exact: bool,
    base_rank: usize,
    is_exact_corpus: bool,
    is_autocorrect: bool,
    user_dict_freq: u64,
    dict_freq: u64,
    is_recent_pick: bool,
    recent_rank: usize,
}

impl CandidateFeatures {
    fn new(word: String) -> Self {
        Self {
            word,
            base_rank: usize::MAX,
            recent_rank: usize::MAX,
            ..Self::default()
        }
    }
}

/// Ranks phonetic variants alongside prefix completions, personal frecency,
/// session overrides, and 2-word context bigrams/trigrams.
pub fn rank_phonetic_candidates(mut input: PhoneticGuessInput<'_>) -> Vec<String> {
    let limit = input.max_candidates.max(1);
    let mut pool: HashMap<String, CandidateFeatures> = HashMap::new();

    for (idx, word) in input.base_candidates.drain(..).enumerate() {
        let dict_freq = if input.opts.dictionary_prediction {
            input.dict.exact_freq(&word).unwrap_or(0)
        } else {
            0
        };
        let is_phonetic_exact = input.variants.iter().any(|v| v == &word);
        let entry = pool
            .entry(word.clone())
            .or_insert_with(|| CandidateFeatures::new(word.clone()));
        entry.is_base = true;
        entry.is_phonetic_exact |= is_phonetic_exact;
        entry.base_rank = entry.base_rank.min(idx);
        entry.dict_freq = entry.dict_freq.max(dict_freq);
        if dict_freq > 0 {
            entry.is_exact_corpus = true;
        }
    }

    if let Some(hit) = input.autocorrect_hit {
        let entry = pool
            .entry(hit.to_owned())
            .or_insert_with(|| CandidateFeatures::new(hit.to_owned()));
        entry.is_autocorrect = true;
    }

    if input.opts.dictionary_prediction && !input.user_dict.is_empty() {
        for variant in input.variants {
            if let Some(&freq) = input.user_dict.get(variant) {
                let entry = pool
                    .entry(variant.clone())
                    .or_insert_with(|| CandidateFeatures::new(variant.clone()));
                entry.user_dict_freq = entry.user_dict_freq.max(freq);
                entry.is_exact_corpus = true;
            }
        }
    }

    // Prefix completions across personal learned cache and FST dictionary.
    if input.opts.dictionary_prediction && input.raw_buffer.chars().count() >= 2 {
        let mut fallback_stem: Option<String> = None;
        let variant_stems: [&str; 2] = {
            let mut it = input
                .variants
                .iter()
                .filter(|v| v.chars().count() >= 2)
                .map(String::as_str);
            [it.next().unwrap_or(""), it.next().unwrap_or("")]
        };
        if variant_stems[0].is_empty() {
            fallback_stem = pool.keys().find(|k| k.chars().count() >= 2).cloned();
        }

        for stem in variant_stems
            .into_iter()
            .filter(|s| !s.is_empty())
            .chain(fallback_stem.as_deref())
        {
            if input.opts.smart_cache_enabled {
                for (word, _) in input.cache.prefix_matches(stem, limit * 2, input.now_secs) {
                    if word == stem {
                        continue;
                    }
                    let df = input.dict.exact_freq(&word).unwrap_or(0);
                    let entry = pool
                        .entry(word.clone())
                        .or_insert_with(|| CandidateFeatures::new(word.clone()));
                    entry.dict_freq = entry.dict_freq.max(df);
                }
            }

            for dc in input.dict.prefix_matches(stem, limit) {
                if dc.word == stem {
                    continue;
                }
                let entry = pool
                    .entry(dc.word.clone())
                    .or_insert_with(|| CandidateFeatures::new(dc.word));
                entry.dict_freq = entry.dict_freq.max(dc.frequency);
            }
        }
    }

    for (r_idx, recent) in input.recent_picks.iter().enumerate() {
        if let Some(entry) = pool.get_mut(recent) {
            entry.is_recent_pick = true;
            entry.recent_rank = r_idx;
        }
    }

    let top_base_is_exact = pool
        .values()
        .any(|f| f.is_base && f.base_rank == 0 && (f.is_exact_corpus || f.user_dict_freq > 0));

    let mut scored: Vec<(CandidateFeatures, f64)> = pool
        .into_values()
        .map(|feat| {
            let s = score_phonetic_feature(&feat, top_base_is_exact, &input);
            (feat, s)
        })
        .collect();

    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.0.base_rank.cmp(&b.0.base_rank))
            .then_with(|| a.0.word.cmp(&b.0.word))
    });

    scored
        .into_iter()
        .take(limit)
        .map(|(f, _)| f.word)
        .collect()
}

fn score_phonetic_feature(
    feat: &CandidateFeatures,
    top_base_is_exact: bool,
    input: &PhoneticGuessInput<'_>,
) -> f64 {
    if feat.is_autocorrect {
        return 10_000.0;
    }

    let mut score = 0.0_f64;
    if feat.user_dict_freq > 0 {
        score += 2_000.0 + (1.0 + feat.user_dict_freq as f64).ln();
    }

    if feat.is_recent_pick {
        score += 900.0 - (feat.recent_rank as f64 * 8.0);
    }

    let personal_u = if input.opts.smart_cache_enabled {
        f64::from(input.cache.unigram_score(&feat.word, input.now_secs))
    } else {
        0.0
    };
    let mut ctx_bonus = 0.0_f64;
    if input.opts.enable_bigrams {
        if let Some(p1) = input.prev1.filter(|s| !s.is_empty()) {
            if input.opts.smart_cache_enabled {
                if let Some(p2) = input.prev2.filter(|s| !s.is_empty()) {
                    let ts = f64::from(input.cache.trigram_score(
                        p2,
                        p1,
                        &feat.word,
                        input.now_secs,
                    ));
                    if ts > 0.0 {
                        ctx_bonus += 14.0 * (1.0 + ts).ln();
                    }
                }
                let bs = f64::from(input.cache.bigram_score(p1, &feat.word, input.now_secs));
                if bs > 0.0 {
                    ctx_bonus += 9.0 * (1.0 + bs).ln();
                }
            }
            if let Some(&sess) = input
                .session_bigrams
                .get(&(p1.to_owned(), feat.word.clone()))
            {
                if sess > 0 {
                    ctx_bonus += 16.0 * (1.0 + sess as f64).ln();
                }
            }
        }
    }

    if feat.is_base && (feat.is_phonetic_exact || feat.is_exact_corpus || feat.base_rank == 0) {
        if input.opts.character_mode_default && feat.base_rank == 0 {
            score += 2_500.0;
        } else if feat.base_rank == 0 && (top_base_is_exact || feat.is_phonetic_exact) {
            score += 32.0;
        } else if feat.base_rank == 0 {
            score += 30.0;
        } else {
            score += 14.0 - (feat.base_rank as f64 * 0.9);
        }
        score += 0.65 * (1.0 + feat.dict_freq as f64).ln();
        // Do not let background word-frequency overrides hijack short single-key phonetic inputs (`v`, `d`, `T`, `kI`).
        if feat.base_rank == 0 || feat.is_recent_pick || input.raw_buffer.chars().count() >= 4 {
            score += 4.2 * (1.0 + personal_u).ln();
            score += ctx_bonus;
        }
    } else {
        // Prefix completion: strong repeated personal cache or context can rise over time,
        // while occasional learned completions stay below exact phonetic primary (`score=24`).
        let completion_base = if personal_u >= 15.0 {
            10.5
        } else if personal_u > 0.0 {
            6.5
        } else {
            3.5
        };
        score += completion_base;
        score += 0.45 * (1.0 + feat.dict_freq as f64).ln();
        score += 4.8 * (1.0 + personal_u).ln();
        score += ctx_bonus * 0.85;
        if feat.user_dict_freq == 0
            && !feat.is_recent_pick
            && !top_base_is_exact
            && personal_u < 15.0
            && ctx_bonus <= 0.0
        {
            score = score.min(22.5);
        }
    }

    score
}

/// Input context bundle passed to [`rank_fixed_completions`].
pub struct FixedGuessInput<'a> {
    pub shadow_prefix: &'a str,
    pub dict: &'a Dict,
    pub cache: &'a mut SmartCache,
    pub prev2: Option<&'a str>,
    pub prev1: Option<&'a str>,
    pub max_candidates: usize,
    pub now_secs: u64,
    pub use_cache: bool,
}

/// Computes prefix completions for a committed Fixed-layout (`Probhat`/`Jatiya`) shadow word.
pub fn rank_fixed_completions(input: FixedGuessInput<'_>) -> Vec<String> {
    let folded = fold_bengali_key(input.shadow_prefix.trim());
    let prefix = folded.as_ref();
    let max_candidates = input.max_candidates;
    if prefix.chars().count() < 2 || max_candidates == 0 {
        return Vec::new();
    }

    let mut pool: HashMap<String, (u64, f64)> = HashMap::new();
    if input.use_cache {
        for (word, f_score) in
            input
                .cache
                .prefix_matches(prefix, max_candidates * 2, input.now_secs)
        {
            if word == prefix || word.strip_prefix(prefix).is_none() {
                continue;
            }
            let df = input.dict.exact_freq(&word).unwrap_or(0);
            pool.insert(word, (df, f64::from(f_score)));
        }
    }
    for dc in input.dict.prefix_matches(prefix, max_candidates * 2) {
        if dc.word == prefix || dc.word.strip_prefix(prefix).is_none() {
            continue;
        }
        pool.entry(dc.word).or_insert((dc.frequency, 0.0));
    }

    let mut ranked: Vec<(String, f64)> = pool
        .into_iter()
        .map(|(word, (df, personal))| {
            let mut s = 0.7 * (1.0 + df as f64).ln() + 4.5 * (1.0 + personal).ln();
            if input.use_cache {
                if let Some(p1) = input.prev1.filter(|x| !x.is_empty()) {
                    s += 3.0
                        * (1.0 + f64::from(input.cache.bigram_score(p1, &word, input.now_secs)))
                            .ln();
                    if let Some(p2) = input.prev2.filter(|x| !x.is_empty()) {
                        s += 4.5
                            * (1.0
                                + f64::from(input.cache.trigram_score(
                                    p2,
                                    p1,
                                    &word,
                                    input.now_secs,
                                )))
                            .ln();
                    }
                }
            }
            (word, s)
        })
        .collect();

    ranked.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    ranked
        .into_iter()
        .take(max_candidates)
        .map(|(w, _)| w)
        .collect()
}

/// Predicts top next words right after Space using learned trigrams/bigrams and starter priors.
pub fn predict_next_words(
    prev2: Option<&str>,
    prev1: Option<&str>,
    cache: &SmartCache,
    session_bigrams: &HashMap<(String, String), u64>,
    max_candidates: usize,
    now_secs: u64,
    use_cache: bool,
) -> Vec<String> {
    let Some(p1_raw) = prev1.filter(|s| !s.trim().is_empty()) else {
        return Vec::new();
    };
    if max_candidates == 0 {
        return Vec::new();
    }
    let p1 = fold_bengali_key(p1_raw.trim()).into_owned();
    let mut scores: HashMap<String, f64> = HashMap::new();

    if use_cache {
        for (w, s) in cache.next_word_suggestions(prev2, Some(&p1), max_candidates * 2, now_secs) {
            if is_learnable_token(&w) && w != p1 {
                *scores.entry(w).or_insert(0.0) += 4.0 + f64::from(s);
            }
        }
    }

    for ((k1, k2), &cnt) in session_bigrams {
        if k1 == &p1 && cnt > 0 && k2 != &p1 && is_learnable_token(k2) {
            *scores.entry(k2.clone()).or_insert(0.0) += 5.0 * (cnt as f64);
        }
    }

    // Gentle starter fallback priors so day-1 users see helpful next words before history builds.
    let mut seen_prior = HashSet::new();
    for &(head, tails) in SEED_NEXT_WORD_PRIORS {
        if fold_bengali_key(head).as_ref() == p1 {
            for (rank, &tail) in tails.iter().enumerate() {
                let tail_folded = fold_bengali_key(tail).into_owned();
                if tail_folded != p1 && seen_prior.insert(tail_folded.clone()) {
                    scores
                        .entry(tail_folded)
                        .or_insert_with(|| 0.6 - (rank as f64 * 0.05));
                }
            }
            break;
        }
    }

    let mut ordered: Vec<(String, f64)> = scores.into_iter().collect();
    ordered.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    ordered
        .into_iter()
        .take(max_candidates)
        .map(|(w, _)| w)
        .collect()
}
