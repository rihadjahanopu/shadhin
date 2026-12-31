//! Multi-signal Bengali word-guessing & next-word prediction engine combining
//! persistent frecency (`SmartCache` `BNWC0003`), persisted `(raw, chosen)` habits,
//! bigram/trigram context, optional corpus `BigramModel` (`BNBG0001`), pronominal
//! verb-agreement & homophone cues, prefix matching, FST weights (`Dict`), and code-mix.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet, VecDeque};

use crate::config::PhoneticOptions;
use crate::dict::{fold_bengali_key, BigramModel, Dict};
use crate::phonetic::{CandidateSource, ScoredCandidate};
use crate::smart_cache::{is_learnable_token, SmartCache};
use crate::syloti::contains_syloti_nagri;

/// High-frequency clean-room Bengali next-word starter priors used before personal history warms up.
const SEED_NEXT_WORD_PRIORS: &[(&str, &[&str])] = &[
    ("আমি", &["ভালো", "জানি", "আজ", "কাজ", "এখন", "তোমাকে"]),
    ("আমার", &["নাম", "বাংলাদেশ", "দেশ", "মনে", "কাজ", "কাছে"]),
    ("আমরা", &["সবাই", "বাংলা", "কাজ", "একসাথে", "আজ"]),
    ("আমাদের", &["দেশ", "বাংলাদেশ", "কাজ", "সবার", "জীবন"]),
    ("আপনি", &["কেমন", "কোথায়", "কবে", "কি", "ভালো"]),
    ("আপনার", &["নাম", "কাজ", "সাথে", "সাহায্য", "মতামত"]),
    ("আপনারা", &["সবাই", "কেমন", "ভালো", "জানেন"]),
    ("তুমি", &["কেমন", "কোথায়", "কি", "আমার", "ভালো"]),
    ("তোমার", &["নাম", "কাজ", "সাথে", "জন্য", "কথা"]),
    ("তোমরা", &["সবাই", "কেমন", "কোথায়", "ভালো"]),
    ("তুই", &["কেমন", "কোথায়", "কি", "আমার"]),
    ("সে", &["আজ", "এখন", "ভালো", "কাজ", "বলেছে"]),
    ("তার", &["নাম", "সাথে", "জন্য", "কথা", "কাজ"]),
    ("তারা", &["সবাই", "আজ", "কাজ", "এখানে"]),
    ("কেমন", &["আছেন", "আছো", "লাগছে", "হয়েছে", "আছিস"]),
    ("বাংলাদেশ", &["একটি", "আমাদের", "সরকার", "ক্রিকেট", "স্বাধীন"]),
    ("বাংলা", &["ভাষা", "লিখতে", "সফটওয়্যার", "টাইপিং", "কিবোর্ড"]),
    ("ধন্যবাদ", &["সবাইকে", "আপনাকে", "ভাই", "বন্ধু", "তোমাকে"]),
    ("অনেক", &["ধন্যবাদ", "ভালো", "সুন্দর", "কাজ", "সমস্যা"]),
    ("শুভ", &["সকাল", "জন্মদিন", "রাত্রি", "কামনা", "সন্ধ্যা"]),
    ("ঈদ", &["মোবারক", "আসছে", "আনন্দ", "উৎসব"]),
    ("ভালো", &["আছি", "আছেন", "আছো", "লাগছে", "হবে", "বাসি"]),
    ("এখন", &["আমি", "সময়", "কাজ", "থেকে", "যাই"]),
    ("আজ", &["আমি", "সকালে", "রাতে", "বাংলা", "খুব"]),
    ("কাল", &["আমি", "সকালে", "রাতে", "দেখা", "হবে"]),
    ("কী", &["খবর", "করছো", "করছেন", "হয়েছে", "করছিস"]),
    ("কি", &["খবর", "করতে", "জানেন", "হবে", "আছেন"]),
    ("একটু", &["পরে", "সময়", "অপেক্ষা", "ভালো", "কাজ"]),
    ("খুব", &["ভালো", "সুন্দর", "কষ্ট", "দ্রুত", "সহজ"]),
    ("সবাই", &["ভালো", "কেমন", "একসাথে", "মিলে"]),
    ("কাজ", &["করি", "করছি", "করতে", "শেষ", "করো", "করেন"]),
    ("কথা", &["বলি", "বলছি", "বলা", "হবে", "মনে"]),
    ("মনে", &["হয়", "আছে", "পড়ে", "করি", "রাখবেন"]),
    ("কোথায়", &["যাচ্ছো", "যাচ্ছেন", "আছো", "আছেন", "থাকো"]),
    ("কখন", &["আসবে", "আসবেন", "যাবে", "শুরু", "হবে"]),
    ("কেন", &["এমন", "হয়েছে", "যাবে", "বলছো", "বলছেন"]),
    ("একটি", &["ভালো", "নতুন", "সুন্দর", "বড়", "ছোট"]),
    ("একটা", &["কাজ", "কথা", "ভালো", "নতুন", "জিনিস"]),
    ("নতুন", &["বছর", "কাজ", "দিন", "শুরু", "ভার্সন"]),
    ("সময়", &["হলে", "মতো", "লাগবে", "দিয়ে", "পাইনি"]),
    ("সব", &["ঠিক", "ভালো", "কাজ", "সমস্যা", "সময়"]),
    ("ঠিক", &["আছে", "হবে", "কথা", "বলেছেন", "মতো"]),
    ("সাথে", &["কথা", "দেখা", "কাজ", "আছি", "থাকবো"]),
    ("জন্য", &["ধন্যবাদ", "অনেক", "অপেক্ষা", "কাজ", "প্রস্তুত"]),
    ("দেখা", &["হবে", "যাক", "করবো", "হয়েছে"]),
    ("শুরু", &["করি", "করুন", "হয়েছে", "হবে", "করা"]),
    ("শেষ", &["হয়েছে", "হবে", "করে", "পর্যন্ত"]),
    ("ইনশাআল্লাহ", &["ভালো", "হবে", "দেখা", "সব"]),
    ("আলহামদুলিল্লাহ", &["ভালো", "সব", "ঠিক", "আমি"]),
    ("আসসালামু", &["আলাইকুম"]),
];

/// Subject person/register inferred from the recent 2-word context window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubjectRegister {
    FirstPerson,
    SecondFamiliar,
    SecondHonorific,
    SecondIntimate,
    ThirdPerson,
}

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

/// Richer input bundle accepting `ScoredCandidate` origins and an optional `BigramModel`.
pub(crate) struct ScoredGuessInput<'a> {
    pub raw_buffer: &'a str,
    pub scored_candidates: Vec<ScoredCandidate>,
    pub dict: &'a Dict,
    pub bigram_model: Option<&'a BigramModel>,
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
    source: Option<CandidateSource>,
    is_exact_primary: bool,
    edit_cost: f32,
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

/// Public wrapper keeping existing signature compatible while delegating to the blended scorer.
pub fn rank_phonetic_candidates(mut input: PhoneticGuessInput<'_>) -> Vec<String> {
    let scored_candidates = input
        .base_candidates
        .drain(..)
        .enumerate()
        .map(|(idx, word)| {
            let dict_freq = if input.opts.dictionary_prediction {
                input.dict.exact_freq(&word).unwrap_or(0)
            } else {
                0
            };
            let is_exact = input.variants.iter().any(|v| v == &word);
            ScoredCandidate {
                word,
                source: if is_exact && idx == 0 {
                    CandidateSource::ExactPrimary
                } else if is_exact {
                    CandidateSource::BeamVariant
                } else {
                    CandidateSource::Prefix
                },
                edit_cost: (idx as f32) * 0.05,
                dict_freq,
            }
        })
        .collect();

    rank_scored_phonetic_candidates(ScoredGuessInput {
        raw_buffer: input.raw_buffer,
        scored_candidates,
        dict: input.dict,
        bigram_model: None,
        cache: input.cache,
        user_dict: input.user_dict,
        session_bigrams: input.session_bigrams,
        recent_picks: input.recent_picks,
        prev2: input.prev2,
        prev1: input.prev1,
        autocorrect_hit: input.autocorrect_hit,
        opts: input.opts,
        max_candidates: input.max_candidates,
        now_secs: input.now_secs,
    })
}

/// Ranks phonetic beam/typo/inflection/code-mix candidates using personal frecency,
/// persisted `(raw, chosen)` habits, n-gram context, corpus bigram LM, and verb agreement.
pub(crate) fn rank_scored_phonetic_candidates(mut input: ScoredGuessInput<'_>) -> Vec<String> {
    let limit = input.max_candidates.max(1);
    let mut pool: HashMap<String, CandidateFeatures> =
        HashMap::with_capacity(input.scored_candidates.len().max(limit));

    for (idx, sc) in input.scored_candidates.drain(..).enumerate() {
        let is_exact_corpus = sc.dict_freq > 0;
        let is_phonetic_exact = matches!(
            sc.source,
            CandidateSource::ExactPrimary
                | CandidateSource::BeamVariant
                | CandidateSource::Shortcut
        );
        let entry = if let Some(existing) = pool.get_mut(&sc.word) {
            existing
        } else {
            let key = sc.word.clone();
            pool.entry(key)
                .or_insert_with(|| CandidateFeatures::new(sc.word))
        };
        entry.is_base = true;
        entry.source = entry.source.or(Some(sc.source));
        if sc.source == CandidateSource::ExactPrimary {
            entry.is_exact_primary = true;
        }
        entry.edit_cost = if entry.base_rank == usize::MAX {
            sc.edit_cost
        } else {
            entry.edit_cost.min(sc.edit_cost)
        };
        entry.is_phonetic_exact |= is_phonetic_exact;
        entry.base_rank = entry.base_rank.min(idx);
        entry.dict_freq = entry.dict_freq.max(sc.dict_freq);
        if is_exact_corpus {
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
        for cand_word in pool.keys().cloned().collect::<Vec<_>>() {
            if let Some(&freq) = input.user_dict.get(&cand_word) {
                if let Some(entry) = pool.get_mut(&cand_word) {
                    entry.user_dict_freq = entry.user_dict_freq.max(freq);
                    entry.is_exact_corpus = true;
                }
            }
        }
    }

    // Prefix completions across personal learned cache and FST dictionary.
    if input.opts.dictionary_prediction
        && input.raw_buffer.chars().count() >= 2
        && !pool
            .values()
            .any(|f| f.source == Some(CandidateSource::CodeMixPrimary))
    {
        let mut stems: Vec<String> = Vec::with_capacity(2);
        if let Some(primary) = pool
            .values()
            .find(|f| {
                f.source == Some(CandidateSource::ExactPrimary) && f.word.chars().count() >= 2
            })
            .map(|f| f.word.clone())
        {
            stems.push(primary);
        }
        if input.raw_buffer.contains('o') {
            let alt_o = crate::phonetic::PhoneticTransliterator
                .transliterate(&input.raw_buffer.replacen('o', "O", 1));
            if alt_o.chars().count() >= 2 && !stems.contains(&alt_o) {
                stems.push(alt_o);
            }
        }

        for stem in stems.iter().map(String::as_str) {
            if input.opts.smart_cache_enabled {
                for (word, _) in input.cache.prefix_matches(stem, limit * 2, input.now_secs) {
                    if word == stem {
                        continue;
                    }
                    let df = input.dict.exact_freq(&word).unwrap_or(0);
                    let entry = pool
                        .entry(word.clone())
                        .or_insert_with(|| CandidateFeatures::new(word));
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
    let subject_reg = if input.opts.context_agreement_ranking {
        detect_subject_register(input.prev2, input.prev1)
    } else {
        None
    };

    let mut scored: Vec<(CandidateFeatures, f64)> = pool
        .into_values()
        .map(|feat| {
            let s = score_feature(&feat, top_base_is_exact, subject_reg, &input);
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
        .filter(|(f, _)| !contains_syloti_nagri(&f.word))
        .take(limit)
        .map(|(f, _)| f.word)
        .collect()
}

fn score_feature(
    feat: &CandidateFeatures,
    top_base_is_exact: bool,
    subject_reg: Option<SubjectRegister>,
    input: &ScoredGuessInput<'_>,
) -> f64 {
    if feat.is_autocorrect {
        return 10_000.0;
    }

    if feat.source == Some(CandidateSource::CodeMixPrimary) {
        return 4_000.0;
    }
    if feat.source == Some(CandidateSource::CodeMixSecondary) {
        return 25.0;
    }

    let mut score = 0.0_f64;
    let is_exact_or_beam = feat.is_exact_primary
        || matches!(
            feat.source,
            Some(
                CandidateSource::ExactPrimary
                    | CandidateSource::BeamVariant
                    | CandidateSource::Shortcut
            )
        );
    // Restrict `user_dict` dominance to exact/beam phonetic matches so a custom word
    // never leaks through `RomanTypo`, `Prefix`, or `Fuzzy` to hijack unrelated input.
    if feat.user_dict_freq > 0 && is_exact_or_beam && !input.opts.character_mode_default {
        score += 2_000.0 + (1.0 + feat.user_dict_freq as f64).ln();
    }

    let roman_pick = if input.opts.smart_cache_enabled && input.opts.learn_roman_picks {
        f64::from(
            input
                .cache
                .roman_pick_score(input.raw_buffer, &feat.word, input.now_secs),
        )
    } else {
        0.0
    };
    // Scope habit promotion strictly to the exact `(raw_buffer, chosen_word)` pair so picking
    // `সনি` for `soni` never hijacks `sonni`, while one deliberate pick for `suru` works immediately.
    let strong_roman_habit = roman_pick >= 1.5;
    if strong_roman_habit && !input.opts.character_mode_default {
        score += 950.0 + 20.0 * (1.0 + roman_pick).ln();
    } else if roman_pick > 0.0 {
        // Gentle boost inside suggestion ordering (#2+) without hijacking #1.
        score += 2.2 * (1.0 + roman_pick).ln();
    }

    // `recent_picks` stores only the Bengali word (no Roman key), so it must NEVER hijack #1
    // across unrelated spellings (e.g., picking `সনি` for `soni` must never override `sonni`).
    let recent_tiebreak = if feat.is_recent_pick {
        (3.0 - (feat.recent_rank as f64 * 0.1)).max(0.5)
    } else {
        0.0
    };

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
                    ctx_bonus += 10.0 * (1.0 + sess as f64).ln();
                }
            }
            if let Some(bm) = input.bigram_model {
                let c_bi = f64::from(bm.bigram_score(p1, &feat.word));
                if c_bi > 0.0 {
                    ctx_bonus += 4.2 * c_bi;
                }
            }
        }
    }

    let agree_bonus = if input.opts.context_agreement_ranking {
        context_agreement_bonus(subject_reg, input.prev2, input.prev1, &feat.word)
    } else {
        0.0
    };

    let force_literal_first = input.opts.character_mode_default;
    let allow_speculative_override = input.opts.auto_apply_typo_correction || strong_roman_habit;

    if feat.is_base
        && (feat.is_exact_primary
            || feat.is_phonetic_exact
            || feat.is_exact_corpus
            || feat.source == Some(CandidateSource::Inflected)
            || feat.source == Some(CandidateSource::RomanTypo)
            || feat.base_rank == 0)
    {
        if force_literal_first && feat.is_exact_primary {
            score += 2_500.0;
        } else if feat.is_exact_primary {
            if feat.base_rank == 0 && (top_base_is_exact || feat.is_phonetic_exact) {
                score += 32.0;
            } else {
                // Always keep literal `ExactPrimary` at or above 29.0 even when `base_rank > 0`.
                score += 29.0;
            }
        } else if feat.base_rank == 0 && (top_base_is_exact || feat.is_phonetic_exact) {
            score += 32.0;
        } else if feat.base_rank == 0 {
            score += 29.0;
        } else if feat.source == Some(CandidateSource::RomanTypo) {
            if allow_speculative_override && !top_base_is_exact && feat.dict_freq >= 5_000 {
                score += 31.5 - f64::from(feat.edit_cost) * 3.0;
            } else {
                score += 27.0 - f64::from(feat.edit_cost) * 10.0;
            }
        } else if feat.source == Some(CandidateSource::Inflected) {
            score += 24.0 - (feat.base_rank as f64 * 0.4);
        } else if feat.source == Some(CandidateSource::Fuzzy) {
            score += 12.0 - f64::from(feat.edit_cost) * 8.0;
        } else {
            score += 18.0 - (feat.base_rank as f64 * 0.65) - f64::from(feat.edit_cost) * 4.0;
        }
        score += 0.65 * (1.0 + feat.dict_freq as f64).ln();

        if input.raw_buffer.chars().count() >= 2 && feat.source != Some(CandidateSource::Fuzzy) {
            score += agree_bonus;
        }
        if feat.base_rank == 0 || feat.is_recent_pick || input.raw_buffer.chars().count() >= 4 {
            score += 4.2 * (1.0 + personal_u).ln();
            score += ctx_bonus;
        } else if agree_bonus > 0.0 && input.raw_buffer.chars().count() >= 3 {
            score += ctx_bonus * 0.4;
        }
        score += recent_tiebreak;

        // Hard safety ceilings when speculative auto-replace is OFF (default):
        // no `RomanTypo` or `Fuzzy` guess may ever overtake literal `ExactPrimary` (>= 29.0).
        if !allow_speculative_override {
            match feat.source {
                Some(CandidateSource::RomanTypo) => {
                    let cap = (28.2 - f64::from(feat.edit_cost).clamp(0.0, 2.0) * 1.2).max(23.0);
                    score = score.min(cap);
                }
                Some(CandidateSource::Fuzzy) => {
                    score = score.min(20.0);
                }
                _ => {}
            }
        }
        if force_literal_first && !feat.is_exact_primary {
            score = score.min(2_400.0);
        }
    } else {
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
        score += recent_tiebreak;
        if feat.user_dict_freq == 0
            && !strong_roman_habit
            && !top_base_is_exact
            && personal_u < 15.0
            && ctx_bonus <= 0.0
        {
            score = score.min(22.5);
        } else if !allow_speculative_override && !force_literal_first {
            // Unpicked prefix completions never hijack the literal stem before finishing typing.
            score = score.min(27.5);
        }
        if force_literal_first {
            score = score.min(2_400.0);
        }
    }

    score
}

fn detect_subject_register(prev2: Option<&str>, prev1: Option<&str>) -> Option<SubjectRegister> {
    for raw in [prev2, prev1].into_iter().flatten() {
        let w = fold_bengali_key(raw.trim());
        match w.as_ref() {
            "আমি" | "আমরা" => return Some(SubjectRegister::FirstPerson),
            "তুমি" | "তোমরা" => return Some(SubjectRegister::SecondFamiliar),
            "আপনি" | "আপনারা" => return Some(SubjectRegister::SecondHonorific),
            "তুই" | "তোরা" => return Some(SubjectRegister::SecondIntimate),
            "সে" | "তারা" | "তিনি" => {
                return Some(SubjectRegister::ThirdPerson)
            }
            _ => {}
        }
    }
    None
}

fn context_agreement_bonus(
    subject_reg: Option<SubjectRegister>,
    prev2: Option<&str>,
    prev1: Option<&str>,
    word: &str,
) -> f64 {
    let mut bonus = 0.0_f64;
    let p1 = prev1.map(|s| fold_bengali_key(s.trim()).into_owned());
    let p2 = prev2.map(|s| fold_bengali_key(s.trim()).into_owned());

    if let (Some(prev), _) = (p1.as_deref(), p2.as_deref()) {
        match (prev, word) {
            ("একটু" | "কিছুক্ষণ" | "কাজের" | "তার", "পরে") => {
                bonus += 24.0
            }
            ("বই" | "পত্রিকা" | "মন", "পড়ো" | "পড়ে" | "পড়ি" | "পড়েন") => {
                bonus += 24.0
            }
            ("ভালো" | "ভাল", "বাসি" | "বাসে" | "বাসেন" | "বাসো") => {
                bonus += 24.0
            }
            ("বাড়ি" | "বাসায়" | "অফিসে", "যাই" | "যান" | "যাও" | "যাস") => {
                bonus += 24.0
            }
            ("কোথায়", "যাও" | "যান" | "যাস" | "যাই") => {
                bonus += 24.0
            }
            ("কেমন", "আছেন" | "আছো" | "আছিস" | "আছি") => {
                bonus += 10.0
            }
            _ => {}
        }
    }

    if let Some(reg) = subject_reg {
        let matches_reg = match reg {
            SubjectRegister::FirstPerson => matches!(
                word,
                "আছি"
                    | "করি"
                    | "যাই"
                    | "পড়ি"
                    | "বাসি"
                    | "পারি"
                    | "বলছি"
                    | "করছি"
                    | "যাচ্ছি"
                    | "দেখি"
                    | "লিখি"
                    | "খাই"
                    | "থাকি"
                    | "চাই"
            ),
            SubjectRegister::SecondFamiliar => matches!(
                word,
                "আছো"
                    | "করো"
                    | "যাও"
                    | "পড়ো"
                    | "বাসো"
                    | "পারো"
                    | "বলছো"
                    | "করছো"
                    | "যাচ্ছো"
                    | "দেখো"
                    | "লেখো"
                    | "খাও"
                    | "থাকো"
                    | "চাও"
            ),
            SubjectRegister::SecondHonorific => matches!(
                word,
                "আছেন"
                    | "করেন"
                    | "যান"
                    | "পড়েন"
                    | "বাসেন"
                    | "পারেন"
                    | "বলছেন"
                    | "করছেন"
                    | "যাচ্ছেন"
                    | "দেখেন"
                    | "লেখেন"
                    | "খান"
                    | "থাকেন"
                    | "চান"
            ),
            SubjectRegister::SecondIntimate => matches!(
                word,
                "আছিস"
                    | "করিস"
                    | "যাস"
                    | "পড়িস"
                    | "পারিস"
                    | "বলছিস"
                    | "করছিস"
                    | "দেখিস"
            ),
            SubjectRegister::ThirdPerson => matches!(
                word,
                "আছে"
                    | "করে"
                    | "যায়"
                    | "পড়ে"
                    | "বাসে"
                    | "পারে"
                    | "বলছে"
                    | "করছে"
                    | "যাচ্ছে"
            ),
        };
        if matches_reg {
            bonus += 24.0;
        }
    }

    bonus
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

/// Computes prefix completions for a committed Fixed-layout shadow word.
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
        .filter(|(w, _)| !contains_syloti_nagri(w))
        .take(max_candidates)
        .map(|(w, _)| w)
        .collect()
}

/// Predicts top next words right after Space using learned trigrams/bigrams and starter priors.
pub fn predict_next_words(
    prev2: Option<&str>,
    prev1: Option<&str>,
    cache: &mut SmartCache,
    session_bigrams: &HashMap<(String, String), u64>,
    max_candidates: usize,
    now_secs: u64,
    use_cache: bool,
) -> Vec<String> {
    predict_next_words_with_model(
        prev2,
        prev1,
        cache,
        None,
        session_bigrams,
        max_candidates,
        now_secs,
        use_cache,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn predict_next_words_with_model(
    prev2: Option<&str>,
    prev1: Option<&str>,
    cache: &mut SmartCache,
    bigram_model: Option<&BigramModel>,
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
    let p2_fold = prev2
        .filter(|s| !s.trim().is_empty())
        .map(|s| fold_bengali_key(s.trim()).into_owned());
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

    if let Some(bm) = bigram_model {
        for (w, s) in bm.top_next_words(&p1, max_candidates * 2) {
            let wf = fold_bengali_key(w).into_owned();
            if wf != p1 && is_learnable_token(&wf) {
                *scores.entry(wf).or_insert(0.0) += f64::from(s) * 0.9;
            }
        }
    }

    if let (Some(p2), "ভালো" | "ভাল") = (p2_fold.as_deref(), p1.as_str()) {
        match p2 {
            "আমি" => {
                *scores.entry("আছি".to_owned()).or_insert(0.0) += 2.5;
            }
            "তুমি" => {
                *scores.entry("আছো".to_owned()).or_insert(0.0) += 2.5;
            }
            "আপনি" => {
                *scores.entry("আছেন".to_owned()).or_insert(0.0) += 2.5;
            }
            "তুই" => {
                *scores.entry("আছিস".to_owned()).or_insert(0.0) += 2.5;
            }
            _ => {}
        }
    }

    let mut seen_prior = HashSet::new();
    for &(head, tails) in SEED_NEXT_WORD_PRIORS {
        if fold_bengali_key(head).as_ref() == p1 {
            for (rank, &tail) in tails.iter().enumerate() {
                let tail_folded = fold_bengali_key(tail).into_owned();
                if tail_folded != p1 && seen_prior.insert(tail_folded.clone()) {
                    scores
                        .entry(tail_folded)
                        .or_insert_with(|| 0.8 - (rank as f64 * 0.05));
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
        .filter(|(w, _)| !contains_syloti_nagri(w))
        .take(max_candidates)
        .map(|(w, _)| w)
        .collect()
}
