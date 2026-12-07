use std::fs::{self, File};
use std::io;
use std::path::Path;

use memmap2::Mmap;

use crate::error::BanglaError;

/// Maps a dictionary file read-only into virtual memory.
///
/// The mapped `.fst` artifact is immutable during IME execution; callers must
/// never modify or truncate the underlying file while a `Dict` instance is live.
#[allow(unsafe_code)]
pub(super) fn map_readonly_file(path: &Path) -> Result<Mmap, BanglaError> {
    let meta = fs::metadata(path)?;
    if !meta.is_file() {
        return Err(BanglaError::Io(io::Error::new(
            io::ErrorKind::InvalidInput,
            "dictionary path is not a regular file",
        )));
    }
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(BanglaError::Io(io::Error::new(
            io::ErrorKind::InvalidInput,
            "opened dictionary path is not a regular file",
        )));
    }
    // SAFETY: `file` is verified to be a regular file opened read-only and `.fst`
    // dictionary files are immutable assets packaged alongside or compiled offline for the IME.
    let mmap = unsafe { Mmap::map(&file)? };
    Ok(mmap)
}
