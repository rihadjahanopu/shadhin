use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::VoiceError;

/// Canonical GitHub repository used by Shadhin's in-app updater.
pub const DEFAULT_GITHUB_REPO: &str = "rihadjahanopu/shadhin";

/// Maximum downloaded app installer/archive size allowed (200 MiB safety cap).
pub const MAX_APP_UPDATE_BYTES: u64 = 200 * 1024 * 1024;

/// Minimum plausible size for a compiled Shadhin executable binary (prevents HTML error pages
/// or truncated responses from replacing a working install).
pub const MIN_UPGRADE_BINARY_BYTES: usize = 256 * 1024;

/// RAII cleanup guard ensuring temporary update artifacts are removed on early failure.
pub struct TempStageGuard {
    path: Option<PathBuf>,
}

impl TempStageGuard {
    pub fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    /// Disarms automatic deletion after the staged file has been atomically promoted.
    pub fn disarm(&mut self) {
        self.path = None;
    }
}

impl Drop for TempStageGuard {
    fn drop(&mut self) {
        if let Some(p) = self.path.take() {
            let _ = fs::remove_file(p);
        }
    }
}

/// Validates that a downloaded binary matches ELF, Mach-O (32/64/Fat), or PE (`MZ`) headers.
pub fn is_valid_binary_magic(bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    let m = [bytes[0], bytes[1], bytes[2], bytes[3]];
    matches!(
        m,
        [0x7f, b'E', b'L', b'F'] // ELF
            | [0xFE, 0xED, 0xFA, 0xCE] // Mach-O 32 BE
            | [0xFE, 0xED, 0xFA, 0xCF] // Mach-O 64 BE
            | [0xCE, 0xFA, 0xED, 0xFE] // Mach-O 32 LE
            | [0xCF, 0xFA, 0xED, 0xFE] // Mach-O 64 LE
            | [0xCA, 0xFE, 0xBA, 0xBE] // Mach-O Fat BE
            | [0xBE, 0xBA, 0xFE, 0xCA] // Mach-O Fat LE
    ) || (bytes[0] == b'M' && bytes[1] == b'Z') // Windows PE
}

/// Parses a `vX.Y.Z` tag cleanly from a GitHub redirect `Location` header without API quota.
pub fn parse_tag_from_redirect_location(location: &str) -> Option<String> {
    let trimmed = location.trim().trim_end_matches('/');
    let tag = trimmed.rsplit('/').next()?;
    let ver = tag.strip_prefix('v').unwrap_or(tag);
    if ver.is_empty() || !ver.chars().next()?.is_ascii_digit() {
        return None;
    }
    Some(tag.to_owned())
}

/// Builds the GitHub latest-release URL (redirects to `/releases/tag/vX.Y.Z` without API quota).
pub fn latest_release_url(repo: &str) -> String {
    format!("https://github.com/{repo}/releases/latest")
}

/// Parses a strict `MAJOR.MINOR.PATCH` tuple (optional leading `v`), rejecting pre-releases.
pub fn parse_semver_tuple(tag: &str) -> Option<(u64, u64, u64)> {
    let trimmed = tag.trim();
    let stripped = trimmed.strip_prefix('v').unwrap_or(trimmed);
    if stripped.is_empty() || stripped.contains('-') || stripped.contains('+') {
        return None;
    }
    let mut parts = stripped.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Returns `true` strictly when `remote_tag` represents a newer stable SemVer than `local_ver`.
pub fn is_remote_version_newer(local_ver: &str, remote_tag: &str) -> bool {
    match (
        parse_semver_tuple(local_ver),
        parse_semver_tuple(remote_tag),
    ) {
        (Some(local), Some(remote)) => remote > local,
        _ => false,
    }
}

/// Builds the permanent GitHub URL resolving to the latest non-draft, non-prerelease asset.
pub fn latest_download_url(repo: &str, asset_name: &str) -> String {
    format!("https://github.com/{repo}/releases/latest/download/{asset_name}")
}

/// Builds the permanent GitHub URL for the matching `.sha256` checksum manifest.
pub fn latest_checksum_url(repo: &str, asset_name: &str) -> String {
    format!("{}.sha256", latest_download_url(repo, asset_name))
}

fn format_digest_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn sha256_hex(bytes: &[u8]) -> String {
    format_digest_hex(Sha256::digest(bytes).as_slice())
}

/// Streams a local file in 64 KiB chunks and returns its lowercase hex SHA-256 digest.
pub fn sha256_file_hex(path: &Path) -> Result<String, VoiceError> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format_digest_hex(hasher.finalize().as_slice()))
}

/// Extracts and validates the 64-char lowercase hex SHA-256 digest from a manifest line
/// (fail-closed on missing, malformed, or non-64-hex digests).
pub fn parse_sha256_hex(sha256_manifest: &str) -> Result<String, VoiceError> {
    let expected = sha256_manifest
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(VoiceError::Config(
            "Invalid or missing 64-char SHA-256 checksum manifest (fail-closed)".to_owned(),
        ));
    }
    Ok(expected)
}

/// Compares a remote `.sha256` manifest against a local binary *before* downloading or
/// replacing the full artifact. Returns `Ok(true)` when the local file already matches,
/// `Ok(false)` when missing or outdated, and `Err(...)` if the manifest is invalid.
pub fn is_local_file_up_to_date(
    local_path: &Path,
    sha256_manifest: &str,
) -> Result<bool, VoiceError> {
    let expected = parse_sha256_hex(sha256_manifest)?;
    if !local_path.is_file() {
        return Ok(false);
    }
    Ok(sha256_file_hex(local_path)? == expected)
}

/// Strictly verifies `bytes` against a `.sha256` manifest line (fail-closed on missing,
/// malformed, non-64-hex, or mismatched digests).
pub fn verify_sha256_strict(bytes: &[u8], sha256_manifest: &str) -> Result<(), VoiceError> {
    let expected = parse_sha256_hex(sha256_manifest)?;
    let actual = sha256_hex(bytes);
    if actual != expected {
        return Err(VoiceError::IntegrityMismatch { expected, actual });
    }
    Ok(())
}

/// Streams a downloaded file on disk to verify its SHA-256 checksum (fail-closed) and,
/// when `require_binary_magic` is set, checks minimum size and ELF/Mach-O/PE magic bytes.
pub fn verify_file_sha256_and_magic(
    path: &Path,
    sha256_manifest: &str,
    require_binary_magic: bool,
) -> Result<(), VoiceError> {
    let expected = parse_sha256_hex(sha256_manifest)?;
    let meta = fs::metadata(path)?;
    if meta.len() == 0 {
        return Err(VoiceError::Config(
            "Downloaded update artifact is empty".to_owned(),
        ));
    }
    if require_binary_magic {
        if meta.len() < MIN_UPGRADE_BINARY_BYTES as u64 {
            return Err(VoiceError::Config(
                "Downloaded executable failed minimum size check".to_owned(),
            ));
        }
        let mut f = fs::File::open(path)?;
        let mut head = [0u8; 4];
        f.read_exact(&mut head)?;
        if !is_valid_binary_magic(&head) {
            return Err(VoiceError::Config(
                "Downloaded executable failed ELF/Mach-O/PE magic header check".to_owned(),
            ));
        }
    }
    let actual = sha256_file_hex(path)?;
    if actual != expected {
        return Err(VoiceError::IntegrityMismatch { expected, actual });
    }
    Ok(())
}

/// Stages a verified binary on the same filesystem as `target_path`, runs `pre_swap_verify`
/// against the staged path, swaps atomically via `.old` rename, and rolls back on error.
pub fn stage_and_swap_with_rollback<F>(
    bytes: &[u8],
    sha256_manifest: &str,
    target_path: &Path,
    pre_swap_verify: F,
) -> Result<(), VoiceError>
where
    F: FnOnce(&Path) -> Result<(), VoiceError>,
{
    if bytes.len() < MIN_UPGRADE_BINARY_BYTES || !is_valid_binary_magic(bytes) {
        return Err(VoiceError::Config(
            "Downloaded artifact failed size or binary magic header check".to_owned(),
        ));
    }
    verify_sha256_strict(bytes, sha256_manifest)?;

    let parent = target_path
        .parent()
        .ok_or_else(|| VoiceError::Config("Target binary has no parent directory".to_owned()))?;
    fs::create_dir_all(parent)?;
    let name = target_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("shadhin");

    let staged = parent.join(format!(".{name}.staged.{}", std::process::id()));
    let backup = parent.join(format!(".{name}.old"));
    let _ = fs::remove_file(&staged);
    let _ = fs::remove_file(&backup);

    let mut guard = TempStageGuard::new(staged.clone());
    {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staged)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))?;
    }

    pre_swap_verify(&staged)?;

    let had_existing = target_path.exists();
    if had_existing {
        fs::rename(target_path, &backup)?;
    }

    if let Err(err) = fs::rename(&staged, target_path) {
        if had_existing {
            let _ = fs::rename(&backup, target_path);
        }
        return Err(VoiceError::Io(err));
    }

    guard.disarm();
    let _ = fs::remove_file(&backup);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_fake_elf_payload() -> Vec<u8> {
        let mut v = vec![0x7f, b'E', b'L', b'F'];
        v.resize(MIN_UPGRADE_BINARY_BYTES + 128, 0xAB);
        v
    }

    #[test]
    fn fail_closed_sha256_and_magic_reject_corrupt_or_html_artifacts() {
        assert!(!is_valid_binary_magic(b"<html>404</html>"));
        assert!(is_valid_binary_magic(b"MZ\x90\x00"));
        assert!(is_valid_binary_magic(&[0xCF, 0xFA, 0xED, 0xFE]));

        let payload = valid_fake_elf_payload();
        assert!(verify_sha256_strict(&payload, "").is_err());
        assert!(verify_sha256_strict(&payload, "deadbeef").is_err());
        assert!(verify_sha256_strict(&payload, &"0".repeat(64)).is_err());

        let good_hex = sha256_hex(&payload);
        let manifest = format!("{good_hex}  shadhin-linux-x86_64.tar.gz\n");
        assert!(verify_sha256_strict(&payload, &manifest).is_ok());

        assert_eq!(
            latest_download_url("rihadjahanopu/shadhin", "shadhin-linux-x86_64.AppImage"),
            "https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.AppImage"
        );
        assert_eq!(
            latest_checksum_url("rihadjahanopu/shadhin", "shadhin-linux-x86_64.AppImage"),
            "https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.AppImage.sha256"
        );

        let check_dir =
            std::env::temp_dir().join(format!("shadhin_updater_chk_{}", std::process::id()));
        let _ = fs::remove_dir_all(&check_dir);
        fs::create_dir_all(&check_dir).unwrap();
        let bin_path = check_dir.join("shadhin");
        assert!(!is_local_file_up_to_date(&bin_path, &manifest).unwrap());
        fs::write(&bin_path, &payload).unwrap();
        assert!(is_local_file_up_to_date(&bin_path, &manifest).unwrap());
        let stale = format!("{}  shadhin-linux-x86_64.tar.gz\n", "0".repeat(64));
        assert!(!is_local_file_up_to_date(&bin_path, &stale).unwrap());
        assert!(is_local_file_up_to_date(&bin_path, "invalid").is_err());

        // SemVer comparison guards & streaming file verification.
        assert_eq!(parse_semver_tuple("v0.1.7"), Some((0, 1, 7)));
        assert_eq!(parse_semver_tuple("0.1.6"), Some((0, 1, 6)));
        assert_eq!(parse_semver_tuple("v0.1.7-beta.1"), None);
        assert!(is_remote_version_newer("0.1.6", "v0.1.7"));
        assert!(!is_remote_version_newer("0.1.7", "v0.1.7"));
        assert!(!is_remote_version_newer("0.2.0", "v0.1.9"));
        assert!(!is_remote_version_newer("0.1.6", "v0.1.7-rc.1"));
        assert_eq!(
            latest_release_url(DEFAULT_GITHUB_REPO),
            "https://github.com/rihadjahanopu/shadhin/releases/latest"
        );
        assert!(verify_file_sha256_and_magic(&bin_path, &manifest, true).is_ok());
        assert!(verify_file_sha256_and_magic(&bin_path, &stale, true).is_err());
        let text_path = check_dir.join("notes.txt");
        fs::write(&text_path, b"not-a-binary").unwrap();
        let text_hash = sha256_hex(b"not-a-binary");
        assert!(verify_file_sha256_and_magic(&text_path, &text_hash, false).is_ok());
        assert!(verify_file_sha256_and_magic(&text_path, &text_hash, true).is_err());
        let _ = fs::remove_dir_all(&check_dir);

        assert_eq!(
            parse_tag_from_redirect_location("https://github.com/org/repo/releases/tag/v0.2.0/"),
            Some("v0.2.0".to_owned())
        );
        assert_eq!(
            parse_tag_from_redirect_location("https://github.com/org/repo/releases"),
            None
        );
    }

    #[test]
    fn stage_and_swap_rolls_back_on_verify_failure() {
        let dir = std::env::temp_dir().join(format!("shadhin_updater_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("shadhin");
        fs::write(&target, b"OLD_BIN").unwrap();

        let payload = valid_fake_elf_payload();
        let good_hex = sha256_hex(&payload);
        let res = stage_and_swap_with_rollback(&payload, &good_hex, &target, |_| {
            Err(VoiceError::Config("smoke test failed".to_owned()))
        });
        assert!(res.is_err());
        assert_eq!(fs::read(&target).unwrap(), b"OLD_BIN");

        stage_and_swap_with_rollback(&payload, &good_hex, &target, |p| {
            assert!(p.exists());
            Ok(())
        })
        .unwrap();
        assert_eq!(fs::read(&target).unwrap().len(), payload.len());
        let _ = fs::remove_dir_all(&dir);
    }
}
