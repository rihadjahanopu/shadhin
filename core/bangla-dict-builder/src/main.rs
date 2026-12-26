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

enum CliMode {
    RawTsv {
        input: PathBuf,
        output: PathBuf,
    },
    SanitizeOverlay {
        inputs: Vec<PathBuf>,
        output: PathBuf,
        min_consensus: usize,
        default_freq: u64,
    },
    BuildBigram {
        input: PathBuf,
        output: PathBuf,
    },
}

fn parse_args() -> Result<CliMode, BuildError> {
    let mut args = env::args().skip(1);
    let mut input: Option<PathBuf> = None;
    let mut build_bigram = false;
    let mut sanitize_inputs: Vec<PathBuf> = Vec::new();
    let mut output: Option<PathBuf> = None;
    let mut min_consensus: usize = 1;
    let mut default_freq: u64 = 50;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--build-bigram" => {
                build_bigram = true;
            }
            "--input" | "-i" => {
                let val = args
                    .next()
                    .ok_or_else(|| BuildError::Args("missing path after --input".into()))?;
                input = Some(PathBuf::from(val));
            }
            "--sanitize-list" | "-s" => {
                let val = args
                    .next()
                    .ok_or_else(|| BuildError::Args("missing path after --sanitize-list".into()))?;
                sanitize_inputs.push(PathBuf::from(val));
            }
            "--min-consensus" => {
                let val = args.next().ok_or_else(|| {
                    BuildError::Args("missing number after --min-consensus".into())
                })?;
                min_consensus = val
                    .parse::<usize>()
                    .map_err(|_| BuildError::Args(format!("invalid --min-consensus `{val}`")))?
                    .max(1);
            }
            "--default-freq" => {
                let val = args.next().ok_or_else(|| {
                    BuildError::Args("missing number after --default-freq".into())
                })?;
                default_freq = val
                    .parse::<u64>()
                    .map_err(|_| BuildError::Args(format!("invalid --default-freq `{val}`")))?
                    .max(1);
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

    match (build_bigram, input, sanitize_inputs.is_empty(), output) {
        (true, Some(i), true, Some(o)) => Ok(CliMode::BuildBigram {
            input: i,
            output: o,
        }),
        (false, Some(i), true, Some(o)) => Ok(CliMode::RawTsv { input: i, output: o }),
        (false, None, false, Some(o)) => Ok(CliMode::SanitizeOverlay {
            inputs: sanitize_inputs,
            output: o,
            min_consensus,
            default_freq,
        }),
        _ => Err(BuildError::Args(
            "usage: bangla-dict-builder (--input <words.tsv> | --build-bigram --input <bigrams.tsv> | --sanitize-list <words.txt>...) --output <out> [--min-consensus <n>] [--default-freq <f>]".into(),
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

fn run() -> Result<String, BuildError> {
    match parse_args()? {
        CliMode::RawTsv { input, output } => {
            let count = compile_tsv_to_fst(&input, &output)?;
            Ok(format!("Compiled {count} entries into FST dictionary."))
        }
        CliMode::BuildBigram { input, output } => {
            let count = bangla_core::compile_bigrams_tsv_to_bin(&input, &output)
                .map_err(|e| BuildError::Args(e.to_string()))?;
            Ok(format!(
                "Compiled {count} bigram edges into BNBG0001 model."
            ))
        }
        CliMode::SanitizeOverlay {
            inputs,
            output,
            min_consensus,
            default_freq,
        } => {
            let refs: Vec<&Path> = inputs.iter().map(PathBuf::as_path).collect();
            let stats = bangla_core::compile_clean_wordlists_to_fst(
                &refs,
                &output,
                default_freq,
                min_consensus,
            )
            .map_err(|e| BuildError::Args(e.to_string()))?;
            Ok(format!(
                "Sanitized {} lines -> {} unique valid words -> wrote {} entries into overlay FST.",
                stats.scanned_lines, stats.unique_valid_words, stats.written_words
            ))
        }
    }
}

fn main() {
    match run() {
        Ok(msg) => println!("{msg}"),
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

        // Also test `--sanitize-list` multi-file consensus FST build cleanly.
        let txt1 = dir.join("raw1.txt");
        let txt2 = dir.join("raw2.txt");
        let ov_fst = dir.join("overlay.fst");
        fs::write(&txt1, "অনায়াসে\neba.n\nঅকস্মাত্\u{200C}\n").expect("write txt1");
        fs::write(&txt2, "অনায়াসে\nঅনতিবিলম্বে\n").expect("write txt2");
        let stats = bangla_core::compile_clean_wordlists_to_fst(
            &[txt1.as_path(), txt2.as_path()],
            &ov_fst,
            50,
            2,
        )
        .expect("consensus sanitize");
        assert_eq!(stats.written_words, 1);

        let _ = fs::remove_dir_all(&dir);
    }
}
