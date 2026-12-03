use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::error::VoiceError;

/// Maximum downloaded artifact size allowed (2 GiB safety cap).
pub const MAX_MODEL_DOWNLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024;

fn build_tls_agent() -> Result<ureq::Agent, VoiceError> {
    let cert_res = rustls_native_certs::load_native_certs();
    if cert_res.certs.is_empty() {
        let detail = cert_res
            .errors
            .first()
            .map_or_else(|| "no system root certificates found".to_owned(), ToString::to_string);
        return Err(VoiceError::Config(format!(
            "Cannot initialize HTTPS TLS roots without system CAs: {detail}"
        )));
    }
    let certs: Vec<ureq::tls::Certificate<'static>> = cert_res
        .certs
        .into_iter()
        .map(|c| ureq::tls::Certificate::from_der(c.as_ref()).to_owned())
        .collect();

    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .root_certs(ureq::tls::RootCerts::new_with_certs(&certs))
        .unversioned_rustls_crypto_provider(crypto)
        .build();

    let cfg = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_body(Some(Duration::from_secs(300)))
        .build();
    Ok(cfg.into())
}

/// Streams an HTTPS/HTTP download purely in-process using `ureq` + `rustls` + OS root certs
/// into a temporary `.part` file and atomically renames it to `dest` on success.
pub fn fetch_url_to_file(url: &str, dest: &Path, max_bytes: u64) -> Result<u64, VoiceError> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(VoiceError::Config(format!("Unsupported download scheme: {url}")));
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }

    let agent = build_tls_agent()?;
    let fname = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("download.bin");
    let part_path = dest.with_file_name(format!(".{fname}.part"));
    let _ = fs::remove_file(&part_path);

    let mut resp = agent
        .get(url)
        .header("User-Agent", "bangla-voice/0.1 (pure-rust)")
        .call()
        .map_err(|e| VoiceError::Config(format!("HTTP request failed for `{url}`: {e}")))?;

    let mut reader = resp.body_mut().as_reader();
    let res = (|| -> Result<u64, VoiceError> {
        let mut out = File::create(&part_path)?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut total = 0_u64;
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            total = total.saturating_add(n as u64);
            if total > max_bytes {
                return Err(VoiceError::Config(format!(
                    "Download `{url}` exceeded size limit ({max_bytes} bytes)"
                )));
            }
            out.write_all(&buf[..n])?;
        }
        out.flush()?;
        Ok(total)
    })();

    match res {
        Ok(bytes) => {
            fs::rename(&part_path, dest)?;
            Ok(bytes)
        }
        Err(err) => {
            let _ = fs::remove_file(&part_path);
            Err(err)
        }
    }
}

fn sanitize_archive_rel_path(rel: &Path) -> Option<PathBuf> {
    let mut clean = PathBuf::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (!clean.as_os_str().is_empty()).then_some(clean)
}

/// Safely extracts regular files and directories from a `.tar.bz2` archive using pure Rust
/// (`bzip2-rs` + `tar`) while blocking path traversal, symlinks, and external binaries.
pub fn extract_tar_bz2(archive_path: &Path, dest_dir: &Path) -> Result<usize, VoiceError> {
    fs::create_dir_all(dest_dir)?;
    let file = File::open(archive_path)?;
    let bz = bzip2_rs::DecoderReader::new(BufReader::new(file));
    let mut archive = tar::Archive::new(bz);
    let mut extracted_files = 0_usize;

    let entries = archive
        .entries()
        .map_err(|e| VoiceError::Config(format!("Failed reading tar archive {}: {e}", archive_path.display())))?;
    for entry_res in entries {
        let mut entry = entry_res
            .map_err(|e| VoiceError::Config(format!("Corrupt tar entry in {}: {e}", archive_path.display())))?;
        let entry_path = entry
            .path()
            .map_err(|e| VoiceError::Config(format!("Invalid archive entry path: {e}")))?;
        let Some(clean_rel) = sanitize_archive_rel_path(&entry_path) else {
            return Err(VoiceError::Config(format!(
                "Unsafe path `{}` rejected inside archive {}",
                entry_path.display(),
                archive_path.display()
            )));
        };
        let target = dest_dir.join(clean_rel);
        let entry_type = entry.header().entry_type();
        if entry_type.is_dir() {
            fs::create_dir_all(&target)?;
        } else if entry_type.is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = File::create(&target)?;
            io::copy(&mut entry, &mut out)?;
            out.flush()?;
            extracted_files += 1;
        }
    }

    if extracted_files == 0 {
        return Err(VoiceError::Config(format!(
            "Archive {} contained zero extractable model files",
            archive_path.display()
        )));
    }
    Ok(extracted_files)
}

#[cfg(test)]
mod tests {
    use super::sanitize_archive_rel_path;
    use std::path::Path;

    #[test]
    fn sanitize_rejects_traversal_and_absolute_paths() {
        assert!(sanitize_archive_rel_path(Path::new("../escape.onnx")).is_none());
        assert!(sanitize_archive_rel_path(Path::new("a/../../escape.onnx")).is_none());
        assert!(sanitize_archive_rel_path(Path::new("/etc/passwd")).is_none());
        assert_eq!(
            sanitize_archive_rel_path(Path::new("./zipformer/encoder.onnx")).as_deref(),
            Some(Path::new("zipformer/encoder.onnx"))
        );
    }
}
