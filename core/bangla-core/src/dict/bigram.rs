//! Read-only quantized Bengali corpus bigram language model (`BNBG0001`).
//!
//! Uses a sorted vocabulary + sorted `(prev_id, next_id, score_x100)` edge table for
//! zero-allocation `O(log N)` lookup and bounded `mmap` loading via `dict::mmap`.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

use memmap2::Mmap;

use crate::dict::fold_bengali_key;
use crate::error::BanglaError;

/// Binary magic header for compiled Bengali corpus bigram models.
pub const BIGRAM_MAGIC: &[u8; 8] = b"BNBG0001";

/// File name for an optional user/release corpus bigram table inside config directory.
pub const BIGRAM_FILENAME: &str = "bn_bigram.bin";

/// Hard upper bound (16 MiB) on mmap/loaded bigram model files.
pub const MAX_BIGRAM_FILE_BYTES: usize = 16 * 1024 * 1024;

const HEADER_BYTES: usize = 24;
const MAX_VOCAB_WORDS: usize = 100_000;
const MAX_BIGRAM_EDGES: usize = 1_000_000;

/// Single quantized bigram edge (`score = score_x100 as f32 / 100.0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BigramEdge {
    pub prev_id: u32,
    pub next_id: u32,
    pub score_x100: u16,
}

#[derive(Debug)]
enum BigramBacking {
    Owned(Vec<u8>),
    Mmap(Mmap),
}

impl AsRef<[u8]> for BigramBacking {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::Owned(v) => v.as_slice(),
            Self::Mmap(m) => m.as_ref(),
        }
    }
}

/// Read-only memory-mapped or owned quantized Bengali bigram language model.
#[derive(Debug)]
pub struct BigramModel {
    backing: BigramBacking,
    vocab_offsets: Vec<(u32, u16)>,
    edges_offset: usize,
    edge_count: usize,
}

impl BigramModel {
    /// Loads and validates a `BNBG0001` bigram model from disk via read-only `mmap`.
    pub fn from_mmap_path(path: &Path) -> Result<Self, BanglaError> {
        let meta = fs::metadata(path)?;
        if meta.len() > MAX_BIGRAM_FILE_BYTES as u64 {
            return Err(BanglaError::InvalidDictionary(
                "bigram model exceeds 16 MiB safety cap",
            ));
        }
        let mapped = super::mmap::map_readonly_file(path)?;
        Self::parse_backing(BigramBacking::Mmap(mapped))
    }

    /// Loads and validates a `BNBG0001` bigram model from an owned byte vector.
    pub fn from_vec(bytes: Vec<u8>) -> Result<Self, BanglaError> {
        if bytes.len() > MAX_BIGRAM_FILE_BYTES {
            return Err(BanglaError::InvalidDictionary(
                "bigram model exceeds 16 MiB safety cap",
            ));
        }
        Self::parse_backing(BigramBacking::Owned(bytes))
    }

    /// Returns the number of indexed bigram transitions.
    pub fn edge_count(&self) -> usize {
        self.edge_count
    }

    /// Returns the number of vocabulary words.
    pub fn vocab_len(&self) -> usize {
        self.vocab_offsets.len()
    }

    /// Returns quantized log-probability/association score (`>= 0.0`) for `(prev, next)`.
    pub fn bigram_score(&self, prev: &str, next: &str) -> f32 {
        let p_fold = fold_bengali_key(prev.trim());
        let n_fold = fold_bengali_key(next.trim());
        let (Some(pid), Some(nid)) = (self.word_id(p_fold.as_ref()), self.word_id(n_fold.as_ref()))
        else {
            return 0.0;
        };
        let bytes = self.backing.as_ref();
        let mut lo = 0usize;
        let mut hi = self.edge_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let edge = read_edge(bytes, self.edges_offset, mid);
            match (edge.prev_id, edge.next_id).cmp(&(pid, nid)) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => return f32::from(edge.score_x100) / 100.0,
            }
        }
        0.0
    }

    /// Returns up to `limit` highest-scoring next words following `prev`.
    pub fn top_next_words(&self, prev: &str, limit: usize) -> Vec<(&str, f32)> {
        if limit == 0 || self.edge_count == 0 {
            return Vec::new();
        }
        let p_fold = fold_bengali_key(prev.trim());
        let Some(pid) = self.word_id(p_fold.as_ref()) else {
            return Vec::new();
        };
        let bytes = self.backing.as_ref();
        let mut lo = 0usize;
        let mut hi = self.edge_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if read_edge(bytes, self.edges_offset, mid).prev_id < pid {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }

        let mut out: Vec<(&str, f32)> = Vec::new();
        let mut idx = lo;
        while idx < self.edge_count {
            let edge = read_edge(bytes, self.edges_offset, idx);
            if edge.prev_id != pid {
                break;
            }
            if let Some(word) = self.word_at(edge.next_id as usize) {
                out.push((word, f32::from(edge.score_x100) / 100.0));
            }
            idx += 1;
            if out.len() >= limit.saturating_mul(16).max(64) {
                break;
            }
        }
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        out.truncate(limit);
        out
    }

    fn word_id(&self, word: &str) -> Option<u32> {
        let mut lo = 0usize;
        let mut hi = self.vocab_offsets.len();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let cur = self.word_at(mid)?;
            match cur.cmp(word) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => return Some(mid as u32),
            }
        }
        None
    }

    fn word_at(&self, idx: usize) -> Option<&str> {
        let &(off, len) = self.vocab_offsets.get(idx)?;
        let start = off as usize;
        let end = start.checked_add(usize::from(len))?;
        let slice = self.backing.as_ref().get(start..end)?;
        std::str::from_utf8(slice).ok()
    }

    fn parse_backing(backing: BigramBacking) -> Result<Self, BanglaError> {
        let bytes = backing.as_ref();
        if bytes.len() < HEADER_BYTES {
            return Err(BanglaError::InvalidDictionary("bigram header truncated"));
        }
        if &bytes[..8] != BIGRAM_MAGIC {
            return Err(BanglaError::InvalidDictionary("missing BNBG0001 header"));
        }
        let vocab_count = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
        let edge_count = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
        let expected_crc = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        if vocab_count > MAX_VOCAB_WORDS || edge_count > MAX_BIGRAM_EDGES {
            return Err(BanglaError::InvalidDictionary(
                "bigram table exceeds safety bounds",
            ));
        }
        if crc32_ieee(&bytes[HEADER_BYTES..]) != expected_crc {
            return Err(BanglaError::InvalidDictionary("bigram CRC32 mismatch"));
        }

        let mut pos = HEADER_BYTES;
        let mut vocab_offsets = Vec::with_capacity(vocab_count);
        for _ in 0..vocab_count {
            let len_bytes = bytes
                .get(pos..pos + 2)
                .ok_or(BanglaError::InvalidDictionary("truncated bigram vocab len"))?;
            let slen = u16::from_le_bytes([len_bytes[0], len_bytes[1]]);
            pos += 2;
            let end = pos
                .checked_add(usize::from(slen))
                .ok_or(BanglaError::InvalidDictionary("bigram vocab overflow"))?;
            let word_bytes = bytes.get(pos..end).ok_or(BanglaError::InvalidDictionary(
                "truncated bigram vocab word",
            ))?;
            if std::str::from_utf8(word_bytes).is_err() {
                return Err(BanglaError::InvalidDictionary(
                    "invalid UTF-8 in bigram vocab",
                ));
            }
            vocab_offsets.push((pos as u32, slen));
            pos = end;
        }

        let edges_offset = pos;
        let edges_bytes = edge_count
            .checked_mul(10)
            .ok_or(BanglaError::InvalidDictionary("bigram edge size overflow"))?;
        if edges_offset.checked_add(edges_bytes) != Some(bytes.len()) {
            return Err(BanglaError::InvalidDictionary(
                "bigram edge payload length mismatch",
            ));
        }

        Ok(Self {
            backing,
            vocab_offsets,
            edges_offset,
            edge_count,
        })
    }
}

/// Compiles sanitized `(prev, next, count)` bigram TSV rows into a `BNBG0001` binary file.
pub fn compile_bigrams_tsv_to_bin(input: &Path, output: &Path) -> Result<usize, BanglaError> {
    let content = crate::fs_util::read_bounded_regular_string(input, 64 * 1024 * 1024)
        .map_err(|_| BanglaError::InvalidDictionary("failed reading bigram TSV"))?;
    let mut pairs: BTreeMap<(String, String), f64> = BTreeMap::new();
    let mut vocab_set: BTreeMap<String, ()> = BTreeMap::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut cols = line.split('\t');
        let (Some(p_raw), Some(n_raw)) = (cols.next(), cols.next()) else {
            continue;
        };
        let Some(p) = super::sanitize_lexicon_token(p_raw) else {
            continue;
        };
        let Some(n) = super::sanitize_lexicon_token(n_raw) else {
            continue;
        };
        let weight = cols
            .next()
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|w| w.is_finite() && *w > 0.0)
            .unwrap_or(1.0);
        vocab_set.insert(p.clone(), ());
        vocab_set.insert(n.clone(), ());
        pairs
            .entry((p, n))
            .and_modify(|prev| *prev = prev.max(weight))
            .or_insert(weight);
    }

    if vocab_set.len() > MAX_VOCAB_WORDS || pairs.len() > MAX_BIGRAM_EDGES {
        return Err(BanglaError::InvalidDictionary(
            "bigram TSV exceeds maximum capacity",
        ));
    }

    let vocab: Vec<String> = vocab_set.into_keys().collect();
    let ids: HashMap<&str, u32> = vocab
        .iter()
        .enumerate()
        .map(|(i, s)| (s.as_str(), i as u32))
        .collect();

    let mut payload = Vec::with_capacity(vocab.len() * 16 + pairs.len() * 10);
    for w in &vocab {
        let b = w.as_bytes();
        let len = b.len().min(u16::MAX as usize) as u16;
        payload.extend_from_slice(&len.to_le_bytes());
        payload.extend_from_slice(&b[..len as usize]);
    }
    let mut edges: Vec<BigramEdge> = Vec::with_capacity(pairs.len());
    for ((p, n), raw_w) in pairs {
        if let (Some(&pid), Some(&nid)) = (ids.get(p.as_str()), ids.get(n.as_str())) {
            let scaled = (raw_w.ln_1p() * 100.0)
                .round()
                .clamp(1.0, f64::from(u16::MAX)) as u16;
            edges.push(BigramEdge {
                prev_id: pid,
                next_id: nid,
                score_x100: scaled,
            });
        }
    }
    edges.sort_unstable_by_key(|e| (e.prev_id, e.next_id));
    for e in &edges {
        payload.extend_from_slice(&e.prev_id.to_le_bytes());
        payload.extend_from_slice(&e.next_id.to_le_bytes());
        payload.extend_from_slice(&e.score_x100.to_le_bytes());
    }

    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let crc = crc32_ieee(&payload);
    let file = File::create(output)?;
    let mut writer = BufWriter::new(file);
    writer.write_all(BIGRAM_MAGIC)?;
    writer.write_all(&(vocab.len() as u32).to_le_bytes())?;
    writer.write_all(&(edges.len() as u32).to_le_bytes())?;
    writer.write_all(&crc.to_le_bytes())?;
    writer.write_all(&0u32.to_le_bytes())?;
    writer.write_all(&payload)?;
    writer.flush()?;
    Ok(edges.len())
}

fn read_edge(bytes: &[u8], base: usize, idx: usize) -> BigramEdge {
    let off = base + idx * 10;
    let slice = bytes.get(off..off + 10).unwrap_or(&[0u8; 10]);
    BigramEdge {
        prev_id: u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]),
        next_id: u32::from_le_bytes([slice[4], slice[5], slice[6], slice[7]]),
        score_x100: u16::from_le_bytes([slice[8], slice[9]]),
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
    fn compiles_and_queries_quantized_bigram_model() {
        let dir = std::env::temp_dir().join(format!("shadhin_bigram_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let tsv = dir.join("bigrams.tsv");
        let bin = dir.join("bn_bigram.bin");
        fs::write(
            &tsv,
            "# sample\nআমি\tভালো\t500\nআমি\tজানি\t120\nভালো\tআছি\t800\n",
        )
        .expect("write tsv");

        let count = compile_bigrams_tsv_to_bin(&tsv, &bin).expect("compile");
        assert_eq!(count, 3);
        let model = BigramModel::from_mmap_path(&bin).expect("mmap load");
        assert!(model.bigram_score("আমি", "ভালো") > model.bigram_score("আমি", "জানি"));
        let top = model.top_next_words("আমি", 2);
        assert_eq!(top.first().map(|(w, _)| *w), Some("ভালো"));
        assert_eq!(model.bigram_score("ভালো", "অজানা"), 0.0);
        let _ = fs::remove_dir_all(&dir);
    }
}
