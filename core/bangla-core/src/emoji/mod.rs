pub mod data;
pub mod prefs;

use std::collections::HashSet;

use crate::dict::fold_bengali_key;
use crate::phonetic::PhoneticTransliterator;
use crate::smart_cache::current_unix_secs;

pub use data::{
    EmojiCategory, EmojiEntry, CONTEXT_BIGRAM_TRIGGERS, CONTEXT_WORD_TRIGGERS, EMOJI_CATALOG,
};
pub use prefs::{
    apply_skin_tone, strip_skin_tones, EmojiPrefs, RecentEmoji, SkinTone, EMOJI_PREFS_FILENAME,
    MAX_RECENT_EMOJIS,
};

/// Ranked emoji match returned for Picker search or `:shortcode` completion.
#[derive(Debug, Clone, PartialEq)]
pub struct EmojiMatch {
    pub entry: &'static EmojiEntry,
    pub rendered: String,
    pub score: f32,
}

/// Finds a catalog entry matching either a base or skin-toned emoji string.
pub fn lookup_entry_by_glyph(glyph: &str) -> Option<&'static EmojiEntry> {
    let stripped = strip_skin_tones(glyph);
    EMOJI_CATALOG
        .iter()
        .find(|e| e.glyph == glyph || e.glyph == stripped)
}

/// Finds a catalog entry by exact ASCII shortcode (`"smile"`, `"bd"`, etc.).
pub fn lookup_entry_by_shortcode(shortcode: &str) -> Option<&'static EmojiEntry> {
    let needle = shortcode
        .trim()
        .trim_start_matches(':')
        .to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    EMOJI_CATALOG.iter().find(|e| e.shortcode == needle)
}

/// Searches offline Unicode emojis across English, Bengali, and Banglish/Avro phonetic queries.
pub fn search_emojis(
    query: &str,
    category: Option<EmojiCategory>,
    prefs: &EmojiPrefs,
    limit: usize,
) -> Vec<EmojiMatch> {
    if limit == 0 {
        return Vec::new();
    }
    let now = current_unix_secs();
    let q_trimmed = query.trim().trim_start_matches(':');

    // Recent tab with empty query preserves exact recency order first, then popular defaults.
    if q_trimmed.is_empty() && category == Some(EmojiCategory::Recent) {
        let mut results = Vec::with_capacity(limit.min(EMOJI_CATALOG.len()));
        let mut seen = HashSet::new();
        for glyph in prefs.recent_glyphs(now) {
            if let Some(entry) = lookup_entry_by_glyph(&glyph) {
                let rendered = if glyph != entry.glyph {
                    glyph
                } else {
                    apply_skin_tone(entry.glyph, entry.supports_skin_tone, prefs.skin_tone)
                };
                if seen.insert(entry.glyph) {
                    results.push(EmojiMatch {
                        entry,
                        rendered,
                        score: 2000.0,
                    });
                    if results.len() >= limit {
                        return results;
                    }
                }
            }
        }
        // Fill remaining slots cleanly with top high-priority everyday emojis.
        let mut fallback: Vec<&'static EmojiEntry> = EMOJI_CATALOG
            .iter()
            .filter(|e| !seen.contains(e.glyph))
            .collect();
        fallback.sort_by_key(|a| std::cmp::Reverse(a.base_priority));
        for entry in fallback {
            let rendered = apply_skin_tone(entry.glyph, entry.supports_skin_tone, prefs.skin_tone);
            results.push(EmojiMatch {
                entry,
                rendered,
                score: f32::from(entry.base_priority),
            });
            if results.len() >= limit {
                break;
            }
        }
        return results;
    }

    let q_ascii = q_trimmed.to_ascii_lowercase();
    let q_bn_folded = fold_bengali_key(q_trimmed).into_owned();
    let q_phonetic_candidates: Vec<String> =
        if !q_ascii.is_empty() && q_ascii.is_ascii() && q_ascii.len() <= 24 {
            PhoneticTransliterator
                .variants(&q_ascii)
                .into_iter()
                .take(4)
                .map(|c| fold_bengali_key(&c).into_owned())
                .collect()
        } else {
            Vec::new()
        };

    let filter_cat = category.filter(|c| *c != EmojiCategory::Recent);
    let mut matches = Vec::new();

    for entry in EMOJI_CATALOG {
        if let Some(cat) = filter_cat {
            if entry.category != cat {
                continue;
            }
        }
        let base_score = if q_trimmed.is_empty() {
            f32::from(entry.base_priority) * 0.1
        } else {
            score_entry(entry, &q_ascii, &q_bn_folded, &q_phonetic_candidates)
        };
        if !q_trimmed.is_empty() && base_score <= 0.0 {
            continue;
        }
        let frecency = prefs.frecency_boost(entry.glyph, entry.supports_skin_tone, now);
        let priority = f32::from(entry.base_priority) * 0.05;
        let total = base_score + frecency + priority;
        matches.push(EmojiMatch {
            entry,
            rendered: apply_skin_tone(entry.glyph, entry.supports_skin_tone, prefs.skin_tone),
            score: total,
        });
    }

    // Lightweight edit-distance-1 ASCII/Banglish typo fallback (`brishtii`, `valobasa`, `hasii`).
    if matches.is_empty() && q_ascii.len() >= 4 && q_ascii.len() <= 20 && q_ascii.is_ascii() {
        for entry in EMOJI_CATALOG {
            if let Some(cat) = filter_cat {
                if entry.category != cat {
                    continue;
                }
            }
            let close = edit_dist_le_1(&q_ascii, entry.shortcode)
                || entry
                    .keywords_banglish
                    .iter()
                    .chain(entry.keywords_en.iter())
                    .any(|kw| edit_dist_le_1(&q_ascii, kw));
            if close {
                let frecency = prefs.frecency_boost(entry.glyph, entry.supports_skin_tone, now);
                matches.push(EmojiMatch {
                    entry,
                    rendered: apply_skin_tone(
                        entry.glyph,
                        entry.supports_skin_tone,
                        prefs.skin_tone,
                    ),
                    score: 360.0 + frecency + f32::from(entry.base_priority) * 0.05,
                });
            }
        }
    }

    matches.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| b.entry.base_priority.cmp(&a.entry.base_priority))
            .then_with(|| a.entry.shortcode.cmp(b.entry.shortcode))
    });
    matches.truncate(limit);
    matches
}

fn score_entry(
    entry: &EmojiEntry,
    q_ascii: &str,
    q_bn_folded: &str,
    q_phonetic_candidates: &[String],
) -> f32 {
    let mut best: f32 = 0.0;

    // 1. Shortcode match
    if !q_ascii.is_empty() {
        if entry.shortcode == q_ascii {
            best = best.max(1000.0);
        } else if entry.shortcode.starts_with(q_ascii) {
            best = best.max(760.0);
        } else if entry.shortcode.contains(q_ascii) {
            best = best.max(460.0);
        }
    }

    // 2. Banglish & English keywords
    if !q_ascii.is_empty() {
        for &kw in entry
            .keywords_banglish
            .iter()
            .chain(entry.keywords_en.iter())
        {
            if kw == q_ascii {
                best = best.max(920.0);
            } else if kw.starts_with(q_ascii) {
                best = best.max(700.0);
            } else if kw.contains(q_ascii) {
                best = best.max(420.0);
            }
        }
        let name_lower = entry.name_en.to_ascii_lowercase();
        if name_lower == q_ascii {
            best = best.max(880.0);
        } else if name_lower.starts_with(q_ascii)
            || name_lower
                .split_whitespace()
                .any(|w| w.starts_with(q_ascii))
        {
            best = best.max(640.0);
        } else if name_lower.contains(q_ascii) {
            best = best.max(380.0);
        }
    }

    // 3. Native Bengali tags + on-the-fly Avro transliteration bridge
    for &kw in entry.keywords_bn {
        let folded = fold_bengali_key(kw);
        if !q_bn_folded.is_empty() && !q_bn_folded.is_ascii() {
            if folded == q_bn_folded {
                best = best.max(930.0);
            } else if folded.starts_with(q_bn_folded) {
                best = best.max(710.0);
            } else if folded.contains(q_bn_folded) {
                best = best.max(430.0);
            }
        }
        for phon in q_phonetic_candidates {
            if folded == phon.as_str() {
                best = best.max(850.0);
            } else if folded.starts_with(phon.as_str()) {
                best = best.max(650.0);
            }
        }
    }

    let name_bn_folded = fold_bengali_key(entry.name_bn);
    if !q_bn_folded.is_empty() && !q_bn_folded.is_ascii() {
        if name_bn_folded == q_bn_folded {
            best = best.max(890.0);
        } else if name_bn_folded.contains(q_bn_folded) {
            best = best.max(400.0);
        }
    }

    best
}

/// Suggests contextual emojis for recently committed Bengali/Banglish/English words.
pub fn suggest_context_emojis(
    prev2: Option<&str>,
    prev1: &str,
    prefs: &EmojiPrefs,
    limit: usize,
) -> Vec<String> {
    if limit == 0 || prev1.trim().is_empty() {
        return Vec::new();
    }
    let f1 = fold_bengali_key(prev1.trim()).to_ascii_lowercase();
    let f2 = prev2.map(|w| fold_bengali_key(w.trim()).to_ascii_lowercase());

    let mut shortcodes: Vec<&'static str> = Vec::new();

    if let Some(p2) = f2.as_deref() {
        for &(t2, t1, scs) in CONTEXT_BIGRAM_TRIGGERS {
            if p2 == t2 && f1 == t1 {
                shortcodes.extend_from_slice(scs);
            }
        }
    }
    for &(t1, scs) in CONTEXT_WORD_TRIGGERS {
        if f1 == t1 {
            shortcodes.extend_from_slice(scs);
        }
    }

    let mut out = Vec::with_capacity(limit);
    let mut seen = HashSet::new();

    // Personally learned `(word -> emoji)` associations rank first!
    for glyph in prefs.associated_emojis(&f1, limit, current_unix_secs()) {
        if seen.insert(glyph.clone()) {
            out.push(glyph);
            if out.len() >= limit {
                return out;
            }
        }
    }

    for sc in shortcodes {
        if let Some(entry) = lookup_entry_by_shortcode(sc) {
            let rendered = apply_skin_tone(entry.glyph, entry.supports_skin_tone, prefs.skin_tone);
            if seen.insert(rendered.clone()) {
                out.push(rendered);
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }

    // Fallback: match exact Bengali tag when no curated trigger fired (keeps precision high).
    if out.is_empty() {
        let mut exact_hits: Vec<EmojiMatch> = search_emojis(&f1, None, prefs, limit * 2)
            .into_iter()
            .filter(|m| m.score >= 850.0)
            .collect();
        for hit in exact_hits.drain(..) {
            if seen.insert(hit.rendered.clone()) {
                out.push(hit.rendered);
                if out.len() >= limit {
                    break;
                }
            }
        }
    }

    out
}

fn edit_dist_le_1(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let la = ab.len();
    let lb = bb.len();
    if la.abs_diff(lb) > 1 || la == 0 || lb == 0 {
        return false;
    }
    let mut i = 0;
    let mut j = 0;
    let mut edits = 0;
    while i < la && j < lb {
        if ab[i] == bb[j] {
            i += 1;
            j += 1;
        } else {
            edits += 1;
            if edits > 1 {
                return false;
            }
            if la > lb {
                i += 1;
            } else if lb > la {
                j += 1;
            } else {
                i += 1;
                j += 1;
            }
        }
    }
    if i < la || j < lb {
        edits += 1;
    }
    edits <= 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_integrity_no_duplicate_shortcodes_or_empty_fields() {
        let mut seen_sc = HashSet::new();
        for entry in EMOJI_CATALOG {
            assert!(
                !entry.glyph.is_empty(),
                "empty glyph for {}",
                entry.shortcode
            );
            assert!(
                !entry.shortcode.is_empty()
                    && entry
                        .shortcode
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
                "invalid shortcode {}",
                entry.shortcode
            );
            assert!(
                seen_sc.insert(entry.shortcode),
                "duplicate shortcode {}",
                entry.shortcode
            );
            assert!(!entry.name_en.is_empty());
            assert!(!entry.name_bn.is_empty());
            assert!(
                !entry.keywords_en.is_empty() && !entry.keywords_bn.is_empty(),
                "missing keywords on {}",
                entry.shortcode
            );
        }
        assert!(EMOJI_CATALOG.len() >= 150);
    }

    #[test]
    fn search_handles_english_bengali_and_banglish_queries() {
        let prefs = EmojiPrefs::default();

        let bd = search_emojis("bd", None, &prefs, 5);
        assert_eq!(bd.first().map(|m| m.rendered.as_str()), Some("🇧🇩"));

        let hasi = search_emojis("হাসি", None, &prefs, 5);
        assert!(hasi
            .iter()
            .any(|m| m.rendered == "😊" || m.rendered == "😂"));

        let banglish_valo = search_emojis("valobasha", None, &prefs, 5);
        assert!(banglish_valo.iter().any(|m| m.rendered == "❤️"));

        let phonetic_bridge = search_emojis("brishti", None, &prefs, 5);
        assert!(phonetic_bridge.iter().any(|m| m.rendered == "🌧️"));
    }

    #[test]
    fn skin_tone_modifier_uts51_preserves_zwj_and_strips_base_vs16() {
        assert_eq!(apply_skin_tone("👍", true, SkinTone::Medium), "👍🏽");
        assert_eq!(apply_skin_tone("✌️", true, SkinTone::Light), "✌🏻");
        assert_eq!(apply_skin_tone("❤️", false, SkinTone::Dark), "❤️");
        assert_eq!(strip_skin_tones("✌🏻"), "✌️");
        assert_eq!(
            lookup_entry_by_glyph("👍🏽").map(|e| e.shortcode),
            Some("thumbsup")
        );
    }

    #[test]
    fn context_suggestions_cover_bigrams_and_unigrams() {
        let prefs = EmojiPrefs::default();
        let bday = suggest_context_emojis(Some("শুভ"), "জন্মদিন", &prefs, 3);
        assert!(bday.contains(&"🎂".to_owned()));

        let eid = suggest_context_emojis(None, "ঈদ", &prefs, 3);
        assert!(eid.contains(&"🌙".to_owned()));
        assert!(eid.contains(&"🕌".to_owned()));
    }

    #[test]
    fn emoji_prefs_roundtrip_and_frecency_ordering() {
        let mut prefs = EmojiPrefs::new();
        prefs.skin_tone = SkinTone::Medium;
        for i in 0..60 {
            let entry = &EMOJI_CATALOG[i % EMOJI_CATALOG.len()];
            prefs.record_pick(entry.glyph, 1_700_000_000 + i as u64);
        }
        assert!(prefs.recent_glyphs(1_700_000_100).len() <= MAX_RECENT_EMOJIS);

        let dir = std::env::temp_dir().join(format!("shadhin_emoji_prefs_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut disk = EmojiPrefs::open_in_dir(&dir);
        disk.skin_tone = SkinTone::MediumDark;
        disk.record_pick("🇧🇩", 1_700_000_500);
        assert!(disk.save());

        let reloaded = EmojiPrefs::open_in_dir(&dir);
        assert_eq!(reloaded.skin_tone, SkinTone::MediumDark);
        assert_eq!(
            reloaded
                .recent_glyphs(1_700_000_501)
                .first()
                .map(String::as_str),
            Some("🇧🇩")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
