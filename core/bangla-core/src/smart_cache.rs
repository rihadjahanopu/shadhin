//! Bounded, privacy-filtered persistent word/context cache (`BNWC0003`, backwards-compatible
//! reader for `BNWC0002`) using exponential time-decay ("frecency"), `O(1)` adjacency indexes,
//! persisted `(raw_roman, chosen_bn)` habit memory, and atomic `0o600` cross-process merging.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::dict::fold_bengali_key;
use crate::error::BanglaError;

/// Binary magic header for the persistent Bengali smart word cache (v3).
pub const SMART_CACHE_MAGIC: &[u8; 8] = b"BNWC0003";

/// Legacy v2 binary magic header accepted seamlessly on read for zero-loss upgrades.
pub const SMART_CACHE_LEGACY_MAGIC: &[u8; 8] = b"BNWC0002";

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

/// Maximum learned `(raw_ascii, chosen_bengali)` personal phonetic picks retained.
pub const MAX_LEARNED_ROMAN_PICKS: usize = 8_192;

/// Half-life (30 days) for exponential time-decay on learned frequency scores.
pub const DECAY_HALF_LIFE_SECS: f64 = 30.0 * 24.0 * 3600.0;

const HEADER_BYTES: usize = 20;
const MAX_TOKEN_BYTES: usize = 64;
const MAX_ROMAN_KEY_BYTES: usize = 32;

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
    pub roman_picks: usize,
    pub file_bytes: u64,
}

#[derive(Debug, Default, Clone)]
struct DeltaBatch {
    unigrams: HashMap<String, (u32, f32, u64)>,
    bigrams: HashMap<(String, String), (u32, f32, u64)>,
    trigrams: HashMap<(String, String, String), (u32, f32, u64)>,
    roman_picks: HashMap<(String, String), (u32, f32, u64)>,
    penalties: HashMap<(String, String), f32>,
    forgotten_words: HashSet<String>,
}

impl DeltaBatch {
    fn is_empty(&self) -> bool {
        self.unigrams.is_empty()
            && self.bigrams.is_empty()
            && self.trigrams.is_empty()
            && self.roman_picks.is_empty()
            && self.penalties.is_empty()
            && self.forgotten_words.is_empty()
    }

    fn clear(&mut self) {
        self.unigrams.clear();
        self.bigrams.clear();
        self.trigrams.clear();
        self.roman_picks.clear();
        self.penalties.clear();
        self.forgotten_words.clear();
    }
}

/// Persistent adaptive n-gram & habit cache with `O(log N)` prefix scan,
/// `O(deg)` context lookup indexes, and lossless cross-process merge.
#[derive(Debug)]
pub struct SmartCache {
    unigrams: HashMap<String, LearnedEntry>,
    bigrams: HashMap<(String, String), LearnedEntry>,
    trigrams: HashMap<(String, String, String), LearnedEntry>,
    roman_picks: HashMap<(String, String), LearnedEntry>,
    sorted_words: Vec<String>,
    index_dirty: bool,
    bigrams_by_prev1: HashMap<String, Vec<(String, LearnedEntry)>>,
    trigrams_by_ctx: HashMap<(String, String), Vec<(String, LearnedEntry)>>,
    adj_dirty: bool,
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
            roman_picks: HashMap::new(),
            sorted_words: Vec::new(),
            index_dirty: false,
            bigrams_by_prev1: HashMap::new(),
            trigrams_by_ctx: HashMap::new(),
            adj_dirty: false,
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

        let Ok(bytes) = crate::fs_util::read_bounded_regular_bytes(path, MAX_CACHE_FILE_BYTES)
        else {
            return;
        };
        if let Ok(decoded) = Self::decode_bytes(&bytes) {
            self.unigrams = decoded.unigrams;
            self.bigrams = decoded.bigrams;
            self.trigrams = decoded.trigrams;
            self.roman_picks = decoded.roman_picks;
            self.index_dirty = true;
            self.adj_dirty = true;
            self.pending_deltas.clear();
            self.commits_since_flush = 0;
        }
    }

    /// Reloads `learned_cache.bin` if another process updated it on disk, replaying any
    /// unflushed local deltas so concurrent apps (e.g. Voice + Notepad) share learning live.
    pub fn reload_if_changed(&mut self) -> bool {
        let Some(path) = self.disk_path.clone() else {
            return false;
        };
        let stamp_now = file_stamp(&path);
        if stamp_now.is_none() || stamp_now == self.disk_stamp {
            return false;
        }
        let Ok(bytes) = crate::fs_util::read_bounded_regular_bytes(&path, MAX_CACHE_FILE_BYTES)
        else {
            return false;
        };
        let Ok(mut fresher) = Self::decode_bytes(&bytes) else {
            return false;
        };
        if !self.pending_deltas.is_empty() {
            fresher.apply_delta_batch(&self.pending_deltas);
        }
        self.unigrams = fresher.unigrams;
        self.bigrams = fresher.bigrams;
        self.trigrams = fresher.trigrams;
        self.roman_picks = fresher.roman_picks;
        self.index_dirty = true;
        self.adj_dirty = true;
        self.disk_stamp = stamp_now;
        self.file_bytes = bytes.len() as u64;
        true
    }

    /// Encodes all tables into `BNWC0003` binary payload with IEEE CRC32 checksum.
    pub fn encode_bytes(&self) -> Vec<u8> {
        let mut payload = Vec::with_capacity(
            self.unigrams.len() * 24
                + self.bigrams.len() * 36
                + self.trigrams.len() * 48
                + self.roman_picks.len() * 36
                + 20,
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

        write_u32(&mut payload, self.roman_picks.len() as u32);
        for ((raw, chosen), entry) in &self.roman_picks {
            write_str(&mut payload, raw);
            write_str(&mut payload, chosen);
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

    /// Decodes a `BNWC0003` (or legacy `BNWC0002`) binary payload, validating magic, size, and CRC32.
    pub fn decode_bytes(bytes: &[u8]) -> Result<Self, BanglaError> {
        if bytes.len() < HEADER_BYTES || bytes.len() > MAX_CACHE_FILE_BYTES {
            return Err(BanglaError::InvalidDictionary(
                "invalid smart cache header size",
            ));
        }
        let is_v3 = &bytes[..8] == SMART_CACHE_MAGIC;
        let is_v2 = &bytes[..8] == SMART_CACHE_LEGACY_MAGIC;
        if !is_v3 && !is_v2 {
            return Err(BanglaError::InvalidDictionary(
                "missing BNWC0003/BNWC0002 header",
            ));
        }
        let payload_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
        let expected_crc = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        let end = HEADER_BYTES
            .checked_add(payload_len)
            .ok_or(BanglaError::InvalidDictionary(
                "smart cache payload length overflow",
            ))?;
        let payload = bytes
            .get(HEADER_BYTES..end)
            .ok_or(BanglaError::InvalidDictionary(
                "truncated smart cache payload",
            ))?;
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

        let mut roman_picks = HashMap::new();
        if is_v3 && r.remaining() >= 4 {
            let r_cnt = (r.read_u32()? as usize).min(MAX_LEARNED_ROMAN_PICKS);
            roman_picks.reserve(r_cnt);
            for _ in 0..r_cnt {
                let raw = r.read_str()?;
                let chosen = r.read_str()?;
                let entry = r.read_entry()?;
                if is_learnable_roman_key(&raw) && is_learnable_token(&chosen) {
                    roman_picks.insert((raw, chosen), entry);
                }
            }
        }

        let mut out = Self::new();
        out.unigrams = unigrams;
        out.bigrams = bigrams;
        out.trigrams = trigrams;
        out.roman_picks = roman_picks;
        out.index_dirty = true;
        out.adj_dirty = true;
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
        let d_u = self
            .pending_deltas
            .unigrams
            .entry(w.to_owned())
            .or_default();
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
                self.adj_dirty = true;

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
                        self.adj_dirty = true;
                    }
                }
            }
        }

        self.commits_since_flush = self.commits_since_flush.saturating_add(1);
    }

    /// Records a personal `(raw_roman, chosen_bengali)` habit preference (survives restarts).
    pub fn record_roman_pick(
        &mut self,
        raw_ascii: &str,
        chosen_word: &str,
        weight: f32,
        now_secs: u64,
    ) {
        let raw = raw_ascii.trim();
        let folded = fold_bengali_key(chosen_word.trim());
        let w = folded.as_ref();
        if !is_learnable_roman_key(raw) || !is_learnable_token(w) {
            return;
        }
        let delta = weight.clamp(0.1, 20.0);
        let key = (raw.to_owned(), w.to_owned());
        if !self.roman_picks.contains_key(&key) && self.roman_picks.len() >= MAX_LEARNED_ROMAN_PICKS
        {
            evict_lowest(
                &mut self.roman_picks,
                now_secs,
                MAX_LEARNED_ROMAN_PICKS / 10,
            );
        }
        let entry = self.roman_picks.entry(key.clone()).or_default();
        bump_entry(entry, 1, delta, now_secs);
        let d_r = self.pending_deltas.roman_picks.entry(key).or_default();
        d_r.0 = d_r.0.saturating_add(1);
        d_r.1 += delta;
        d_r.2 = d_r.2.max(now_secs);
        self.pending_deltas.forgotten_words.remove(w);
        self.commits_since_flush = self.commits_since_flush.saturating_add(1);
    }

    /// Softly penalizes an immediately erased mistake and boosts the replacement chosen by the user.
    pub fn record_correction(
        &mut self,
        raw_ascii: &str,
        rejected_word: &str,
        accepted_word: &str,
        now_secs: u64,
    ) {
        let rej_fold = fold_bengali_key(rejected_word.trim());
        let acc_fold = fold_bengali_key(accepted_word.trim());
        let rej = rej_fold.as_ref();
        let acc = acc_fold.as_ref();
        if rej.is_empty() || acc.is_empty() || rej == acc {
            return;
        }
        if is_learnable_roman_key(raw_ascii.trim()) && is_learnable_token(rej) {
            let rk = (raw_ascii.trim().to_owned(), rej.to_owned());
            if let Some(e) = self.roman_picks.get_mut(&rk) {
                e.score = (decayed_score_at(e, now_secs) * 0.35).max(0.0);
                e.last_seen_secs = now_secs;
            }
            self.pending_deltas.penalties.insert(rk, 0.35);
        }
        self.record_roman_pick(raw_ascii, acc, 4.0, now_secs);
    }

    /// Removes `word` from all personal learned tables (unigrams, contexts, and Roman picks).
    pub fn forget_word(&mut self, word: &str) -> bool {
        let folded = fold_bengali_key(word.trim());
        let w = folded.as_ref();
        if w.is_empty() {
            return false;
        }
        let mut changed = self.unigrams.remove(w).is_some();
        let prev_b = self.bigrams.len();
        self.bigrams.retain(|(p1, k2), _| p1 != w && k2 != w);
        changed |= self.bigrams.len() != prev_b;
        let prev_t = self.trigrams.len();
        self.trigrams
            .retain(|(p2, p1, k3), _| p2 != w && p1 != w && k3 != w);
        changed |= self.trigrams.len() != prev_t;
        let prev_r = self.roman_picks.len();
        self.roman_picks.retain(|(_, chosen), _| chosen != w);
        changed |= self.roman_picks.len() != prev_r;
        if changed {
            self.index_dirty = true;
            self.adj_dirty = true;
            self.pending_deltas.unigrams.remove(w);
            self.pending_deltas
                .bigrams
                .retain(|(p1, k2), _| p1 != w && k2 != w);
            self.pending_deltas
                .trigrams
                .retain(|(p2, p1, k3), _| p2 != w && p1 != w && k3 != w);
            self.pending_deltas
                .roman_picks
                .retain(|(_, chosen), _| chosen != w);
            self.pending_deltas.forgotten_words.insert(w.to_owned());
            let _ = self.flush();
        }
        changed
    }

    /// Returns whether `word` has been personally learned with positive decayed score.
    pub fn contains_stem(&self, word: &str, now_secs: u64) -> bool {
        self.unigram_score(word, now_secs) >= 1.0
    }

    /// Returns time-decayed personal preference score for `(raw_ascii, word)`.
    pub fn roman_pick_score(&self, raw_ascii: &str, word: &str, now_secs: u64) -> f32 {
        let raw = raw_ascii.trim();
        let folded = fold_bengali_key(word.trim());
        self.roman_picks
            .get(&(raw.to_owned(), folded.into_owned()))
            .map_or(0.0, |e| decayed_score_at(e, now_secs))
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
            if let Ok(bytes) =
                crate::fs_util::read_bounded_regular_bytes(path, MAX_CACHE_FILE_BYTES)
            {
                if let Ok(mut fresher) = Self::decode_bytes(&bytes) {
                    let deltas = std::mem::take(&mut self.pending_deltas);
                    fresher.apply_delta_batch(&deltas);
                    self.unigrams = fresher.unigrams;
                    self.bigrams = fresher.bigrams;
                    self.trigrams = fresher.trigrams;
                    self.roman_picks = fresher.roman_picks;
                    self.index_dirty = true;
                    self.adj_dirty = true;
                }
            }
        }

        let encoded = self.encode_bytes();
        crate::fs_util::write_bytes_atomic_unique(path, SMART_CACHE_FILENAME, &encoded, true)?;

        self.disk_path = Some(path.to_path_buf());
        self.disk_stamp = file_stamp(path);
        self.file_bytes = encoded.len() as u64;
        self.pending_deltas.clear();
        self.commits_since_flush = 0;
        self.last_flush_secs = current_unix_secs();
        Ok(())
    }

    fn apply_delta_batch(&mut self, deltas: &DeltaBatch) {
        for w in &deltas.forgotten_words {
            self.unigrams.remove(w);
            self.bigrams.retain(|(p1, k2), _| p1 != w && k2 != w);
            self.trigrams
                .retain(|(p2, p1, k3), _| p2 != w && p1 != w && k3 != w);
            self.roman_picks.retain(|(_, chosen), _| chosen != w);
        }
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
        for (k, &factor) in &deltas.penalties {
            if let Some(entry) = self.roman_picks.get_mut(k) {
                entry.score = (entry.score * factor.clamp(0.0, 1.0)).max(0.0);
            }
        }
        for (k, &(cnt, sc, ts)) in &deltas.roman_picks {
            if !self.roman_picks.contains_key(k)
                && self.roman_picks.len() >= MAX_LEARNED_ROMAN_PICKS
            {
                evict_lowest(&mut self.roman_picks, ts, MAX_LEARNED_ROMAN_PICKS / 10);
            }
            let entry = self.roman_picks.entry(k.clone()).or_default();
            bump_entry(entry, cnt, sc, ts);
        }
        self.adj_dirty = true;
    }

    /// Wipes all cached personal words/contexts from RAM and deletes the disk cache file.
    pub fn clear_all(&mut self) {
        self.unigrams.clear();
        self.bigrams.clear();
        self.trigrams.clear();
        self.roman_picks.clear();
        self.sorted_words.clear();
        self.bigrams_by_prev1.clear();
        self.trigrams_by_ctx.clear();
        self.index_dirty = false;
        self.adj_dirty = false;
        self.pending_deltas.clear();
        self.commits_since_flush = 0;
        self.file_bytes = 0;
        self.disk_stamp = None;
        if let Some(ref path) = self.disk_path {
            let _ = fs::remove_file(path);
        }
    }

    fn rebuild_adjacency_index(&mut self) {
        if !self.adj_dirty {
            return;
        }
        self.bigrams_by_prev1.clear();
        for ((p1, w), &entry) in &self.bigrams {
            self.bigrams_by_prev1
                .entry(p1.clone())
                .or_default()
                .push((w.clone(), entry));
        }
        self.trigrams_by_ctx.clear();
        for ((p2, p1, w), &entry) in &self.trigrams {
            self.trigrams_by_ctx
                .entry((p2.clone(), p1.clone()))
                .or_default()
                .push((w.clone(), entry));
        }
        self.adj_dirty = false;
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
    pub fn prefix_matches(
        &mut self,
        prefix: &str,
        limit: usize,
        now_secs: u64,
    ) -> Vec<(String, f32)> {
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

    /// Returns top next-word candidates in `O(deg)` time via the adjacency index.
    pub fn next_word_suggestions(
        &mut self,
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
        self.rebuild_adjacency_index();
        let p1 = fold_bengali_key(p1_raw.trim()).into_owned();
        let p2_opt = prev2
            .filter(|s| !s.trim().is_empty())
            .map(|s| fold_bengali_key(s.trim()).into_owned());

        let mut merged: HashMap<String, f32> = HashMap::new();
        if let Some(ref p2) = p2_opt {
            if let Some(list) = self.trigrams_by_ctx.get(&(p2.clone(), p1.clone())) {
                for (k3, entry) in list {
                    let s = decayed_score_at(entry, now_secs) * 2.2;
                    *merged.entry(k3.clone()).or_insert(0.0) += s;
                }
            }
        }
        if let Some(list) = self.bigrams_by_prev1.get(&p1) {
            for (k2, entry) in list {
                let s = decayed_score_at(entry, now_secs);
                *merged.entry(k2.clone()).or_insert(0.0) += s;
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
            roman_picks: self.roman_picks.len(),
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
        // Strictly block Syloti Nagri code points (including mixed Bengali+Syloti tokens)
        // so Sylheti Nagri words can never leak into Bengali suggestions via learned_cache.bin.
        if matches!(ch, '\u{A800}'..='\u{A82F}') {
            return false;
        }
        if matches!(
            ch,
            '@' | '/' | '\\' | '`' | '~' | '#' | '$' | '%' | '^' | '*' | '=' | '+'
        ) {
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
            | '\u{A800}'..='\u{A827}'
            | '\u{A82C}'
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
        let decayed = decayed_score_at(entry, now_secs);
        if decayed.is_finite() {
            decayed
        } else {
            0.0
        }
    };
    let delta = if add_score.is_finite() {
        add_score.max(0.0)
    } else {
        0.0
    };
    entry.count = entry.count.saturating_add(add_count);
    entry.score = (base + delta).min(100_000.0);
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

/// Privacy filter ensuring Roman habit keys exclude digits, URLs, emails, paths, and locks.
pub fn is_learnable_roman_key(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_ROMAN_KEY_BYTES {
        return false;
    }
    if trimmed.contains("..") || trimmed.contains(",,") || trimmed.contains('`') {
        return false;
    }
    trimmed
        .bytes()
        .all(|b| b.is_ascii_alphabetic() || b == b'^')
}

impl<'a> ByteReader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], BanglaError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or(BanglaError::InvalidDictionary(
                "smart cache offset overflow",
            ))?;
        let s = self
            .buf
            .get(self.pos..end)
            .ok_or(BanglaError::InvalidDictionary(
                "truncated smart cache entry",
            ))?;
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
            return Err(BanglaError::InvalidDictionary(
                "oversized smart cache token",
            ));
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
        assert!(!is_learnable_token("ꠀꠝꠣꠞ"));
        assert!(!is_learnable_token("ꠍꠤꠟꠐꠤ"));
        assert!(!is_learnable_token("বাংলাꠍ"));
        assert!(!is_learnable_token("ꠀꠝꠣꠞক"));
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
        b.save_to_path(&path)
            .expect("process B merges খুলনা without overwriting ঢাকা");

        let final_c = SmartCache::open_in_dir(&dir);
        assert!(final_c.unigram_score("বাংলা", t0 + 10) > 0.0);
        assert!(final_c.unigram_score("ঢাকা", t0 + 10) > 0.0);
        assert!(final_c.unigram_score("খুলনা", t0 + 10) > 0.0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn v3_roman_picks_correction_forget_and_legacy_v2_decode() {
        let mut cache = SmartCache::new();
        let t0 = 1_800_000_000;
        cache.record_word(Some("আমি"), Some("ভালো"), "আছি", 2.0, t0);
        cache.record_roman_pick("ki", "কী", 3.0, t0);
        cache.record_roman_pick("http://bad", "ওয়েব", 3.0, t0);
        cache.record_roman_pick("pass123", "পাস", 3.0, t0);
        assert_eq!(cache.stats().roman_picks, 1);
        assert!(cache.roman_pick_score("ki", "কী", t0) >= 3.0);

        let next = cache.next_word_suggestions(Some("আমি"), Some("ভালো"), 5, t0);
        assert_eq!(next.first().map(|(w, _)| w.as_str()), Some("আছি"));

        let encoded = cache.encode_bytes();
        assert_eq!(&encoded[..8], SMART_CACHE_MAGIC);
        let decoded = SmartCache::decode_bytes(&encoded).expect("v3 decode");
        assert_eq!(decoded.stats().roman_picks, 1);
        assert!(decoded.roman_pick_score("ki", "কী", t0) >= 3.0);

        // Simulate legacy BNWC0002 payload (without roman_picks section).
        let mut legacy = Vec::new();
        let mut payload = Vec::new();
        write_u32(&mut payload, 1);
        write_str(&mut payload, "বাংলা");
        write_entry(
            &mut payload,
            LearnedEntry {
                count: 2,
                score: 2.0,
                last_seen_secs: t0,
            },
        );
        write_u32(&mut payload, 0);
        write_u32(&mut payload, 0);
        let crc = crc32_ieee(&payload);
        legacy.extend_from_slice(SMART_CACHE_LEGACY_MAGIC);
        legacy.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        legacy.extend_from_slice(&crc.to_le_bytes());
        legacy.extend_from_slice(&0u32.to_le_bytes());
        legacy.extend_from_slice(&payload);
        let dec_v2 = SmartCache::decode_bytes(&legacy).expect("legacy v2 decode");
        assert_eq!(dec_v2.stats().unigrams, 1);
        assert_eq!(dec_v2.stats().roman_picks, 0);

        let mut mod_cache = decoded;
        mod_cache.record_correction("ki", "কী", "কি", t0 + 1);
        assert!(
            mod_cache.roman_pick_score("ki", "কি", t0 + 1)
                > mod_cache.roman_pick_score("ki", "কী", t0 + 1)
        );
        assert!(mod_cache.forget_word("আছি"));
        assert_eq!(mod_cache.unigram_score("আছি", t0 + 1), 0.0);
    }
}
