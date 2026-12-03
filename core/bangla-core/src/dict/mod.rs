mod mmap;

use std::borrow::Cow;
use std::collections::HashSet;
use std::path::Path;

use fst::automaton::{Levenshtein, Str};
use fst::{Automaton, IntoStreamer, Map, Streamer};
use memmap2::Mmap;
use unicode_normalization::{is_nfc_quick, IsNormalized, UnicodeNormalization};

use crate::error::BanglaError;

/// Magic header identifying compiled Bengali FST dictionary artifacts.
pub const FST_MAGIC: &[u8; 8] = b"BNFST001";

/// Hard upper bound on UTF-8 byte length sent to Levenshtein DFA construction.
pub const MAX_LEVENSHTEIN_QUERY_BYTES: usize = 32;

/// Hard upper bound on fuzzy edit distance.
pub const MAX_LEVENSHTEIN_DISTANCE: u32 = 2;

/// Hard upper bound on DFA states allowed during Levenshtein automaton compilation.
pub const MAX_LEVENSHTEIN_STATES: usize = 10_000;

/// Embedded seed dictionary built from `data/bn_words.tsv` (`BNFST001` format).
static SEED_DICT_BYTES: &[u8] = include_bytes!("../../../../data/bn_seed.fst");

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

/// Read-only Finite State Transducer dictionary supporting zero-copy mmap
/// and memory-bounded Levenshtein queries.
#[derive(Debug)]
pub struct Dict {
    map: Option<Map<DictBacking>>,
}

const LEGACY_KHANDA_TA: &str = "\u{09A4}\u{09CD}\u{200D}";
const KHANDA_TA: &str = "\u{09CE}";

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

    /// Creates an empty dictionary without failing or panicking.
    pub fn empty() -> Self {
        Self { map: None }
    }

    /// Loads a compiled `.fst` dictionary from static bytes.
    pub fn from_static_bytes(bytes: &'static [u8]) -> Result<Self, BanglaError> {
        let payload = strip_magic_slice(bytes)?;
        let map = Map::new(DictBacking::Static(payload))?;
        Ok(Self { map: Some(map) })
    }

    /// Loads a compiled `.fst` dictionary from an owned byte vector.
    pub fn from_vec(bytes: Vec<u8>) -> Result<Self, BanglaError> {
        if bytes.len() < FST_MAGIC.len() || &bytes[..FST_MAGIC.len()] != FST_MAGIC {
            return Err(BanglaError::InvalidDictionary("missing BNFST001 header"));
        }
        let payload = bytes[FST_MAGIC.len()..].to_vec();
        let map = Map::new(DictBacking::Owned(payload))?;
        Ok(Self { map: Some(map) })
    }

    /// Loads and memory-maps a compiled `.fst` dictionary file from disk.
    pub fn from_mmap_path(path: &Path) -> Result<Self, BanglaError> {
        let mapped = mmap::map_readonly_file(path)?;
        if mapped.len() < FST_MAGIC.len() || &mapped[..FST_MAGIC.len()] != FST_MAGIC {
            return Err(BanglaError::InvalidDictionary("missing BNFST001 header"));
        }
        let backing = DictBacking::Mmap {
            map: mapped,
            offset: FST_MAGIC.len(),
        };
        let map = Map::new(backing)?;
        Ok(Self { map: Some(map) })
    }

    /// Returns exact-match frequency weight if `word` exists in the dictionary.
    pub fn exact_freq(&self, word: &str) -> Option<u64> {
        let key = fold_bengali_key(word);
        self.map.as_ref().and_then(|map| map.get(key.as_ref()))
    }

    /// Returns prefix-matched entries sorted by descending frequency, then lexicographically.
    pub fn prefix_matches(&self, prefix: &str, limit: usize) -> Vec<DictCandidate> {
        let Some(map) = self.map.as_ref() else {
            return Vec::new();
        };
        let folded = fold_bengali_key(prefix);
        let prefix_str = folded.as_ref();
        if prefix_str.is_empty() || limit == 0 {
            return Vec::new();
        }
        let aut = Str::new(prefix_str).starts_with();
        let mut stream = map.search(aut).into_stream();
        // Collect a bounded window of matches to rank by frequency without unbounded allocation.
        let scan_cap = limit.saturating_mul(24).max(96);
        let mut results = Vec::new();
        while let Some((key, freq)) = stream.next() {
            if let Ok(word) = std::str::from_utf8(key) {
                results.push(DictCandidate {
                    word: word.to_owned(),
                    frequency: freq,
                });
            }
            if results.len() >= scan_cap {
                break;
            }
        }
        sort_and_truncate(&mut results, limit);
        results
    }

    /// Performs a memory-bounded fuzzy search over the FST dictionary.
    ///
    /// Enforces both a UTF-8 byte query cap (`MAX_LEVENSHTEIN_QUERY_BYTES`),
    /// an edit-distance cap (`MAX_LEVENSHTEIN_DISTANCE`), and a DFA state cap
    /// (`MAX_LEVENSHTEIN_STATES`) via `Levenshtein::new_with_limit`. If the
    /// query exceeds any bound or hits `TooManyStates`, falls back gracefully to
    /// exact + prefix lookup.
    pub fn fuzzy_matches(
        &self,
        query: &str,
        max_edits: u32,
        limit: usize,
    ) -> Vec<DictCandidate> {
        let Some(map) = self.map.as_ref() else {
            return Vec::new();
        };
        let folded = fold_bengali_key(query);
        let query = folded.as_ref();
        if query.is_empty() || limit == 0 {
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

        let mut results = Vec::new();
        let mut seen = HashSet::new();
        if let Some(exact_freq) = self.exact_freq(query) {
            seen.insert(query.to_owned());
            results.push(DictCandidate {
                word: query.to_owned(),
                frequency: exact_freq.saturating_add(1_000_000),
            });
        }

        let scan_cap = limit.saturating_mul(24).max(96);
        let mut stream = map.search(aut).into_stream();
        while let Some((key, freq)) = stream.next() {
            if let Ok(word) = std::str::from_utf8(key) {
                if seen.insert(word.to_owned()) {
                    results.push(DictCandidate {
                        word: word.to_owned(),
                        frequency: freq,
                    });
                }
            }
            if results.len() >= scan_cap {
                break;
            }
        }

        sort_and_truncate(&mut results, limit);
        results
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

fn strip_magic_slice(bytes: &'static [u8]) -> Result<&'static [u8], BanglaError> {
    if bytes.len() < FST_MAGIC.len() || &bytes[..FST_MAGIC.len()] != FST_MAGIC {
        return Err(BanglaError::InvalidDictionary("missing BNFST001 header"));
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
