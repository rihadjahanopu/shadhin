use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use unicode_normalization::UnicodeNormalization;

use crate::config::MAX_CONFIG_BYTES;
use crate::fs_util::{read_bounded_regular_string, write_bytes_atomic_unique};
use crate::smart_cache::decayed_score_at;

/// Persistent filename inside the per-user configuration directory.
pub const EMOJI_PREFS_FILENAME: &str = "emoji_prefs.tsv";

/// Maximum recent/frequent emojis tracked per user.
pub const MAX_RECENT_EMOJIS: usize = 48;

/// Maximum learned personal `(word -> emoji)` associations retained.
pub const MAX_EMOJI_ASSOCIATIONS: usize = 512;

const EMOJI_HALF_LIFE_SECS: f64 = 14.0 * 24.0 * 3600.0;

/// Unicode Fitzpatrick skin-tone modifier selection for eligible people/gesture emojis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SkinTone {
    #[default]
    Default,
    Light,
    MediumLight,
    Medium,
    MediumDark,
    Dark,
}

impl SkinTone {
    pub const ALL: &'static [Self] = &[
        Self::Default,
        Self::Light,
        Self::MediumLight,
        Self::Medium,
        Self::MediumDark,
        Self::Dark,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Light => "light",
            Self::MediumLight => "medium_light",
            Self::Medium => "medium",
            Self::MediumDark => "medium_dark",
            Self::Dark => "dark",
        }
    }

    pub fn from_config_str(val: &str) -> Self {
        match val.trim() {
            "light" => Self::Light,
            "medium_light" => Self::MediumLight,
            "medium" => Self::Medium,
            "medium_dark" => Self::MediumDark,
            "dark" => Self::Dark,
            _ => Self::Default,
        }
    }

    pub fn modifier_char(self) -> Option<char> {
        match self {
            Self::Default => None,
            Self::Light => Some('\u{1F3FB}'),
            Self::MediumLight => Some('\u{1F3FC}'),
            Self::Medium => Some('\u{1F3FD}'),
            Self::MediumDark => Some('\u{1F3FE}'),
            Self::Dark => Some('\u{1F3FF}'),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Light => "Light",
            Self::MediumLight => "Medium-Light",
            Self::Medium => "Medium",
            Self::MediumDark => "Medium-Dark",
            Self::Dark => "Dark",
        }
    }

    pub fn preview_swatch(self) -> &'static str {
        match self {
            Self::Default => "✋",
            Self::Light => "✋🏻",
            Self::MediumLight => "✋🏼",
            Self::Medium => "✋🏽",
            Self::MediumDark => "✋🏾",
            Self::Dark => "✋🏿",
        }
    }
}

/// Applies a Unicode UTS #51 Fitzpatrick skin-tone modifier to an emoji sequence when supported.
pub fn apply_skin_tone(glyph: &str, supports_skin_tone: bool, tone: SkinTone) -> String {
    let Some(mod_ch) = supports_skin_tone.then(|| tone.modifier_char()).flatten() else {
        return glyph.to_owned();
    };
    let mut chars = glyph.chars();
    let Some(first) = chars.next() else {
        return glyph.to_owned();
    };
    let mut out = String::with_capacity(glyph.len() + 4);
    out.push(first);
    if let Some(second) = chars.next() {
        // UTS #51: replace base U+FE0F presentation selector with Fitzpatrick modifier.
        if second != '\u{FE0F}' {
            out.push(mod_ch);
            if !is_skin_tone_modifier(second) {
                out.push(second);
            }
        } else {
            out.push(mod_ch);
        }
        for ch in chars {
            if !is_skin_tone_modifier(ch) {
                out.push(ch);
            }
        }
    } else {
        out.push(mod_ch);
    }
    out
}

/// Strips Fitzpatrick skin-tone scalars from an emoji string for base-catalog matching.
pub fn strip_skin_tones(glyph: &str) -> String {
    let stripped: String = glyph
        .chars()
        .filter(|&c| !is_skin_tone_modifier(c))
        .collect();
    if stripped == "✌" {
        "✌️".to_owned()
    } else if stripped == "✍" {
        "✍️".to_owned()
    } else {
        stripped
    }
}

fn is_skin_tone_modifier(c: char) -> bool {
    matches!(c, '\u{1F3FB}'..='\u{1F3FF}')
}

/// Frequency + recency record for a user-picked emoji.
#[derive(Debug, Clone, PartialEq)]
pub struct RecentEmoji {
    pub glyph: String,
    pub count: u32,
    pub score: f32,
    pub last_used_secs: u64,
}

/// Persistent bounded emoji recency & skin-tone preference store (`<config_dir>/emoji_prefs.tsv`).
#[derive(Debug, Clone)]
pub struct EmojiPrefs {
    pub skin_tone: SkinTone,
    recents: HashMap<String, RecentEmoji>,
    word_associations: HashMap<(String, String), RecentEmoji>,
    disk_path: Option<PathBuf>,
    disk_stamp: Option<(Option<SystemTime>, u64)>,
}

impl Default for EmojiPrefs {
    fn default() -> Self {
        Self::new()
    }
}

impl EmojiPrefs {
    pub fn new() -> Self {
        Self {
            skin_tone: SkinTone::Default,
            recents: HashMap::new(),
            word_associations: HashMap::new(),
            disk_path: None,
            disk_stamp: None,
        }
    }

    /// Loads `<dir>/emoji_prefs.tsv` safely if present and binds the backing path.
    pub fn open_in_dir(dir: &Path) -> Self {
        let mut prefs = Self::new();
        let path = dir.join(EMOJI_PREFS_FILENAME);
        prefs.load_from_path(&path);
        prefs
    }

    /// Returns `true` when this preference store is bound to a backing file on disk.
    pub fn has_disk_path(&self) -> bool {
        self.disk_path.is_some()
    }

    pub fn load_from_path(&mut self, path: &Path) {
        self.disk_path = Some(path.to_path_buf());
        self.disk_stamp = file_stamp(path);
        if let Ok(raw) = read_bounded_regular_string(path, MAX_CONFIG_BYTES) {
            self.parse_tsv(&raw);
        }
    }

    /// Reloads from disk when another Shadhin process (GUI <-> IME) updated `emoji_prefs.tsv`.
    pub fn reload_if_changed(&mut self) -> bool {
        let Some(path) = self.disk_path.clone() else {
            return false;
        };
        let stamp = file_stamp(&path);
        if stamp == self.disk_stamp {
            return false;
        }
        self.disk_stamp = stamp;
        if let Ok(raw) = read_bounded_regular_string(&path, MAX_CONFIG_BYTES) {
            self.parse_tsv(&raw);
            true
        } else {
            false
        }
    }

    pub fn parse_tsv(&mut self, raw: &str) {
        let mut recents = HashMap::new();
        let mut assocs = HashMap::new();
        let mut tone = SkinTone::Default;
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some(val) = trimmed.strip_prefix("skin_tone=") {
                tone = SkinTone::from_config_str(val);
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("assoc\t") {
                let mut parts = rest.split('\t');
                let (Some(w_raw), Some(g_raw)) = (parts.next(), parts.next()) else {
                    continue;
                };
                let word = sanitize_emoji_cell(w_raw);
                let glyph: String = sanitize_emoji_cell(g_raw).nfc().collect();
                let count = parts
                    .next()
                    .and_then(|v| v.trim().parse::<u32>().ok())
                    .unwrap_or(1)
                    .max(1);
                let score = parts
                    .next()
                    .and_then(|v| v.trim().parse::<f32>().ok())
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .unwrap_or(count as f32);
                let last_used_secs = parts
                    .next()
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .unwrap_or(0);
                if !word.is_empty() && !glyph.is_empty() && assocs.len() < MAX_EMOJI_ASSOCIATIONS {
                    assocs.insert(
                        (word, glyph.clone()),
                        RecentEmoji {
                            glyph,
                            count,
                            score,
                            last_used_secs,
                        },
                    );
                }
                continue;
            }
            let mut parts = trimmed.split('\t');
            let Some(glyph_raw) = parts.next() else {
                continue;
            };
            let glyph: String = sanitize_emoji_cell(glyph_raw).nfc().collect();
            if glyph.is_empty() {
                continue;
            }
            let count = parts
                .next()
                .and_then(|v| v.trim().parse::<u32>().ok())
                .unwrap_or(1)
                .max(1);
            let score = parts
                .next()
                .and_then(|v| v.trim().parse::<f32>().ok())
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(count as f32);
            let last_used_secs = parts
                .next()
                .and_then(|v| v.trim().parse::<u64>().ok())
                .unwrap_or(0);
            if recents.len() < MAX_RECENT_EMOJIS {
                recents.insert(
                    glyph.clone(),
                    RecentEmoji {
                        glyph,
                        count,
                        score,
                        last_used_secs,
                    },
                );
            }
        }
        self.skin_tone = tone;
        self.recents = recents;
        self.word_associations = assocs;
    }

    pub fn to_tsv(&self) -> String {
        let mut out = String::from("# Shadhin Emoji Preferences (0o600)\n");
        out.push_str(&format!("skin_tone={}\n", self.skin_tone.as_str()));
        let mut items: Vec<&RecentEmoji> = self.recents.values().collect();
        items.sort_by(|a, b| {
            b.last_used_secs
                .cmp(&a.last_used_secs)
                .then_with(|| b.count.cmp(&a.count))
                .then_with(|| a.glyph.cmp(&b.glyph))
        });
        for item in items.into_iter().take(MAX_RECENT_EMOJIS) {
            out.push_str(&format!(
                "{}\t{}\t{:.3}\t{}\n",
                item.glyph, item.count, item.score, item.last_used_secs
            ));
        }
        let mut a_items: Vec<(&(String, String), &RecentEmoji)> =
            self.word_associations.iter().collect();
        a_items.sort_by(|a, b| {
            b.1.last_used_secs
                .cmp(&a.1.last_used_secs)
                .then_with(|| b.1.count.cmp(&a.1.count))
        });
        for ((word, glyph), item) in a_items.into_iter().take(MAX_EMOJI_ASSOCIATIONS) {
            out.push_str(&format!(
                "assoc\t{}\t{}\t{}\t{:.3}\t{}\n",
                word, glyph, item.count, item.score, item.last_used_secs
            ));
        }
        out
    }

    /// Learns a personal `(word -> emoji)` association (e.g. picking `🙏` right after `ধন্যবাদ`).
    pub fn record_word_emoji(&mut self, word: &str, glyph: &str, now_secs: u64) {
        let w = sanitize_emoji_cell(word);
        let g: String = sanitize_emoji_cell(glyph).nfc().collect();
        if w.is_empty() || w.len() > 64 || g.is_empty() || g.len() > 48 {
            return;
        }
        let key = (w, g.clone());
        let decayed = self.word_associations.get(&key).map_or(0.0, |e| {
            let elapsed = now_secs.saturating_sub(e.last_used_secs);
            e.score * (0.5_f64).powf(elapsed as f64 / EMOJI_HALF_LIFE_SECS) as f32
        });
        let entry = self.word_associations.entry(key).or_insert(RecentEmoji {
            glyph: g,
            count: 0,
            score: 0.0,
            last_used_secs: now_secs,
        });
        entry.count = entry.count.saturating_add(1);
        entry.score = (decayed + 2.0).min(10_000.0);
        entry.last_used_secs = entry.last_used_secs.max(now_secs);
        if self.word_associations.len() > MAX_EMOJI_ASSOCIATIONS {
            if let Some(evict) = self
                .word_associations
                .iter()
                .min_by(|a, b| a.1.last_used_secs.cmp(&b.1.last_used_secs))
                .map(|(k, _)| k.clone())
            {
                self.word_associations.remove(&evict);
            }
        }
    }

    /// Returns personally learned emoji associations for `word`, sorted by decayed score.
    pub fn associated_emojis(&self, word: &str, limit: usize, now_secs: u64) -> Vec<String> {
        let w = sanitize_emoji_cell(word);
        if w.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut hits: Vec<(&RecentEmoji, f32)> = self
            .word_associations
            .iter()
            .filter(|((kw, _), _)| kw == &w)
            .map(|(_, e)| {
                let elapsed = now_secs.saturating_sub(e.last_used_secs);
                let s = e.score * (0.5_f64).powf(elapsed as f64 / EMOJI_HALF_LIFE_SECS) as f32;
                (e, s)
            })
            .collect();
        hits.sort_by(|a, b| b.1.total_cmp(&a.1));
        hits.into_iter()
            .take(limit)
            .map(|(e, _)| e.glyph.clone())
            .collect()
    }

    /// Saves preferences atomically to disk with strict `0o600` private permissions.
    pub fn save(&mut self) -> bool {
        let Some(path) = self.disk_path.as_ref() else {
            return false;
        };
        let payload = self.to_tsv();
        if write_bytes_atomic_unique(path, "emoji_prefs.tmp", payload.as_bytes(), true).is_ok() {
            self.disk_stamp = file_stamp(path);
            true
        } else {
            false
        }
    }

    /// Records a selected emoji cleanly and evicts oldest low-score items past `MAX_RECENT_EMOJIS`.
    pub fn record_pick(&mut self, glyph: &str, now_secs: u64) {
        let clean: String = sanitize_emoji_cell(glyph).nfc().collect();
        if clean.is_empty() || clean.len() > 48 {
            return;
        }
        let base_key = strip_skin_tones(&clean);
        let decayed = self
            .recents
            .get(&clean)
            .or_else(|| self.recents.get(&base_key))
            .map_or(0.0, |e| {
                let elapsed = now_secs.saturating_sub(e.last_used_secs);
                e.score * (0.5_f64).powf(elapsed as f64 / EMOJI_HALF_LIFE_SECS) as f32
            });
        let entry = self.recents.entry(clean.clone()).or_insert(RecentEmoji {
            glyph: clean,
            count: 0,
            score: 0.0,
            last_used_secs: now_secs,
        });
        entry.count = entry.count.saturating_add(1);
        entry.score = (decayed + 2.0).min(10_000.0);
        entry.last_used_secs = entry.last_used_secs.max(now_secs);

        if self.recents.len() > MAX_RECENT_EMOJIS {
            if let Some(evict_key) = self
                .recents
                .iter()
                .min_by(|a, b| {
                    a.1.last_used_secs
                        .cmp(&b.1.last_used_secs)
                        .then_with(|| a.1.count.cmp(&b.1.count))
                })
                .map(|(k, _)| k.clone())
            {
                self.recents.remove(&evict_key);
            }
        }
    }

    /// Returns ordered recent emoji glyphs (`Recent` tab + top quick suggestions).
    pub fn recent_glyphs(&self, now_secs: u64) -> Vec<String> {
        let mut items: Vec<(&RecentEmoji, f32)> = self
            .recents
            .values()
            .map(|e| {
                let elapsed = now_secs.saturating_sub(e.last_used_secs);
                let rank = e.score * (0.5_f64).powf(elapsed as f64 / EMOJI_HALF_LIFE_SECS) as f32
                    + if elapsed < 3600 { 1.5 } else { 0.0 };
                (e, rank)
            })
            .collect();
        items.sort_by(|a, b| {
            b.1.total_cmp(&a.1)
                .then_with(|| b.0.last_used_secs.cmp(&a.0.last_used_secs))
                .then_with(|| a.0.glyph.cmp(&b.0.glyph))
        });
        items.into_iter().map(|(e, _)| e.glyph.clone()).collect()
    }

    /// Computes normalized time-decayed frecency boost for search ranking (`0.0..=180.0`).
    pub fn frecency_boost(&self, base_glyph: &str, supports_skin_tone: bool, now_secs: u64) -> f32 {
        let toned = apply_skin_tone(base_glyph, supports_skin_tone, self.skin_tone);
        let best = self
            .recents
            .get(&toned)
            .or_else(|| self.recents.get(base_glyph))
            .map(|e| {
                let learned = crate::smart_cache::LearnedEntry {
                    count: e.count,
                    score: e.score,
                    last_seen_secs: e.last_used_secs,
                };
                decayed_score_at(&learned, now_secs).clamp(0.0, 40.0) * 4.5
            })
            .unwrap_or(0.0);
        best
    }
}

fn sanitize_emoji_cell(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|&c| c != '\t' && c != '\n' && c != '\r')
        .collect()
}

fn file_stamp(path: &Path) -> Option<(Option<SystemTime>, u64)> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok(), meta.len()))
}
