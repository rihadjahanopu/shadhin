use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use fst::MapBuilder;
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

const FST_MAGIC: &[u8; 8] = b"BNFST001";
const SYLOTI_FST_MAGIC: &[u8; 8] = b"SYFST001";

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
    ConvertBnToSyloti {
        input: PathBuf,
        extra_syloti: Option<PathBuf>,
        output_tsv: Option<PathBuf>,
        output: PathBuf,
    },
}

fn parse_args() -> Result<CliMode, BuildError> {
    let mut args = env::args().skip(1);
    let mut input: Option<PathBuf> = None;
    let mut extra_syloti: Option<PathBuf> = None;
    let mut output_tsv: Option<PathBuf> = None;
    let mut build_bigram = false;
    let mut convert_syloti = false;
    let mut sanitize_inputs: Vec<PathBuf> = Vec::new();
    let mut output: Option<PathBuf> = None;
    let mut min_consensus: usize = 1;
    let mut default_freq: u64 = 50;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--build-bigram" => {
                build_bigram = true;
            }
            "--convert-bn-to-syloti" => {
                convert_syloti = true;
            }
            "--extra-syloti" => {
                let val = args
                    .next()
                    .ok_or_else(|| BuildError::Args("missing path after --extra-syloti".into()))?;
                extra_syloti = Some(PathBuf::from(val));
            }
            "--output-tsv" => {
                let val = args
                    .next()
                    .ok_or_else(|| BuildError::Args("missing path after --output-tsv".into()))?;
                output_tsv = Some(PathBuf::from(val));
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

    match (
        convert_syloti,
        build_bigram,
        input,
        sanitize_inputs.is_empty(),
        output,
    ) {
        (true, false, Some(i), true, Some(o)) => Ok(CliMode::ConvertBnToSyloti {
            input: i,
            extra_syloti,
            output_tsv,
            output: o,
        }),
        (false, true, Some(i), true, Some(o)) => Ok(CliMode::BuildBigram {
            input: i,
            output: o,
        }),
        (false, false, Some(i), true, Some(o)) => Ok(CliMode::RawTsv { input: i, output: o }),
        (false, false, None, false, Some(o)) => Ok(CliMode::SanitizeOverlay {
            inputs: sanitize_inputs,
            output: o,
            min_consensus,
            default_freq,
        }),
        _ => Err(BuildError::Args(
            "usage: bangla-dict-builder (--input <words.tsv> | --convert-bn-to-syloti --input <bn_words.tsv> [--extra-syloti <syl.tsv>] [--output-tsv <out.tsv>] | --build-bigram --input <bigrams.tsv> | --sanitize-list <words.txt>...) --output <out> [--min-consensus <n>] [--default-freq <f>]".into(),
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

fn convert_bn_to_syloti_fst(
    input: &Path,
    extra_syloti: Option<&Path>,
    output_tsv: Option<&Path>,
    output: &Path,
) -> Result<(usize, usize), BuildError> {
    let content = fs::read_to_string(input)?;
    let mut merged: BTreeMap<String, u64> = BTreeMap::new();
    let mut converted_lines = 0usize;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let Some(bn_word) = parts.next().map(str::trim).filter(|w| !w.is_empty()) else {
            continue;
        };
        let freq = parts
            .next()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .filter(|&f| f > 0)
            .unwrap_or(1);
        let syl: String = bangla_core::bengali_to_syloti(bn_word).nfc().collect();
        if !bangla_core::is_valid_syloti_word(&syl) {
            continue;
        }
        converted_lines += 1;
        merged
            .entry(syl)
            .and_modify(|existing| *existing = existing.saturating_add(freq))
            .or_insert(freq);
    }

    if let Some(extra_path) = extra_syloti {
        let extra = fs::read_to_string(extra_path)?;
        for raw_line in extra.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split('\t');
            let Some(syl_raw) = parts.next().map(str::trim).filter(|w| !w.is_empty()) else {
                continue;
            };
            let syl: String = syl_raw.nfc().collect();
            if !bangla_core::is_valid_syloti_word(&syl) {
                continue;
            }
            let freq = parts
                .next()
                .and_then(|s| s.trim().parse::<u64>().ok())
                .filter(|&f| f > 0)
                .unwrap_or(1_000);
            merged
                .entry(syl)
                .and_modify(|existing| {
                    if freq > *existing {
                        *existing = freq;
                    }
                })
                .or_insert(freq);
        }
    }

    if let Some(tsv_path) = output_tsv {
        if let Some(parent) = tsv_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let mut by_freq: Vec<(&str, u64)> = merged.iter().map(|(w, &f)| (w.as_str(), f)).collect();
        by_freq.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        let mut tsv_out = String::with_capacity(merged.len() * 24);
        tsv_out.push_str("# Syloti Nagri offline lexicon (word<TAB>frequency)\n");
        tsv_out.push_str(
            "# Generated from data/bn_words.tsv (CC-0) + clean-room data/syloti_core_words.tsv\n",
        );
        for (word, freq) in by_freq {
            tsv_out.push_str(word);
            tsv_out.push('\t');
            tsv_out.push_str(&freq.to_string());
            tsv_out.push('\n');
        }
        fs::write(tsv_path, tsv_out)?;
    }

    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let file = File::create(output)?;
    let mut writer = BufWriter::new(file);
    writer.write_all(SYLOTI_FST_MAGIC)?;
    writer.flush()?;

    let inner = writer.into_inner().map_err(|e| e.into_error())?;
    let mut builder = MapBuilder::new(inner)?;
    let unique = merged.len();
    for (word, freq) in merged {
        builder.insert(word.as_bytes(), freq)?;
    }
    builder.finish()?;
    Ok((converted_lines, unique))
}

fn run() -> Result<String, BuildError> {
    match parse_args()? {
        CliMode::RawTsv { input, output } => {
            let count = compile_tsv_to_fst(&input, &output)?;
            Ok(format!("Compiled {count} entries into FST dictionary."))
        }
        CliMode::ConvertBnToSyloti {
            input,
            extra_syloti,
            output_tsv,
            output,
        } => {
            let (converted, unique) = convert_bn_to_syloti_fst(
                &input,
                extra_syloti.as_deref(),
                output_tsv.as_deref(),
                &output,
            )?;
            Ok(format!(
                "Converted {converted} Bengali words -> {unique} unique Syloti Nagri entries in SYFST001 FST."
            ))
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

    #[test]
    fn converts_bn_words_and_merges_core_syloti_into_syfst() {
        let dir = env::temp_dir().join(format!("syloti_dict_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let bn = dir.join("bn.tsv");
        let extra = dir.join("extra.tsv");
        let out_tsv = dir.join("syl.tsv");
        let out_fst = dir.join("syl.fst");

        // `নিন` and `ণিন` collapse to `ꠘꠤꠘ`, summing frequencies (200 + 300 = 500).
        fs::write(&bn, "নিন\t200\nণিন\t300\nবাংলা\t900\n").expect("write bn");
        fs::write(&extra, "ꠍꠤꠟꠐꠤ\t9999\n").expect("write extra");

        let (converted, unique) =
            convert_bn_to_syloti_fst(&bn, Some(&extra), Some(&out_tsv), &out_fst)
                .expect("convert syloti");
        assert_eq!(converted, 3);
        assert_eq!(unique, 3);

        let bytes = fs::read(&out_fst).expect("read fst");
        assert_eq!(&bytes[..8], SYLOTI_FST_MAGIC);
        let map = fst::Map::new(&bytes[8..]).expect("open fst");
        assert_eq!(map.get("ꠘꠤꠘ"), Some(500));
        assert_eq!(map.get("ꠛꠣꠋꠟꠣ"), Some(900));
        assert_eq!(map.get("ꠍꠤꠟꠐꠤ"), Some(9999));

        let _ = fs::remove_dir_all(&dir);
    }
}
