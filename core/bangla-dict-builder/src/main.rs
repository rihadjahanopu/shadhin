use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use fst::MapBuilder;
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

const FST_MAGIC: &[u8; 8] = b"BNFST001";

#[derive(Debug, Error)]
enum BuildError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("FST build error: {0}")]
    Fst(#[from] fst::Error),
    #[error("invalid arguments: {0}")]
    Args(String),
}

fn parse_args() -> Result<(PathBuf, PathBuf), BuildError> {
    let mut args = env::args().skip(1);
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--input" | "-i" => {
                let val = args
                    .next()
                    .ok_or_else(|| BuildError::Args("missing path after --input".into()))?;
                input = Some(PathBuf::from(val));
            }
            "--output" | "-o" => {
                let val = args
                    .next()
                    .ok_or_else(|| BuildError::Args("missing path after --output".into()))?;
                output = Some(PathBuf::from(val));
            }
            other => {
                return Err(BuildError::Args(format!("unknown flag `{other}`")));
            }
        }
    }

    match (input, output) {
        (Some(i), Some(o)) => Ok((i, o)),
        _ => Err(BuildError::Args(
            "usage: bangla-dict-builder --input <words.tsv> --output <out.fst>".into(),
        )),
    }
}

fn compile_tsv_to_fst(input: &Path, output: &Path) -> Result<usize, BuildError> {
    let content = fs::read_to_string(input)?;
    let mut sorted: BTreeMap<String, u64> = BTreeMap::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let word: String = match parts.next() {
            Some(w) if !w.trim().is_empty() => w.trim().nfc().collect(),
            _ => continue,
        };
        let freq = parts
            .next()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(1);

        sorted
            .entry(word)
            .and_modify(|existing| {
                if freq > *existing {
                    *existing = freq;
                }
            })
            .or_insert(freq);
    }

    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let file = File::create(output)?;
    let mut writer = BufWriter::new(file);
    writer.write_all(FST_MAGIC)?;
    writer.flush()?;

    let inner = writer.into_inner().map_err(|e| e.into_error())?;
    let mut builder = MapBuilder::new(inner)?;
    let count = sorted.len();
    for (word, freq) in sorted {
        builder.insert(word.as_bytes(), freq)?;
    }
    builder.finish()?;
    Ok(count)
}

fn main() {
    match parse_args().and_then(|(i, o)| compile_tsv_to_fst(&i, &o)) {
        Ok(count) => println!("Compiled {count} entries into FST dictionary."),
        Err(err) => {
            eprintln!("bangla-dict-builder error: {err}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_deduplicated_sorted_fst() {
        let dir = env::temp_dir().join(format!("bangla_dict_test_{}", std::process::id()));
        fs::create_dir_all(&dir).expect("create temp dir");
        let tsv = dir.join("words.tsv");
        let fst_path = dir.join("out.fst");
        fs::write(&tsv, "# comment\nবাংলা\t500\nআমি\t900\nবাংলা\t800\n").expect("write tsv");

        let count = compile_tsv_to_fst(&tsv, &fst_path).expect("compile fst");
        assert_eq!(count, 2);

        let bytes = fs::read(&fst_path).expect("read fst");
        assert_eq!(&bytes[..8], FST_MAGIC);
        let map = fst::Map::new(&bytes[8..]).expect("open fst");
        assert_eq!(map.get("আমি"), Some(900));
        assert_eq!(map.get("বাংলা"), Some(800));

        let _ = fs::remove_dir_all(&dir);
    }
}
