//! Reading and atomically replacing files.

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::time::SystemTime;

use crate::platform;

pub const MAX_SIZE: u64 = 50 * 1024 * 1024;

/// Returns `None` if the file does not exist.
pub fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let meta = match fs::metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    if meta.is_dir() {
        return Err(io::Error::other("This is a folder"));
    }
    // Reading a named pipe, which some secret managers use for .env, would hang.
    if !meta.is_file() {
        return Err(io::Error::other("This is not a regular file"));
    }
    if meta.len() > MAX_SIZE {
        return Err(io::Error::other("Files over 50 MB are not supported"));
    }
    fs::read(path).map(Some)
}

/// Changes whenever the file does, without reading it.
pub type Stamp = Option<(SystemTime, u64, u64)>;

pub fn stamp(path: &Path) -> Stamp {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len(), platform::file_id(&meta)))
}

/// Replaces the file in one step, so a failure leaves the original intact.
/// `path` must not be a symlink. `unchanged` runs last, just before the swap;
/// if it returns false, nothing is written and the result is `Ok(false)`.
pub fn replace(path: &Path, bytes: &[u8], unchanged: impl Fn() -> bool) -> io::Result<bool> {
    let folder = path.parent().ok_or_else(|| io::Error::other("The file has no folder"))?;
    // Swapping would get around a read-only file, so check that it can be written.
    let original = match OpenOptions::new().read(true).write(true).open(path) {
        Ok(file) => Some(file),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(platform::explain(e)),
    };
    // Readable only by the user until the original permissions are applied.
    let mut temp = tempfile::Builder::new().prefix(".plainview-").suffix(".tmp").tempfile_in(folder)?;
    platform::protect(&temp)?;
    temp.write_all(bytes)?;
    if let Some(original) = &original {
        platform::copy_metadata(original, &temp)?;
    }
    temp.as_file().sync_all()?;
    if !unchanged() {
        return Ok(false);
    }
    if original.is_some() {
        // Closed first, because Windows will not swap a file that is open.
        drop(original);
        platform::swap(temp.into_temp_path(), path)?;
    } else if let Err(e) = temp.persist_noclobber(path) {
        return if e.error.kind() == ErrorKind::AlreadyExists { Ok(false) } else { Err(e.error) };
    }
    Ok(true)
}
