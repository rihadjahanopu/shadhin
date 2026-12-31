mod bigram;
mod mmap;

pub use bigram::{
    compile_bigrams_tsv_to_bin, BigramEdge, BigramModel, BIGRAM_FILENAME, BIGRAM_MAGIC,
    MAX_BIGRAM_FILE_BYTES,
};

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use fst::automaton::{Levenshtein, Str};
use fst::{Automaton, IntoStreamer, Map, MapBuilder, Streamer};
use memmap2::Mmap;
use unicode_normalization::{is_nfc_quick, IsNormalized, UnicodeNormalization};

use crate::error::BanglaError;

/// Magic header identifying compiled Bengali FST dictionary artifacts.
pub const FST_MAGIC: &[u8; 8] = b"BNFST001";

/// Magic header identifying compiled Syloti Nagri FST dictionary artifacts.
pub const SYLOTI_FST_MAGIC: &[u8; 8] = b"SYFST001";

/// Optional per-user local overlay FST stored inside the Shadhin config directory.
pub const USER_OVERLAY_FST_FILENAME: &str = "user_dict.fst";

/// Hard limit (64 MiB) per raw wordlist file during local overlay sanitization.
const MAX_SANITIZE_INPUT_BYTES: u64 = 64 * 1024 * 1024;

/// Hard upper bound on UTF-8 byte length sent to Levenshtein DFA construction.
pub const MAX_LEVENSHTEIN_QUERY_BYTES: usize = 32;

/// Hard upper bound on fuzzy edit distance.
pub const MAX_LEVENSHTEIN_DISTANCE: u32 = 2;

/// Hard upper bound on DFA states allowed during Levenshtein automaton compilation.
pub const MAX_LEVENSHTEIN_STATES: usize = 10_000;

/// Embedded seed dictionary built from `data/bn_words.tsv` (`BNFST001` format).
static SEED_DICT_BYTES: &[u8] = include_bytes!("../../../../data/bn_seed.fst");

/// Embedded Syloti Nagri seed dictionary built from `data/bn_words.tsv` + `data/syloti_core_words.tsv` (`SYFST001`).
static SYLOTI_SEED_DICT_BYTES: &[u8] = include_bytes!("../../../../data/syloti_seed.fst");

/// Candidate returned from dictionary lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DictCandidate {
    pub word: String,
    pub frequency: u64,
}

#[derive(Debug)]
enum DictBacking {
    Static(&'static [u8]),
    Owned(Vec<u8>),
    Mmap { map: Mmap, offset: usize },
}

impl AsRef<[u8]> for DictBacking {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::Static(slice) => slice,
            Self::Owned(vec) => vec.as_slice(),
            Self::Mmap { map, offset } => map.get(*offset..).unwrap_or(&[]),
        }
    }
}

/// Read-only Finite State Transducer dictionary supporting zero-copy mmap,
/// an optional personal local overlay FST, and memory-bounded Levenshtein queries.
#[derive(Debug, Clone)]
pub struct Dict {
    map: Option<Arc<Map<DictBacking>>>,
    overlay: Option<Arc<Map<DictBacking>>>,
}

const LEGACY_KHANDA_TA: &str = "\u{09A4}\u{09CD}\u{200D}";
const LEGACY_KHANDA_TA_ZWNJ: &str = "\u{09A4}\u{09CD}\u{200C}";
const KHANDA_TA: &str = "\u{09CE}";

/// Summary counters returned after sanitizing local wordlists into a user `.fst` overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LexiconBuildStats {
    pub scanned_lines: usize,
    pub unique_valid_words: usize,
    pub written_words: usize,
}

/// Canonicalizes a Bengali lookup key for dictionary queries without allocating
/// on already-normalized strings.
///
/// Accounts for Unicode NFC composition exclusions (`ড়`/`ঢ়`/`য়` decompose to
/// base consonant + `\u{09BC}` under NFC) and legacy Khanda Ta (`ত্‍` -> `ৎ`).
pub fn fold_bengali_key(word: &str) -> Cow<'_, str> {
    let needs_nfc = is_nfc_quick(word.chars()) != IsNormalized::Yes;
    let has_legacy_khanda = word.contains(LEGACY_KHANDA_TA);
    if !needs_nfc && !has_legacy_khanda {
        return Cow::Borrowed(word);
    }

    let mut out = if has_legacy_khanda {
        word.replace(LEGACY_KHANDA_TA, KHANDA_TA)
    } else {
        word.to_owned()
    };
    if is_nfc_quick(out.chars()) != IsNormalized::Yes {
        out = out.nfc().collect();
    }
    Cow::Owned(out)
}

impl Default for Dict {
    fn default() -> Self {
        Self::embedded()
    }
}

impl Dict {
    /// Loads the built-in offline Bengali seed dictionary compiled into the binary.
    pub fn embedded() -> Self {
        Self::from_static_bytes(SEED_DICT_BYTES).unwrap_or_else(|_| Self::empty())
    }

    /// Lazily parses and returns the built-in offline Syloti Nagri FST dictionary (`SYFST001`).
    /// Non-Sylheti sessions pay zero initialization or RAM cost until first use.
    pub fn embedded_syloti() -> &'static Self {
        static SYLOTI_DICT: OnceLock<Dict> = OnceLock::new();
        SYLOTI_DICT.get_or_init(|| {
            Self::from_static_bytes(SYLOTI_SEED_DICT_BYTES).unwrap_or_else(|_| Self::empty())
        })
    }

    /// Creates an empty dictionary without failing or panicking.
    pub fn empty() -> Self {
        Self {
            map: None,
            overlay: None,
        }
    }

    /// Loads a compiled `.fst` dictionary from static bytes.
    pub fn from_static_bytes(bytes: &'static [u8]) -> Result<Self, BanglaError> {
        let payload = strip_magic_slice(bytes)?;
        let map = Map::new(DictBacking::Static(payload))?;
        Ok(Self {
            map: Some(Arc::new(map)),
            overlay: None,
        })
    }

    /// Loads a compiled `.fst` dictionary (`BNFST001` or `SYFST001`) from an owned byte vector.
    pub fn from_vec(bytes: Vec<u8>) -> Result<Self, BanglaError> {
        if bytes.len() < FST_MAGIC.len()
            || (&bytes[..FST_MAGIC.len()] != FST_MAGIC
                && &bytes[..SYLOTI_FST_MAGIC.len()] != SYLOTI_FST_MAGIC)
        {
            return Err(BanglaError::InvalidDictionary(
                "missing BNFST001/SYFST001 header",
            ));
        }
        let payload = bytes[FST_MAGIC.len()..].to_vec();
        let map = Map::new(DictBacking::Owned(payload))?;
        Ok(Self {
            map: Some(Arc::new(map)),
            overlay: None,
        })
    }

    /// Loads and memory-maps a compiled `.fst` dictionary file from disk.
    pub fn from_mmap_path(path: &Path) -> Result<Self, BanglaError> {
        let map = open_mmap_fst(path)?;
        Ok(Self {
            map: Some(Arc::new(map)),
            overlay: None,
        })
    }

    /// Returns a copy of this dictionary paired with a read-only memory-mapped overlay `.fst`.
    pub fn with_overlay_path(&self, path: &Path) -> Result<Self, BanglaError> {
        let overlay = open_mmap_fst(path)?;
        Ok(Self {
            map: self.map.clone(),
            overlay: Some(Arc::new(overlay)),
        })
    }

    /// Returns a copy of this dictionary with any local `.fst` overlay detached.
    pub fn without_overlay(&self) -> Self {
        Self {
            map: self.map.clone(),
            overlay: None,
        }
    }

    /// Returns the number of entries in the primary FST dictionary.
    pub fn seed_len(&self) -> usize {
        self.map.as_ref().map_or(0, |m| m.len())
    }

    /// Returns the number of entries in the optional local overlay FST dictionary.
    pub fn overlay_len(&self) -> usize {
        self.overlay.as_ref().map_or(0, |m| m.len())
    }

    /// Returns true if any entry in the primary or overlay FST starts with `prefix`.
    ///
    /// Performs a zero-allocation, pure-safe-Rust byte walk on the FST root node.
    pub fn has_prefix(&self, prefix: &str) -> bool {
        if prefix.is_empty() {
            return false;
        }
        let folded = fold_bengali_key(prefix);
        let bytes = folded.as_bytes();
        for layer in [self.map.as_ref(), self.overlay.as_ref()]
            .into_iter()
            .flatten()
        {
            if fst_has_prefix(layer, bytes) {
                return true;
            }
        }
        false
    }

    /// Returns exact-match frequency weight if `word` exists in the primary or overlay dictionary.
    pub fn exact_freq(&self, word: &str) -> Option<u64> {
        let key = fold_bengali_key(word);
        let p = self.map.as_ref().and_then(|map| map.get(key.as_ref()));
        let o = self.overlay.as_ref().and_then(|map| map.get(key.as_ref()));
        match (p, o) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }

    /// Returns prefix-matched entries sorted by descending frequency, then lexicographically.
    pub fn prefix_matches(&self, prefix: &str, limit: usize) -> Vec<DictCandidate> {
        if (self.map.is_none() && self.overlay.is_none()) || limit == 0 {
            return Vec::new();
        }
        let folded = fold_bengali_key(prefix);
        let prefix_str = folded.as_ref();
        if prefix_str.is_empty() {
            return Vec::new();
        }
        let scan_cap = limit.saturating_mul(24).max(96);
        let mut merged: HashMap<String, u64> = HashMap::new();
        for layer in [self.map.as_ref(), self.overlay.as_ref()]
            .into_iter()
            .flatten()
        {
            collect_prefix_into(layer, prefix_str, scan_cap, &mut merged);
        }
        finalize_merged_candidates(merged, limit)
    }

    /// Performs a memory-bounded fuzzy search over primary and overlay FST dictionaries.
    ///
    /// Enforces both a UTF-8 byte query cap (`MAX_LEVENSHTEIN_QUERY_BYTES`),
    /// an edit-distance cap (`MAX_LEVENSHTEIN_DISTANCE`), and a DFA state cap
    /// (`MAX_LEVENSHTEIN_STATES`) via `Levenshtein::new_with_limit`. If the
    /// query exceeds any bound or hits `TooManyStates`, falls back gracefully to
    /// exact + prefix lookup.
    pub fn fuzzy_matches(&self, query: &str, max_edits: u32, limit: usize) -> Vec<DictCandidate> {
        if (self.map.is_none() && self.overlay.is_none()) || limit == 0 {
            return Vec::new();
        }
        let folded = fold_bengali_key(query);
        let query = folded.as_ref();
        if query.is_empty() {
            return Vec::new();
        }
        let clamped_edits = max_edits.min(MAX_LEVENSHTEIN_DISTANCE);
        if clamped_edits == 0 || query.len() > MAX_LEVENSHTEIN_QUERY_BYTES {
            return self.exact_then_prefix(query, limit);
        }

        let Ok(aut) = Levenshtein::new_with_limit(query, clamped_edits, MAX_LEVENSHTEIN_STATES)
        else {
            return self.exact_then_prefix(query, limit);
        };

        let mut merged: HashMap<String, u64> = HashMap::new();
        if let Some(exact_freq) = self.exact_freq(query) {
            merged.insert(query.to_owned(), exact_freq.saturating_add(1_000_000));
        }

        let scan_cap = limit.saturating_mul(24).max(96);
        for layer in [self.map.as_ref(), self.overlay.as_ref()]
            .into_iter()
            .flatten()
        {
            let mut count = 0usize;
            let mut stream = layer.search(&aut).into_stream();
            while let Some((key, freq)) = stream.next() {
                if let Ok(word) = std::str::from_utf8(key) {
                    merged
                        .entry(word.to_owned())
                        .and_modify(|prev| *prev = (*prev).max(freq))
                        .or_insert(freq);
                    count += 1;
                    if count >= scan_cap {
                        break;
                    }
                }
            }
        }

        finalize_merged_candidates(merged, limit)
    }

    fn exact_then_prefix(&self, query: &str, limit: usize) -> Vec<DictCandidate> {
        let mut out = Vec::new();
        if let Some(freq) = self.exact_freq(query) {
            out.push(DictCandidate {
                word: query.to_owned(),
                frequency: freq,
            });
        }
        for cand in self.prefix_matches(query, limit) {
            if out.iter().all(|existing| existing.word != cand.word) {
                out.push(cand);
            }
            if out.len() >= limit {
                break;
            }
        }
        out
    }
}

fn open_mmap_fst(path: &Path) -> Result<Map<DictBacking>, BanglaError> {
    let mapped = mmap::map_readonly_file(path)?;
    if mapped.len() < FST_MAGIC.len() || &mapped[..FST_MAGIC.len()] != FST_MAGIC {
        return Err(BanglaError::InvalidDictionary("missing BNFST001 header"));
    }
    let backing = DictBacking::Mmap {
        map: mapped,
        offset: FST_MAGIC.len(),
    };
    Ok(Map::new(backing)?)
}

fn fst_has_prefix(map: &Map<DictBacking>, prefix: &[u8]) -> bool {
    let raw = map.as_fst();
    let mut node = raw.root();
    for &b in prefix {
        match node.find_input(b) {
            Some(idx) => {
                node = raw.node(node.transition_addr(idx));
            }
            None => return false,
        }
    }
    true
}

fn collect_prefix_into(
    map: &Map<DictBacking>,
    prefix_str: &str,
    scan_cap: usize,
    merged: &mut HashMap<String, u64>,
) {
    let aut = Str::new(prefix_str).starts_with();
    let mut stream = map.search(aut).into_stream();
    let mut seen_here = 0usize;
    while let Some((key, freq)) = stream.next() {
        if let Ok(word) = std::str::from_utf8(key) {
            merged
                .entry(word.to_owned())
                .and_modify(|prev| *prev = (*prev).max(freq))
                .or_insert(freq);
            seen_here += 1;
            if seen_here >= scan_cap {
                break;
            }
        }
    }
}

fn finalize_merged_candidates(merged: HashMap<String, u64>, limit: usize) -> Vec<DictCandidate> {
    let mut results: Vec<DictCandidate> = merged
        .into_iter()
        .map(|(word, frequency)| DictCandidate { word, frequency })
        .collect();
    sort_and_truncate(&mut results, limit);
    results
}

fn is_pure_bengali_word_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{0981}'..='\u{0983}'
            | '\u{0985}'..='\u{09B9}'
            | '\u{09BC}'..='\u{09CE}'
            | '\u{09D7}'
            | '\u{09DC}'..='\u{09DF}'
            | '\u{09E0}'..='\u{09E3}'
    )
}

fn is_leading_combining_mark(ch: char) -> bool {
    matches!(
        ch,
        '\u{0981}'..='\u{0983}' | '\u{09BC}'..='\u{09C8}' | '\u{09CB}'..='\u{09CD}' | '\u{09D7}'
    )
}

fn has_only_valid_bengali_word_chars(word: &str) -> bool {
    let chars: Vec<char> = word.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if is_pure_bengali_word_char(ch) {
            continue;
        }
        // Preserve ZWJ (`U+200D`) strictly inside `র‍্য` (`U+09B0 U+200D U+09CD U+09AF`).
        let valid_ra_jophola_zwj = ch == '\u{200D}'
            && i > 0
            && chars[i - 1] == 'র'
            && chars.get(i + 1) == Some(&'\u{09CD}')
            && chars.get(i + 2) == Some(&'\u{09AF}');
        if !valid_ra_jophola_zwj {
            return false;
        }
    }
    true
}

fn strip_stray_joiners(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '\u{200C}' {
            continue;
        }
        if ch == '\u{200D}' {
            let valid_ra_jophola_zwj = i > 0
                && chars[i - 1] == 'র'
                && chars.get(i + 1) == Some(&'\u{09CD}')
                && chars.get(i + 2) == Some(&'\u{09AF}');
            if !valid_ra_jophola_zwj {
                continue;
            }
        }
        out.push(ch);
    }
    out
}

/// Validates and canonicalizes a single raw lexicon token into clean NFC Bengali script.
///
/// Rejects ASCII/ITRANS entries, punctuation/digits, single-character fragments,
/// leading combining marks, and malformed trailing-hasanta stems while upgrading
/// legacy Khanda-Ta (`ত্‍` / `ত্‌`) into `ৎ` and preserving ZWJ strictly inside `র‍্য`.
pub fn sanitize_lexicon_token(raw: &str) -> Option<String> {
    let pre = raw
        .trim()
        .trim_start_matches('\u{FEFF}')
        .replace(LEGACY_KHANDA_TA_ZWNJ, KHANDA_TA)
        .replace(LEGACY_KHANDA_TA, KHANDA_TA);
    let cleaned = strip_stray_joiners(&pre);
    let folded: String = fold_bengali_key(&cleaned).into_owned();
    let mut chars = folded.chars();
    let first = chars.next()?;
    if is_leading_combining_mark(first) {
        return None;
    }
    if folded.chars().count() < 2 || folded.ends_with('\u{09CD}') {
        return None;
    }
    if !has_only_valid_bengali_word_chars(&folded) {
        return None;
    }
    Some(folded)
}

/// Sanitizes one or more user-provided `.txt` or `.tsv` Bengali wordlists and writes
/// a deduplicated `BNFST001` `.fst` file atomically without altering the core binary.
///
/// When `min_sources >= 2`, only tokens appearing across at least `min_sources` distinct
/// input files are kept (intersection/consensus filtering against dirty scraped lists).
pub fn compile_clean_wordlists_to_fst(
    inputs: &[&Path],
    output: &Path,
    default_freq: u64,
    min_sources: usize,
) -> Result<LexiconBuildStats, BanglaError> {
    if inputs.is_empty() {
        return Err(BanglaError::InvalidDictionary(
            "no input wordlist files given",
        ));
    }
    let threshold = min_sources.clamp(1, inputs.len());
    let base_freq = default_freq.max(1);
    let mut vocab: BTreeMap<String, (u64, u32)> = BTreeMap::new();
    let mut scanned_lines = 0usize;

    let use_bitmask = inputs.len() <= 32;
    for (src_idx, &path) in inputs.iter().enumerate() {
        let meta = fs::metadata(path)?;
        if !meta.is_file() {
            return Err(BanglaError::InvalidDictionary(
                "wordlist path is not a regular file",
            ));
        }
        if meta.len() > MAX_SANITIZE_INPUT_BYTES {
            return Err(BanglaError::InvalidDictionary(
                "wordlist exceeds 64 MiB safety cap",
            ));
        }
        let content =
            crate::fs_util::read_bounded_regular_string(path, MAX_SANITIZE_INPUT_BYTES as usize)
                .map_err(|e| match e.kind() {
                    std::io::ErrorKind::InvalidData | std::io::ErrorKind::InvalidInput => {
                        BanglaError::InvalidDictionary(
                            "wordlist exceeds safety cap or is invalid UTF-8",
                        )
                    }
                    _ => BanglaError::Io(e),
                })?;
        let src_bit = if use_bitmask {
            1u32.checked_shl(src_idx as u32).unwrap_or(0)
        } else {
            0
        };
        let mut seen_in_file: HashSet<String> = HashSet::new();

        for raw_line in content.lines() {
            scanned_lines += 1;
            let trimmed = raw_line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('|') {
                continue;
            }
            let mut parts = trimmed.split('\t');
            let Some(token_raw) = parts.next() else {
                continue;
            };
            let Some(word) = sanitize_lexicon_token(token_raw) else {
                continue;
            };
            let freq = parts
                .next()
                .and_then(|s| s.trim().parse::<u64>().ok())
                .filter(|&f| f > 0)
                .unwrap_or(base_freq);
            let first_for_file = seen_in_file.insert(word.clone());
            vocab
                .entry(word)
                .and_modify(|(best_f, mask_or_cnt)| {
                    if freq > *best_f {
                        *best_f = freq;
                    }
                    if first_for_file {
                        *mask_or_cnt = if src_bit != 0 {
                            *mask_or_cnt | src_bit
                        } else {
                            mask_or_cnt.saturating_add(1)
                        };
                    }
                })
                .or_insert_with(|| (freq, if src_bit != 0 { src_bit } else { 1 }));
        }
    }

    let unique_valid_words = vocab.len();
    let mut filtered: BTreeMap<String, u64> = BTreeMap::new();
    for (word, (freq, mask_or_cnt)) in vocab {
        let count = if use_bitmask {
            mask_or_cnt.count_ones() as usize
        } else {
            mask_or_cnt as usize
        };
        if count >= threshold {
            filtered.insert(word, freq);
        }
    }

    let (tmp_path, file) = crate::fs_util::create_unique_temp_file(output, "user_dict.fst", false)?;
    let write_res = (|| -> Result<usize, BanglaError> {
        let mut writer = BufWriter::new(file);
        writer.write_all(FST_MAGIC)?;
        writer.flush()?;
        let inner = writer
            .into_inner()
            .map_err(std::io::IntoInnerError::into_error)?;
        let mut builder = MapBuilder::new(inner)?;
        let written_words = filtered.len();
        for (word, freq) in filtered {
            builder.insert(word.as_bytes(), freq)?;
        }
        builder.finish()?;
        fs::rename(&tmp_path, output)?;
        Ok(written_words)
    })();
    let written_words = match write_res {
        Ok(cnt) => cnt,
        Err(err) => {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }
    };

    Ok(LexiconBuildStats {
        scanned_lines,
        unique_valid_words,
        written_words,
    })
}

fn strip_magic_slice(bytes: &'static [u8]) -> Result<&'static [u8], BanglaError> {
    if bytes.len() < FST_MAGIC.len()
        || (&bytes[..FST_MAGIC.len()] != FST_MAGIC
            && &bytes[..SYLOTI_FST_MAGIC.len()] != SYLOTI_FST_MAGIC)
    {
        return Err(BanglaError::InvalidDictionary(
            "missing BNFST001/SYFST001 header",
        ));
    }
    Ok(&bytes[FST_MAGIC.len()..])
}

fn sort_and_truncate(results: &mut Vec<DictCandidate>, limit: usize) {
    results.sort_by(|a, b| {
        b.frequency
            .cmp(&a.frequency)
            .then_with(|| a.word.cmp(&b.word))
    });
    results.truncate(limit);
}
