use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::error::VoiceError;

/// Maximum downloaded artifact size allowed (2 GiB safety cap).
pub const MAX_MODEL_DOWNLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Maximum total decompressed archive payload allowed (1.5 GiB safety cap).
pub const MAX_ARCHIVE_DECOMPRESSED_BYTES: u64 = 1500 * 1024 * 1024;

static FETCH_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn build_tls_agent(max_redirects: u32, timeout_recv_secs: u64) -> Result<ureq::Agent, VoiceError> {
    let cert_res = rustls_native_certs::load_native_certs();
    if cert_res.certs.is_empty() {
        let detail = cert_res.errors.first().map_or_else(
            || "no system root certificates found".to_owned(),
            ToString::to_string,
        );
        return Err(VoiceError::Config(format!(
            "Cannot initialize HTTPS TLS roots without system CAs: {detail}"
        )));
    }
    let certs: Vec<ureq::tls::Certificate<'static>> = cert_res
        .certs
        .into_iter()
        .map(|c| ureq::tls::Certificate::from_der(c.as_ref()).to_owned())
        .collect();

    // Cross-platform CI/release builds (including Windows GNU cross-checks) intentionally keep
    // `*ring*` to avoid requiring NASM/CMake toolchains for `aws-lc-sys`.
    #[allow(deprecated)]
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .root_certs(ureq::tls::RootCerts::new_with_certs(&certs))
        .unversioned_rustls_crypto_provider(crypto)
        .build();

    let cfg = ureq::Agent::config_builder()
        .tls_config(tls)
        .max_redirects(max_redirects)
        .http_status_as_error(max_redirects > 0)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_body(Some(Duration::from_secs(timeout_recv_secs)))
        .build();
    Ok(cfg.into())
}

/// Fetches a small HTTPS text resource (such as a `.sha256` manifest) purely in-process.
pub fn fetch_url_to_string(url: &str, max_bytes: u64) -> Result<String, VoiceError> {
    if !url.starts_with("https://") {
        return Err(VoiceError::Config(format!(
            "Only HTTPS URLs are allowed for text fetches: {url}"
        )));
    }
    let agent = build_tls_agent(10, 30)?;
    let mut resp = agent
        .get(url)
        .header("User-Agent", "shadhin-updater/0.1 (pure-rust)")
        .call()
        .map_err(|e| VoiceError::Config(format!("HTTP request failed for `{url}`: {e}")))?;

    let bounded = resp
        .body_mut()
        .as_reader()
        .take(max_bytes.saturating_add(1));
    let mut buf = Vec::new();
    bounded
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut buf)?;
    if buf.len() as u64 > max_bytes {
        return Err(VoiceError::Config(format!(
            "Response from `{url}` exceeded size limit ({max_bytes} bytes)"
        )));
    }
    String::from_utf8(buf)
        .map_err(|e| VoiceError::Config(format!("Non-UTF-8 response from `{url}`: {e}")))
}

/// Issues a non-following HTTPS GET request and returns the `Location` redirect header
/// (used to resolve GitHub's `/releases/latest` -> `/releases/tag/vX.Y.Z` without API quota).
pub fn resolve_redirect_location(url: &str) -> Result<String, VoiceError> {
    if !url.starts_with("https://") {
        return Err(VoiceError::Config(format!(
            "Only HTTPS URLs are allowed for redirect checks: {url}"
        )));
    }
    let agent = build_tls_agent(0, 20)?;
    let resp = agent
        .get(url)
        .header("User-Agent", "shadhin-updater/0.1 (pure-rust)")
        .call()
        .map_err(|e| VoiceError::Config(format!("HTTP request failed for `{url}`: {e}")))?;

    let status = resp.status().as_u16();
    if !matches!(status, 301 | 302 | 303 | 307 | 308) {
        return Err(VoiceError::Config(format!(
            "Expected redirect from `{url}`, received HTTP {status}"
        )));
    }
    resp.headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
        .ok_or_else(|| VoiceError::Config(format!("Redirect from `{url}` missing Location header")))
}

/// Streams an HTTPS/HTTP download purely in-process using `ureq` + `rustls` + OS root certs
/// into a temporary `.part` file and atomically renames it to `dest` on success.
pub fn fetch_url_to_file(url: &str, dest: &Path, max_bytes: u64) -> Result<u64, VoiceError> {
    let mut noop = |_done: u64, _total: Option<u64>| {};
    fetch_url_to_file_with_progress(url, dest, max_bytes, &mut noop)
}

/// Streams an HTTPS/HTTP download with throttled byte progress callbacks
/// (`on_progress(downloaded_bytes, total_bytes_if_known)` every >= 100 ms or >= 256 KiB).
pub fn fetch_url_to_file_with_progress(
    url: &str,
    dest: &Path,
    max_bytes: u64,
    on_progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<u64, VoiceError> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(VoiceError::Config(format!(
            "Unsupported download scheme: {url}"
        )));
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }

    let agent = build_tls_agent(10, 300)?;
    let fname = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("download.bin");
    let seq = FETCH_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let part_path = dest.with_file_name(format!(".{fname}.part.{}.{seq}", std::process::id()));
    let _ = fs::remove_file(&part_path);

    let mut resp = agent
        .get(url)
        .header("User-Agent", "bangla-voice/0.1 (pure-rust)")
        .call()
        .map_err(|e| VoiceError::Config(format!("HTTP request failed for `{url}`: {e}")))?;

    let content_len = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|&n| n > 0 && n <= max_bytes);

    let mut reader = resp.body_mut().as_reader();
    let res = (|| -> Result<u64, VoiceError> {
        let mut out = File::create(&part_path)?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut total = 0_u64;
        let mut last_reported = 0_u64;
        let mut last_emit = std::time::Instant::now();
        on_progress(0, content_len);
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
            if total.saturating_sub(last_reported) >= 256 * 1024
                || last_emit.elapsed() >= Duration::from_millis(100)
            {
                last_reported = total;
                last_emit = std::time::Instant::now();
                on_progress(total, content_len);
            }
        }
        out.flush()?;
        on_progress(total, content_len.or(Some(total)));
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

/// Formats byte progress, speed (MB/s), and optional ETA cleanly without division-by-zero.
pub fn format_download_progress(
    downloaded: u64,
    total: Option<u64>,
    elapsed_secs: f32,
) -> String {
    let mb = |b: u64| b as f32 / (1024.0 * 1024.0);
    let safe_t = if elapsed_secs.is_finite() && elapsed_secs > 0.05 {
        elapsed_secs
    } else {
        0.0
    };
    let speed_mbs = if safe_t > 0.0 {
        mb(downloaded) / safe_t
    } else {
        0.0
    };
    match total {
        Some(tot) if tot > 0 => {
            let pct = ((downloaded.min(tot) as f64 / tot as f64) * 100.0).clamp(0.0, 100.0);
            let eta = if speed_mbs > 0.05 && downloaded < tot {
                let rem_mb = mb(tot - downloaded);
                let secs = (rem_mb / speed_mbs).ceil().max(1.0) as u64;
                format!(" • ~{secs}s left")
            } else {
                String::new()
            };
            format!(
                "{:.1} / {:.1} MB ({:.0}%) • {:.1} MB/s{eta}",
                mb(downloaded),
                mb(tot),
                pct,
                speed_mbs
            )
        }
        _ => format!("{:.1} MB • {:.1} MB/s", mb(downloaded), speed_mbs),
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
/// (`bzip2-rs` + `tar`) into an isolated staging directory with decompressed size caps,
/// then atomically promotes it to `dest_dir` while blocking path traversal and symlinks.
pub fn extract_tar_bz2(archive_path: &Path, dest_dir: &Path) -> Result<usize, VoiceError> {
    let file = File::open(archive_path)?;
    let bz = bzip2_rs::DecoderReader::new(BufReader::new(file));
    extract_tar_stream(bz, archive_path, dest_dir, false)
}

/// Safely extracts regular files and directories from a `.tar.gz` archive using pure Rust
/// (`flate2` + `tar`) while blocking path traversal and symlinks (preserves Unix executable bits).
pub fn extract_tar_gz(archive_path: &Path, dest_dir: &Path) -> Result<usize, VoiceError> {
    let file = File::open(archive_path)?;
    let gz = flate2::read::GzDecoder::new(BufReader::new(file));
    extract_tar_stream(gz, archive_path, dest_dir, true)
}

fn extract_tar_stream<R: Read>(
    reader: R,
    archive_path: &Path,
    dest_dir: &Path,
    preserve_exec_mode: bool,
) -> Result<usize, VoiceError> {
    if let Some(parent) = dest_dir.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let dir_name = dest_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("pack");
    let seq = FETCH_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let stage_dir =
        dest_dir.with_file_name(format!(".{dir_name}.stage.{}.{seq}", std::process::id()));
    let _ = fs::remove_dir_all(&stage_dir);
    fs::create_dir_all(&stage_dir)?;

    let extract_res = (|| -> Result<usize, VoiceError> {
        let mut archive = tar::Archive::new(reader);
        let mut extracted_files = 0_usize;
        let mut total_decompressed = 0_u64;

        let entries = archive.entries().map_err(|e| {
            VoiceError::Config(format!(
                "Failed reading tar archive {}: {e}",
                archive_path.display()
            ))
        })?;
        for entry_res in entries {
            let entry = entry_res.map_err(|e| {
                VoiceError::Config(format!(
                    "Corrupt tar entry in {}: {e}",
                    archive_path.display()
                ))
            })?;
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
            let target = stage_dir.join(clean_rel);
            let entry_type = entry.header().entry_type();
            let entry_mode = entry.header().mode().ok();
            if entry_type.is_dir() {
                fs::create_dir_all(&target)?;
            } else if entry_type.is_file() {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                let remaining = MAX_ARCHIVE_DECOMPRESSED_BYTES.saturating_sub(total_decompressed);
                let mut bounded = entry.take(remaining.saturating_add(1));
                let mut out = File::create(&target)?;
                let written = io::copy(&mut bounded, &mut out)?;
                out.flush()?;
                #[cfg(unix)]
                if preserve_exec_mode
                    && let Some(mode) = entry_mode
                    && (mode & 0o111 != 0)
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&target, fs::Permissions::from_mode(mode & 0o755));
                }
                #[cfg(not(unix))]
                let _ = (preserve_exec_mode, entry_mode);
                total_decompressed = total_decompressed.saturating_add(written);
                if total_decompressed > MAX_ARCHIVE_DECOMPRESSED_BYTES {
                    return Err(VoiceError::Config(format!(
                        "Archive {} exceeds decompressed size cap ({MAX_ARCHIVE_DECOMPRESSED_BYTES} bytes)",
                        archive_path.display()
                    )));
                }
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
    })();

    let extracted_files = match extract_res {
        Ok(count) => count,
        Err(err) => {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(err);
        }
    };

    let backup_dir = if dest_dir.exists() {
        let bak = dest_dir.with_file_name(format!(".{dir_name}.old.{}.{seq}", std::process::id()));
        let _ = fs::remove_dir_all(&bak);
        if let Err(err) = fs::rename(dest_dir, &bak) {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(VoiceError::Io(err));
        }
        Some(bak)
    } else {
        None
    };

    if let Err(err) = fs::rename(&stage_dir, dest_dir) {
        if let Some(ref bak) = backup_dir {
            let _ = fs::rename(bak, dest_dir);
        }
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(VoiceError::Io(err));
    }
    if let Some(bak) = backup_dir {
        let _ = fs::remove_dir_all(&bak);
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

    #[test]
    fn format_download_progress_handles_zero_and_unknown_totals() {
        let p = super::format_download_progress(42 * 1024 * 1024, Some(84 * 1024 * 1024), 7.0);
        assert!(p.contains("50%"), "got {p}");
        assert!(p.contains("MB/s"), "got {p}");
        let unk = super::format_download_progress(5 * 1024 * 1024, None, 0.0);
        assert!(unk.contains("5.0 MB"), "got {unk}");
    }
}
