//! Bounded, privacy-filtered persistent word/context cache (`BNWC0001`) using
//! exponential time-decay ("frecency") and atomic `0o600` cross-process merging.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::dict::fold_bengali_key;
use crate::error::BanglaError;

/// Binary magic header for the persistent Bengali smart word cache.
pub const SMART_CACHE_MAGIC: &[u8; 8] = b"BNWC0001";

/// File name stored inside the per-user configuration directory.
pub const SMART_CACHE_FILENAME: &str = "learned_cache.bin";

/// Hard upper bound on serialized cache size read from disk (4 MiB).
pub const MAX_CACHE_FILE_BYTES: usize = 4 * 1024 * 1024;

/// Maximum learned single Bengali words retained in the local cache.
pub const MAX_LEARNED_UNIGRAMS: usize = 16_384;

/// Maximum learned `(prev, word)` bigrams retained in the local cache.
pub const MAX_LEARNED_BIGRAMS: usize = 24_576;

/// Maximum learned `(prev2, prev1, word)` trigrams retained in the local cache.
pub const MAX_LEARNED_TRIGRAMS: usize = 16_384;

/// Half-life (30 days) for exponential time-decay on learned frequency scores.
pub const DECAY_HALF_LIFE_SECS: f64 = 30.0 * 24.0 * 3600.0;

const HEADER_BYTES: usize = 20;
const MAX_TOKEN_BYTES: usize = 64;

/// Single frequency + time-decayed frecency record.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LearnedEntry {
    pub count: u32,
    pub score: f32,
    pub last_seen_secs: u64,
}

/// Summary metrics displayed in companion settings UI and FFI inspection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SmartCacheStats {
    pub unigrams: usize,
    pub bigrams: usize,
    pub trigrams: usize,
    pub file_bytes: u64,
}

#[derive(Debug, Default, Clone)]
struct DeltaBatch {
    unigrams: HashMap<String, (u32, f32, u64)>,
    bigrams: HashMap<(String, String), (u32, f32, u64)>,
    trigrams: HashMap<(String, String, String), (u32, f32, u64)>,
}

impl DeltaBatch {
    fn is_empty(&self) -> bool {
        self.unigrams.is_empty() && self.bigrams.is_empty() && self.trigrams.is_empty()
    }

    fn clear(&mut self) {
        self.unigrams.clear();
        self.bigrams.clear();
        self.trigrams.clear();
    }
}

/// Persistent adaptive n-gram cache with `O(log N)` prefix scan and lossless cross-process merge.
#[derive(Debug)]
pub struct SmartCache {
    unigrams: HashMap<String, LearnedEntry>,
    bigrams: HashMap<(String, String), LearnedEntry>,
    trigrams: HashMap<(String, String, String), LearnedEntry>,
    sorted_words: Vec<String>,
    index_dirty: bool,
    pending_deltas: DeltaBatch,
    commits_since_flush: usize,
    last_flush_secs: u64,
    disk_path: Option<PathBuf>,
    disk_stamp: Option<(Option<SystemTime>, u64)>,
    file_bytes: u64,
}

impl Default for SmartCache {
    fn default() -> Self {
        Self::new()
    }
}

impl SmartCache {
    pub fn new() -> Self {
        Self {
            unigrams: HashMap::new(),
            bigrams: HashMap::new(),
            trigrams: HashMap::new(),
            sorted_words: Vec::new(),
            index_dirty: false,
            pending_deltas: DeltaBatch::default(),
            commits_since_flush: 0,
            last_flush_secs: current_unix_secs(),
            disk_path: None,
            disk_stamp: None,
            file_bytes: 0,
        }
    }

    /// Creates a cache bound to `config_dir/learned_cache.bin`, loading existing entries safely.
    pub fn open_in_dir(config_dir: &Path) -> Self {
        let mut cache = Self::new();
        let path = config_dir.join(SMART_CACHE_FILENAME);
        cache.load_from_path(&path);
        cache
    }

    pub fn disk_path(&self) -> Option<&Path> {
        self.disk_path.as_deref()
    }

    pub fn set_disk_path(&mut self, path: Option<PathBuf>) {
        self.disk_path = path;
        self.disk_stamp = self.disk_path.as_deref().and_then(file_stamp);
    }

    /// Loads `path` if present and valid; leaves empty state cleanly on missing or corrupt files.
    pub fn load_from_path(&mut self, path: &Path) {
        self.disk_path = Some(path.to_path_buf());
        self.disk_stamp = file_stamp(path);
        self.file_bytes = self.disk_stamp.map_or(0, |(_, len)| len);

        let Ok(bytes) = fs::read(path) else {
            return;
        };
        if let Ok(decoded) = Self::decode_bytes(&bytes) {
            self.unigrams = decoded.unigrams;
            self.bigrams = decoded.bigrams;
            self.trigrams = decoded.trigrams;
            self.index_dirty = true;
            self.pending_deltas.clear();
            self.commits_since_flush = 0;
        }
    }

    /// Encodes all tables into `BNWC0001` binary payload with IEEE CRC32 checksum.
    pub fn encode_bytes(&self) -> Vec<u8> {
        let mut payload = Vec::with_capacity(
            self.unigrams.len() * 24 + self.bigrams.len() * 36 + self.trigrams.len() * 48 + 16,
        );

        write_u32(&mut payload, self.unigrams.len() as u32);
        for (word, entry) in &self.unigrams {
            write_str(&mut payload, word);
            write_entry(&mut payload, *entry);
        }

        write_u32(&mut payload, self.bigrams.len() as u32);
        for ((w1, w2), entry) in &self.bigrams {
            write_str(&mut payload, w1);
            write_str(&mut payload, w2);
            write_entry(&mut payload, *entry);
        }

        write_u32(&mut payload, self.trigrams.len() as u32);
        for ((w1, w2, w3), entry) in &self.trigrams {
            write_str(&mut payload, w1);
            write_str(&mut payload, w2);
            write_str(&mut payload, w3);
            write_entry(&mut payload, *entry);
        }

        let checksum = crc32_ieee(&payload);
        let mut out = Vec::with_capacity(HEADER_BYTES + payload.len());
        out.extend_from_slice(SMART_CACHE_MAGIC);
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&checksum.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&payload);
        out
    }

    /// Decodes a `BNWC0001` binary payload, validating header magic, length, and CRC32.
    pub fn decode_bytes(bytes: &[u8]) -> Result<Self, BanglaError> {
        if bytes.len() < HEADER_BYTES || bytes.len() > MAX_CACHE_FILE_BYTES {
            return Err(BanglaError::InvalidDictionary("invalid smart cache header size"));
        }
        if &bytes[..8] != SMART_CACHE_MAGIC {
            return Err(BanglaError::InvalidDictionary("missing BNWC0001 header"));
        }
        let payload_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
        let expected_crc = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        let payload = bytes
            .get(HEADER_BYTES..HEADER_BYTES + payload_len)
            .ok_or(BanglaError::InvalidDictionary("truncated smart cache payload"))?;
        if payload.len() != bytes.len() - HEADER_BYTES || crc32_ieee(payload) != expected_crc {
            return Err(BanglaError::InvalidDictionary("smart cache CRC32 mismatch"));
        }

        let mut r = ByteReader::new(payload);
        let u_cnt = (r.read_u32()? as usize).min(MAX_LEARNED_UNIGRAMS);
        let mut unigrams = HashMap::with_capacity(u_cnt);
        for _ in 0..u_cnt {
            let word = r.read_str()?;
            let entry = r.read_entry()?;
            if is_learnable_token(&word) {
                unigrams.insert(word, entry);
            }
        }

        let b_cnt = (r.read_u32()? as usize).min(MAX_LEARNED_BIGRAMS);
        let mut bigrams = HashMap::with_capacity(b_cnt);
        for _ in 0..b_cnt {
            let w1 = r.read_str()?;
            let w2 = r.read_str()?;
            let entry = r.read_entry()?;
            if is_learnable_token(&w1) && is_learnable_token(&w2) {
                bigrams.insert((w1, w2), entry);
            }
        }

        let t_cnt = (r.read_u32()? as usize).min(MAX_LEARNED_TRIGRAMS);
        let mut trigrams = HashMap::with_capacity(t_cnt);
        for _ in 0..t_cnt {
            let w1 = r.read_str()?;
            let w2 = r.read_str()?;
            let w3 = r.read_str()?;
            let entry = r.read_entry()?;
            if is_learnable_token(&w1) && is_learnable_token(&w2) && is_learnable_token(&w3) {
                trigrams.insert((w1, w2, w3), entry);
            }
        }

        let mut out = Self::new();
        out.unigrams = unigrams;
        out.bigrams = bigrams;
        out.trigrams = trigrams;
        out.index_dirty = true;
        out.file_bytes = bytes.len() as u64;
        Ok(out)
    }

    /// Records a committed Bengali word with optional 2-word context `(prev2, prev1)`
    /// and weight (`1.0` default commit, `3.0` explicit candidate choice).
    pub fn record_word(
        &mut self,
        prev2: Option<&str>,
        prev1: Option<&str>,
        word: &str,
        weight: f32,
        now_secs: u64,
    ) {
        let folded = fold_bengali_key(word.trim());
        let w = folded.as_ref();
        if !is_learnable_token(w) {
            return;
        }
        let delta = weight.clamp(0.1, 20.0);

        let is_new_unigram = !self.unigrams.contains_key(w);
        if is_new_unigram && self.unigrams.len() >= MAX_LEARNED_UNIGRAMS {
            evict_lowest(&mut self.unigrams, now_secs, MAX_LEARNED_UNIGRAMS / 10);
        }
        let u_entry = self.unigrams.entry(w.to_owned()).or_default();
        bump_entry(u_entry, 1, delta, now_secs);
        let d_u = self.pending_deltas.unigrams.entry(w.to_owned()).or_default();
        d_u.0 = d_u.0.saturating_add(1);
        d_u.1 += delta;
        d_u.2 = d_u.2.max(now_secs);
        if is_new_unigram {
            self.index_dirty = true;
        }

        if let Some(p1_raw) = prev1.filter(|s| !s.trim().is_empty()) {
            let p1_fold = fold_bengali_key(p1_raw.trim());
            let p1 = p1_fold.as_ref();
            if is_learnable_token(p1) {
                let b_key = (p1.to_owned(), w.to_owned());
                if !self.bigrams.contains_key(&b_key) && self.bigrams.len() >= MAX_LEARNED_BIGRAMS {
                    evict_lowest(&mut self.bigrams, now_secs, MAX_LEARNED_BIGRAMS / 10);
                }
                let b_entry = self.bigrams.entry(b_key.clone()).or_default();
                bump_entry(b_entry, 1, delta, now_secs);
                let d_b = self.pending_deltas.bigrams.entry(b_key).or_default();
                d_b.0 = d_b.0.saturating_add(1);
                d_b.1 += delta;
                d_b.2 = d_b.2.max(now_secs);

                if let Some(p2_raw) = prev2.filter(|s| !s.trim().is_empty()) {
                    let p2_fold = fold_bengali_key(p2_raw.trim());
                    let p2 = p2_fold.as_ref();
                    if is_learnable_token(p2) {
                        let t_key = (p2.to_owned(), p1.to_owned(), w.to_owned());
                        if !self.trigrams.contains_key(&t_key)
                            && self.trigrams.len() >= MAX_LEARNED_TRIGRAMS
                        {
                            evict_lowest(&mut self.trigrams, now_secs, MAX_LEARNED_TRIGRAMS / 10);
                        }
                        let t_entry = self.trigrams.entry(t_key.clone()).or_default();
                        bump_entry(t_entry, 1, delta, now_secs);
                        let d_t = self.pending_deltas.trigrams.entry(t_key).or_default();
                        d_t.0 = d_t.0.saturating_add(1);
                        d_t.1 += delta;
                        d_t.2 = d_t.2.max(now_secs);
                    }
                }
            }
        }

        self.commits_since_flush = self.commits_since_flush.saturating_add(1);
    }

    /// Flushes pending commits to disk when debounced commit count or elapsed threshold is reached.
    pub fn maybe_flush(&mut self, now_secs: u64) {
        if self.pending_deltas.is_empty() || self.disk_path.is_none() {
            return;
        }
        if self.commits_since_flush >= 5 || now_secs.saturating_sub(self.last_flush_secs) >= 5 {
            let _ = self.flush();
        }
    }

    /// Merges any external writes (`disk_mtime` newer) and atomically writes `learned_cache.bin` (`0o600`).
    pub fn flush(&mut self) -> Result<(), BanglaError> {
        let Some(path) = self.disk_path.clone() else {
            return Ok(());
        };
        if self.pending_deltas.is_empty() && path.is_file() {
            return Ok(());
        }
        self.save_to_path(&path)
    }

    /// Saves atomically to `path`, performing lossless delta merge if another process updated `path`.
    pub fn save_to_path(&mut self, path: &Path) -> Result<(), BanglaError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
            #[cfg(unix)]
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }

        // Lossless cross-process merge: if another IME/Voice/GUI instance updated disk after our load,
        // reload the latest disk state and replay only our local un-flushed deltas cleanly on top.
        let disk_stamp_now = file_stamp(path);
        if disk_stamp_now.is_some()
            && disk_stamp_now != self.disk_stamp
            && !self.pending_deltas.is_empty()
        {
            if let Ok(bytes) = fs::read(path) {
                if let Ok(mut fresher) = Self::decode_bytes(&bytes) {
                    let deltas = std::mem::take(&mut self.pending_deltas);
                    fresher.apply_delta_batch(&deltas);
                    self.unigrams = fresher.unigrams;
                    self.bigrams = fresher.bigrams;
                    self.trigrams = fresher.trigrams;
                    self.index_dirty = true;
                }
            }
        }

        let encoded = self.encode_bytes();
        let pid = std::process::id();
        let tmp_name = format!(
            ".{}.{}.tmp",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(SMART_CACHE_FILENAME),
            pid
        );
        let tmp_path = path.with_file_name(tmp_name);

        let write_res = (|| -> Result<(), BanglaError> {
            let mut file = OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(&tmp_path)?;
            #[cfg(unix)]
            let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600));
            file.write_all(&encoded)?;
            file.flush()?;
            fs::rename(&tmp_path, path)?;
            Ok(())
        })();

        if let Err(err) = write_res {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }

        self.disk_path = Some(path.to_path_buf());
        self.disk_stamp = file_stamp(path);
        self.file_bytes = encoded.len() as u64;
        self.pending_deltas.clear();
        self.commits_since_flush = 0;
        self.last_flush_secs = current_unix_secs();
        Ok(())
    }

    fn apply_delta_batch(&mut self, deltas: &DeltaBatch) {
        for (w, &(cnt, sc, ts)) in &deltas.unigrams {
            if !self.unigrams.contains_key(w) && self.unigrams.len() >= MAX_LEARNED_UNIGRAMS {
                evict_lowest(&mut self.unigrams, ts, MAX_LEARNED_UNIGRAMS / 10);
            }
            let entry = self.unigrams.entry(w.clone()).or_default();
            bump_entry(entry, cnt, sc, ts);
        }
        for (k, &(cnt, sc, ts)) in &deltas.bigrams {
            if !self.bigrams.contains_key(k) && self.bigrams.len() >= MAX_LEARNED_BIGRAMS {
                evict_lowest(&mut self.bigrams, ts, MAX_LEARNED_BIGRAMS / 10);
            }
            let entry = self.bigrams.entry(k.clone()).or_default();
            bump_entry(entry, cnt, sc, ts);
        }
        for (k, &(cnt, sc, ts)) in &deltas.trigrams {
            if !self.trigrams.contains_key(k) && self.trigrams.len() >= MAX_LEARNED_TRIGRAMS {
                evict_lowest(&mut self.trigrams, ts, MAX_LEARNED_TRIGRAMS / 10);
            }
            let entry = self.trigrams.entry(k.clone()).or_default();
            bump_entry(entry, cnt, sc, ts);
        }
    }

    /// Wipes all cached personal words/contexts from RAM and deletes the disk cache file.
    pub fn clear_all(&mut self) {
        self.unigrams.clear();
        self.bigrams.clear();
        self.trigrams.clear();
        self.sorted_words.clear();
        self.index_dirty = false;
        self.pending_deltas.clear();
        self.commits_since_flush = 0;
        self.file_bytes = 0;
        self.disk_stamp = None;
        if let Some(ref path) = self.disk_path {
            let _ = fs::remove_file(path);
        }
    }

    /// Returns time-decayed personal unigram score for `word`.
    pub fn unigram_score(&self, word: &str, now_secs: u64) -> f32 {
        let folded = fold_bengali_key(word.trim());
        self.unigrams
            .get(folded.as_ref())
            .map_or(0.0, |e| decayed_score_at(e, now_secs))
    }

    /// Returns time-decayed context bigram score `(prev1, word)`.
    pub fn bigram_score(&self, prev1: &str, word: &str, now_secs: u64) -> f32 {
        let p1 = fold_bengali_key(prev1.trim());
        let w = fold_bengali_key(word.trim());
        self.bigrams
            .get(&(p1.into_owned(), w.into_owned()))
            .map_or(0.0, |e| decayed_score_at(e, now_secs))
    }

    /// Returns time-decayed context trigram score `(prev2, prev1, word)`.
    pub fn trigram_score(&self, prev2: &str, prev1: &str, word: &str, now_secs: u64) -> f32 {
        let p2 = fold_bengali_key(prev2.trim());
        let p1 = fold_bengali_key(prev1.trim());
        let w = fold_bengali_key(word.trim());
        self.trigrams
            .get(&(p2.into_owned(), p1.into_owned(), w.into_owned()))
            .map_or(0.0, |e| decayed_score_at(e, now_secs))
    }

    /// Returns `O(log N)` prefix matches from personal cached words sorted by frecency.
    pub fn prefix_matches(&mut self, prefix: &str, limit: usize, now_secs: u64) -> Vec<(String, f32)> {
        let folded = fold_bengali_key(prefix.trim());
        let p = folded.as_ref();
        if p.is_empty() || limit == 0 || self.unigrams.is_empty() {
            return Vec::new();
        }
        if self.index_dirty {
            self.sorted_words = self.unigrams.keys().cloned().collect();
            self.sorted_words.sort_unstable();
            self.index_dirty = false;
        }
        let start = self.sorted_words.partition_point(|w| w.as_str() < p);
        let mut hits: Vec<(String, f32)> = Vec::new();
        for w in &self.sorted_words[start..] {
            if !w.starts_with(p) {
                break;
            }
            if let Some(entry) = self.unigrams.get(w) {
                hits.push((w.clone(), decayed_score_at(entry, now_secs)));
            }
        }
        hits.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        hits.truncate(limit);
        hits
    }

    /// Returns top next-word candidates given optional `(prev2, prev1)` word history.
    pub fn next_word_suggestions(
        &self,
        prev2: Option<&str>,
        prev1: Option<&str>,
        limit: usize,
        now_secs: u64,
    ) -> Vec<(String, f32)> {
        let Some(p1_raw) = prev1.filter(|s| !s.trim().is_empty()) else {
            return Vec::new();
        };
        if limit == 0 {
            return Vec::new();
        }
        let p1 = fold_bengali_key(p1_raw.trim()).into_owned();
        let p2_opt = prev2
            .filter(|s| !s.trim().is_empty())
            .map(|s| fold_bengali_key(s.trim()).into_owned());

        let mut merged: HashMap<String, f32> = HashMap::new();
        if let Some(ref p2) = p2_opt {
            for ((k2, k1, k3), entry) in &self.trigrams {
                if k2 == p2 && k1 == &p1 {
                    let s = decayed_score_at(entry, now_secs) * 2.2;
                    let slot = merged.entry(k3.clone()).or_insert(0.0);
                    *slot += s;
                }
            }
        }
        for ((k1, k2), entry) in &self.bigrams {
            if k1 == &p1 {
                let s = decayed_score_at(entry, now_secs);
                let slot = merged.entry(k2.clone()).or_insert(0.0);
                *slot += s;
            }
        }

        let mut list: Vec<(String, f32)> = merged.into_iter().filter(|(_, s)| *s > 0.05).collect();
        list.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        list.truncate(limit);
        list
    }

    pub fn stats(&self) -> SmartCacheStats {
        SmartCacheStats {
            unigrams: self.unigrams.len(),
            bigrams: self.bigrams.len(),
            trigrams: self.trigrams.len(),
            file_bytes: self.file_bytes,
        }
    }
}

/// Computes exponential time-decayed frecency score cleanly.
pub fn decayed_score_at(entry: &LearnedEntry, now_secs: u64) -> f32 {
    if now_secs <= entry.last_seen_secs {
        return entry.score.max(0.0);
    }
    let age = (now_secs - entry.last_seen_secs) as f64;
    let factor = 0.5_f64.powf(age / DECAY_HALF_LIFE_SECS);
    (f64::from(entry.score.max(0.0)) * factor) as f32
}

/// Privacy & noise filter ensuring digits, URLs, short glitches, and credentials are never cached.
pub fn is_learnable_token(word: &str) -> bool {
    let trimmed = word.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_TOKEN_BYTES {
        return false;
    }
    if trimmed.chars().count() < 2 {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("http://")
        || lower.contains("https://")
        || lower.contains("://")
        || lower.contains(".com")
        || lower.contains(".org")
        || lower.contains(".net")
    {
        return false;
    }
    let mut has_bengali_letter = false;
    for ch in trimmed.chars() {
        if ch.is_whitespace() || ch.is_control() || ch.is_ascii_digit() {
            return false;
        }
        if matches!(ch, '@' | '/' | '\\' | '`' | '~' | '#' | '$' | '%' | '^' | '*' | '=' | '+') {
            return false;
        }
        if is_bengali_letter(ch) {
            has_bengali_letter = true;
        }
    }
    has_bengali_letter
}

fn is_bengali_letter(ch: char) -> bool {
    matches!(
        ch,
        '\u{0985}'..='\u{09B9}'
            | '\u{09DC}'..='\u{09DF}'
            | '\u{09CE}'
            | '\u{09BE}'..='\u{09CD}'
            | '\u{0981}'..='\u{0983}'
    )
}

pub fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn file_stamp(path: &Path) -> Option<(Option<SystemTime>, u64)> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok(), meta.len()))
}

fn bump_entry(entry: &mut LearnedEntry, add_count: u32, add_score: f32, now_secs: u64) {
    let base = if entry.last_seen_secs == 0 {
        0.0
    } else {
        decayed_score_at(entry, now_secs)
    };
    entry.count = entry.count.saturating_add(add_count);
    entry.score = (base + add_score).min(100_000.0);
    entry.last_seen_secs = entry.last_seen_secs.max(now_secs);
}

fn evict_lowest<K: Clone + Eq + std::hash::Hash>(
    map: &mut HashMap<K, LearnedEntry>,
    now_secs: u64,
    evict_count: usize,
) {
    if evict_count == 0 || map.is_empty() {
        return;
    }
    let mut scored: Vec<(K, f32)> = map
        .iter()
        .map(|(k, e)| (k.clone(), decayed_score_at(e, now_secs)))
        .collect();
    scored.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal));
    for (k, _) in scored.into_iter().take(evict_count) {
        map.remove(&k);
    }
}

fn write_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn write_str(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = bytes.len().min(u16::MAX as usize) as u16;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&bytes[..len as usize]);
}

fn write_entry(out: &mut Vec<u8>, e: LearnedEntry) {
    out.extend_from_slice(&e.count.to_le_bytes());
    out.extend_from_slice(&e.score.to_le_bytes());
    out.extend_from_slice(&e.last_seen_secs.to_le_bytes());
}

struct ByteReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], BanglaError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or(BanglaError::InvalidDictionary("smart cache offset overflow"))?;
        let s = self
            .buf
            .get(self.pos..end)
            .ok_or(BanglaError::InvalidDictionary("truncated smart cache entry"))?;
        self.pos = end;
        Ok(s)
    }

    fn read_u16(&mut self) -> Result<u16, BanglaError> {
        let s = self.take(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }

    fn read_u32(&mut self) -> Result<u32, BanglaError> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn read_u64(&mut self) -> Result<u64, BanglaError> {
        let s = self.take(8)?;
        Ok(u64::from_le_bytes([
            s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
        ]))
    }

    fn read_f32(&mut self) -> Result<f32, BanglaError> {
        let s = self.take(4)?;
        let val = f32::from_le_bytes([s[0], s[1], s[2], s[3]]);
        Ok(if val.is_finite() { val } else { 0.0 })
    }

    fn read_str(&mut self) -> Result<String, BanglaError> {
        let len = usize::from(self.read_u16()?);
        if len > MAX_TOKEN_BYTES * 2 {
            return Err(BanglaError::InvalidDictionary("oversized smart cache token"));
        }
        let bytes = self.take(len)?;
        std::str::from_utf8(bytes)
            .map(ToOwned::to_owned)
            .map_err(|_| BanglaError::InvalidDictionary("invalid UTF-8 in smart cache"))
    }

    fn read_entry(&mut self) -> Result<LearnedEntry, BanglaError> {
        let count = self.read_u32()?;
        let score = self.read_f32()?;
        let last_seen_secs = self.read_u64()?;
        Ok(LearnedEntry {
            count,
            score,
            last_seen_secs,
        })
    }
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privacy_filter_rejects_numbers_urls_and_short_noise() {
        assert!(!is_learnable_token(""));
        assert!(!is_learnable_token("ক"));
        assert!(!is_learnable_token("১২৩৪"));
        assert!(!is_learnable_token("password123"));
        assert!(!is_learnable_token("https://example.com"));
        assert!(!is_learnable_token("user@mail.com"));
        assert!(is_learnable_token("বাংলাদেশ"));
        assert!(is_learnable_token("আমি"));
        assert!(is_learnable_token("হ্যাঁ"));
    }

    #[test]
    fn binary_roundtrip_decay_prefix_and_corrupt_recovery() {
        let mut cache = SmartCache::new();
        let t0 = 1_700_000_000;
        cache.record_word(None, None, "বাংলা", 1.0, t0);
        cache.record_word(Some("আমি"), Some("বাংলা"), "ভালোবাসি", 3.0, t0);
        cache.record_word(None, None, "বাংলাদেশ", 2.0, t0);

        let encoded = cache.encode_bytes();
        let decoded = SmartCache::decode_bytes(&encoded).expect("valid cache should decode");
        assert_eq!(decoded.stats().unigrams, 3);
        assert_eq!(decoded.stats().bigrams, 1);
        assert_eq!(decoded.stats().trigrams, 1);

        let mut bad = encoded;
        let last = bad.len() - 1;
        bad[last] ^= 0xFF;
        assert!(SmartCache::decode_bytes(&bad).is_err());

        // Exponential half-life check after 30 days
        let s0 = decoded.unigram_score("বাংলাদেশ", t0);
        let s30 = decoded.unigram_score("বাংলাদেশ", t0 + (DECAY_HALF_LIFE_SECS as u64));
        assert!((s30 - s0 * 0.5).abs() < 0.02);

        let mut mut_cache = decoded;
        let pref = mut_cache.prefix_matches("বাং", 5, t0);
        assert_eq!(pref.first().map(|p| p.0.as_str()), Some("বাংলাদেশ"));
    }

    #[test]
    fn cross_process_merge_preserves_updates_from_both_writers() {
        let dir = std::env::temp_dir().join(format!("bangla-cache-merge-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join(SMART_CACHE_FILENAME);

        let t0 = 1_750_000_000;
        let mut a = SmartCache::new();
        a.record_word(None, None, "বাংলা", 1.0, t0);
        a.save_to_path(&path).expect("save initial");

        let mut b = SmartCache::open_in_dir(&dir);
        a.record_word(None, None, "ঢাকা", 2.0, t0 + 5);
        a.save_to_path(&path).expect("process A saves ঢাকা");

        b.record_word(None, None, "খুলনা", 2.0, t0 + 10);
        b.save_to_path(&path).expect("process B merges খুলনা without overwriting ঢাকা");

        let final_c = SmartCache::open_in_dir(&dir);
        assert!(final_c.unigram_score("বাংলা", t0 + 10) > 0.0);
        assert!(final_c.unigram_score("ঢাকা", t0 + 10) > 0.0);
        assert!(final_c.unigram_score("খুলনা", t0 + 10) > 0.0);

        let _ = fs::remove_dir_all(&dir);
    }
}
