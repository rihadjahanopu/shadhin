use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Ensures parent directory of `target` exists when `target` has a non-empty parent.
pub(crate) fn prepare_parent_dir(target: &Path) -> io::Result<()> {
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}

/// Builds a collision-resistant sibling temp path using PID and monotonic counter.
pub(crate) fn unique_temp_path(target: &Path, default_name: &str) -> PathBuf {
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(default_name);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    target.with_file_name(format!(".{file_name}.tmp.{}.{}", std::process::id(), seq))
}

/// Opens a uniquely named sibling temp file exclusively (`create_new`), creating parent dirs.
pub(crate) fn create_unique_temp_file(
    target: &Path,
    default_name: &str,
    private_mode: bool,
) -> io::Result<(PathBuf, File)> {
    prepare_parent_dir(target)?;
    // Retry a few times in the unlikely event a stale file matched PID/seq after PID wrap.
    for _ in 0..8 {
        let tmp_path = unique_temp_path(target, default_name);
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        if private_mode {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        #[cfg(not(unix))]
        let _ = private_mode;
        match opts.open(&tmp_path) {
            Ok(file) => return Ok((tmp_path, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "unable to allocate unique temporary file",
    ))
}

/// Atomically writes `data` to `path` via a unique sibling temp file, `sync_all`, and rename.
pub(crate) fn write_bytes_atomic_unique(
    path: &Path,
    default_name: &str,
    data: &[u8],
    private_mode: bool,
) -> io::Result<()> {
    let (tmp_path, mut file) = create_unique_temp_file(path, default_name, private_mode)?;
    let write_res = (|| -> io::Result<()> {
        file.write_all(data)?;
        file.flush()?;
        file.sync_all()?;
        Ok(())
    })();
    drop(file);
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    // Retry briefly on transient Windows AV / indexer / in-proc reader sharing violations.
    let mut last_err = None;
    for attempt in 0..3 {
        match fs::rename(&tmp_path, path) {
            Ok(()) => return Ok(()),
            Err(err) => {
                let transient = err.kind() == io::ErrorKind::PermissionDenied
                    || matches!(err.raw_os_error(), Some(5 | 32 | 33));
                last_err = Some(err);
                if transient && attempt < 2 {
                    std::thread::sleep(std::time::Duration::from_millis(5 * (attempt as u64 + 1)));
                    continue;
                }
                break;
            }
        }
    }
    let _ = fs::remove_file(&tmp_path);
    Err(last_err.unwrap_or_else(|| io::Error::other("atomic rename failed")))
}

/// Atomically writes `data` to `path`, snapshotting the previous valid file into `backup_path`
/// first so a sudden crash or bad manual edit can always self-heal cleanly.
pub(crate) fn write_bytes_atomic_with_backup(
    path: &Path,
    backup_path: &Path,
    default_name: &str,
    data: &[u8],
    private_mode: bool,
) -> io::Result<()> {
    if let Ok(existing) = read_bounded_regular_bytes(path, 256 * 1024) {
        if !existing.is_empty() && !existing.contains(&0) && std::str::from_utf8(&existing).is_ok()
        {
            let _ = write_bytes_atomic_unique(backup_path, "backup", &existing, private_mode);
        }
    }
    write_bytes_atomic_unique(path, default_name, data, private_mode)
}

/// Reads a regular file into memory, rejecting non-regular files (FIFOs/dirs/devices) and
/// files exceeding `max_bytes` both before open and during bounded streaming read.
pub(crate) fn read_bounded_regular_bytes(path: &Path, max_bytes: usize) -> io::Result<Vec<u8>> {
    let meta = fs::metadata(path)?;
    if !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "path is not a regular file",
        ));
    }
    if meta.len() > max_bytes as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "file exceeds maximum allowed size",
        ));
    }
    let file = File::open(path)?;
    let opened_meta = file.metadata()?;
    if !opened_meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "opened descriptor is not a regular file",
        ));
    }
    let cap = (opened_meta.len() as usize).min(max_bytes).min(64 * 1024);
    let mut buf = Vec::with_capacity(cap);
    let limit = (max_bytes as u64).saturating_add(1);
    file.take(limit).read_to_end(&mut buf)?;
    if buf.len() > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "file exceeded maximum allowed size while reading",
        ));
    }
    Ok(buf)
}

/// Reads a regular UTF-8 text file bounded to `max_bytes`.
pub(crate) fn read_bounded_regular_string(path: &Path, max_bytes: usize) -> io::Result<String> {
    let bytes = read_bounded_regular_bytes(path, max_bytes)?;
    String::from_utf8(bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "file is not valid UTF-8"))
}
