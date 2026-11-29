use std::fs::File;
use std::path::Path;

use memmap2::Mmap;

use crate::error::BanglaError;

/// Maps a dictionary file read-only into virtual memory.
///
/// The mapped `.fst` artifact is immutable during IME execution; callers must
/// never modify or truncate the underlying file while a `Dict` instance is live.
#[allow(unsafe_code)]
pub(super) fn map_readonly_file(path: &Path) -> Result<Mmap, BanglaError> {
    let file = File::open(path)?;
    // SAFETY: `file` is opened read-only and `.fst` dictionary files are static,
    // immutable assets packaged alongside the IME or built offline prior to load.
    let mmap = unsafe { Mmap::map(&file)? };
    Ok(mmap)
}
