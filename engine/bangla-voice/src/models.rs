use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::VoiceError;
use crate::pure_fetch::{extract_tar_bz2, fetch_url_to_file, MAX_MODEL_DOWNLOAD_BYTES};

/// Offline model bundle descriptor strictly using permissive (`MIT` / `Apache-2.0`) weights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelPackSpec {
    pub id: &'static str,
    pub display_name: &'static str,
    pub architecture: &'static str,
    pub license: &'static str,
    pub approx_size_mb: u32,
    pub url: &'static str,
    pub sha256_hint: &'static str,
    pub required_files: &'static [&'static str],
    pub is_archive: bool,
    pub multi_files: &'static [(&'static str, &'static str)],
}

/// Curated permissive model catalog (never checked into Git; downloaded on explicit user trigger).
pub static MODEL_CATALOG: &[ModelPackSpec] = &[
    ModelPackSpec {
        id: "silero-vad-v5",
        display_name: "Silero VAD v5.1.2 (ONNX Speech Gate)",
        architecture: "Silero VAD LSTM ONNX",
        license: "MIT",
        approx_size_mb: 2,
        url: "https://github.com/snakers4/silero-vad/raw/v5.1.2/src/silero_vad/data/silero_vad.onnx",
        sha256_hint: "2623a2953f6ff3d2c1e61740c6cdb7168133479b267dfef114a4a3cc5bdd788f",
        required_files: &["silero_vad.onnx"],
        is_archive: false,
        multi_files: &[],
    },
    ModelPackSpec {
        id: "zipformer-bn-int8",
        display_name: "Bengali Streaming Zipformer (Fast Primary Transducer)",
        architecture: "Zipformer2 Transducer ONNX",
        license: "Apache-2.0",
        approx_size_mb: 84,
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-streaming-zipformer-bn-vosk-2026-02-09.tar.bz2",
        sha256_hint: "",
        required_files: &["encoder.onnx", "decoder.onnx", "joiner.onnx", "tokens.txt"],
        is_archive: true,
        multi_files: &[],
    },
    ModelPackSpec {
        id: "whisper-turbo-bn-q5",
        display_name: "Whisper-Large-v3-Turbo Q4 (Second-Pass Verifier)",
        architecture: "Whisper Encoder-Decoder ONNX (128-Mel)",
        license: "Apache-2.0",
        approx_size_mb: 760,
        url: "https://huggingface.co/onnx-community/whisper-large-v3-turbo",
        sha256_hint: "",
        required_files: &["encoder_model.onnx", "decoder_model.onnx", "vocab.json"],
        is_archive: false,
        multi_files: &[
            (
                "encoder_model.onnx",
                "https://huggingface.co/onnx-community/whisper-large-v3-turbo/resolve/main/onnx/encoder_model_q4.onnx",
            ),
            (
                "decoder_model.onnx",
                "https://huggingface.co/onnx-community/whisper-large-v3-turbo/resolve/main/onnx/decoder_model_q4.onnx",
            ),
            (
                "vocab.json",
                "https://huggingface.co/onnx-community/whisper-large-v3-turbo/resolve/main/vocab.json",
            ),
        ],
    },
];

/// Installed state for one catalog pack under `models_dir`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelPackStatus {
    pub id: &'static str,
    pub display_name: &'static str,
    pub license: &'static str,
    pub approx_size_mb: u32,
    pub pack_dir: PathBuf,
    pub installed: bool,
    pub missing_files: Vec<String>,
}

pub fn find_pack_spec(id: &str) -> Option<&'static ModelPackSpec> {
    MODEL_CATALOG.iter().find(|spec| spec.id == id)
}

/// Checks whether a pack's required model artifacts exist under `models_dir/<id>`.
pub fn inspect_pack_status(models_dir: &Path, spec: &ModelPackSpec) -> ModelPackStatus {
    let pack_dir = models_dir.join(spec.id);
    let mut missing = Vec::new();
    for &fname in spec.required_files {
        if !find_file_in_pack_dir(&pack_dir, fname).is_some_and(|p| p.is_file()) {
            missing.push(fname.to_owned());
        }
    }
    ModelPackStatus {
        id: spec.id,
        display_name: spec.display_name,
        license: spec.license,
        approx_size_mb: spec.approx_size_mb,
        pack_dir,
        installed: missing.is_empty(),
        missing_files: missing,
    }
}

pub fn inspect_all_packs(models_dir: &Path) -> Vec<ModelPackStatus> {
    MODEL_CATALOG
        .iter()
        .map(|spec| inspect_pack_status(models_dir, spec))
        .collect()
}

fn matches_pack_file(path: &Path, target_name: &str) -> bool {
    if !path.is_file() {
        return false;
    }
    let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if fname == target_name {
        return true;
    }
    // Handle quantized/epoch suffix conventions like `encoder-epoch-99-avg-1.int8.onnx` matching `encoder.onnx`.
    if let Some(stem) = target_name.strip_suffix(".onnx") {
        return fname.starts_with(stem) && fname.ends_with(".onnx");
    }
    false
}

/// Locates a named model file either directly inside `pack_dir` or one directory level nested
/// (e.g. extracted `.tar.bz2` archive folders from `sherpa-onnx` releases).
pub fn find_file_in_pack_dir(pack_dir: &Path, file_name: &str) -> Option<PathBuf> {
    let direct = pack_dir.join(file_name);
    if direct.is_file() {
        return Some(direct);
    }
    let Ok(entries) = fs::read_dir(pack_dir) else {
        return None;
    };
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            subdirs.push(path);
        } else if matches_pack_file(&path, file_name) {
            return Some(path);
        }
    }
    for sub in subdirs {
        let nested_direct = sub.join(file_name);
        if nested_direct.is_file() {
            return Some(nested_direct);
        }
        if let Ok(inner_entries) = fs::read_dir(&sub) {
            for inner in inner_entries.flatten() {
                let p = inner.path();
                if matches_pack_file(&p, file_name) {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Computes lowercase hex SHA-256 of any artifact on disk cleanly via bounded buffered reads.
pub fn compute_file_sha256(path: &Path) -> Result<String, VoiceError> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    Ok(hex)
}

/// Verifies `path` matches `expected_sha256` (case-insensitive) when non-empty.
pub fn verify_file_sha256(path: &Path, expected_sha256: &str) -> Result<String, VoiceError> {
    let actual = compute_file_sha256(path)?;
    let expected = expected_sha256.trim().to_ascii_lowercase();
    if !expected.is_empty() && actual != expected {
        return Err(VoiceError::IntegrityMismatch { expected, actual });
    }
    Ok(actual)
}

fn download_and_verify(url: &str, dest: &Path, expected_sha256: &str) -> Result<(), VoiceError> {
    fetch_url_to_file(url, dest, MAX_MODEL_DOWNLOAD_BYTES)?;
    if let Err(err) = verify_file_sha256(dest, expected_sha256) {
        let _ = fs::remove_file(dest);
        return Err(err);
    }
    Ok(())
}

/// Downloads an explicitly requested single-file or `.tar.bz2` archive pack purely in-process
/// (`ureq` + `rustls` + `bzip2-rs` + `tar`) into `models_dir/<id>`, triggered only on user demand.
pub fn download_and_install_pack(models_dir: &Path, pack_id: &str) -> Result<PathBuf, VoiceError> {
    let spec = find_pack_spec(pack_id)
        .ok_or_else(|| VoiceError::Config(format!("Unknown model pack `{pack_id}`")))?;
    let pack_dir = models_dir.join(spec.id);
    fs::create_dir_all(&pack_dir)?;

    if !spec.is_archive && spec.required_files.len() == 1 {
        let target_file = pack_dir.join(spec.required_files[0]);
        download_and_verify(spec.url, &target_file, spec.sha256_hint)?;
        return Ok(pack_dir);
    }

    if spec.is_archive {
        let archive_tmp = pack_dir.join(".pack.tar.bz2");
        download_and_verify(spec.url, &archive_tmp, spec.sha256_hint)?;
        let unpack_res = extract_tar_bz2(&archive_tmp, &pack_dir);
        let _ = fs::remove_file(&archive_tmp);
        unpack_res?;
        return Ok(pack_dir);
    }

    if !spec.multi_files.is_empty() {
        for &(local_name, file_url) in spec.multi_files {
            let target_file = pack_dir.join(local_name);
            if target_file.is_file() {
                continue;
            }
            download_and_verify(file_url, &target_file, "")?;
        }
        return Ok(pack_dir);
    }

    Err(VoiceError::Config(format!(
        "No downloadable artifact rule for `{}` (`{}`)",
        spec.id, spec.url
    )))
}

/// Summary returned by one-click `setup_offline_voice` installer.
#[derive(Debug, Clone)]
pub struct VoiceSetupReport {
    pub runtime: &'static str,
    pub vad_dir: PathBuf,
    pub asr_dir: PathBuf,
}

/// One-click end-user production setup: downloads Silero VAD v5.1.2 (2 MB)
/// and Bengali Zipformer INT8 (84 MB) purely in-process into `models_dir`.
pub fn setup_offline_voice(models_dir: &Path) -> Result<VoiceSetupReport, VoiceError> {
    let vad_dir = models_dir.join("silero-vad-v5");
    let vad_ready = find_pack_spec("silero-vad-v5")
        .is_some_and(|spec| inspect_pack_status(models_dir, spec).installed);
    if !vad_ready {
        download_and_install_pack(models_dir, "silero-vad-v5")?;
    }

    let asr_dir = models_dir.join("zipformer-bn-int8");
    let asr_ready = find_pack_spec("zipformer-bn-int8")
        .is_some_and(|spec| inspect_pack_status(models_dir, spec).installed);
    if !asr_ready {
        download_and_install_pack(models_dir, "zipformer-bn-int8")?;
    }

    Ok(VoiceSetupReport {
        runtime: "Pure-Rust pure_nn (0 external binaries)",
        vad_dir,
        asr_dir,
    })
}
