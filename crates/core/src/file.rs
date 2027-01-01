//! Reading and atomically replacing files.

use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::time::SystemTime;

use crate::platform;

const PREFIX: &str = ".plainview-";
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

/// Whether this is a temporary file of ours, which nobody wants to see.
pub fn is_temporary(name: &OsStr) -> bool {
    name.to_str().is_some_and(|n| n.starts_with(PREFIX) && (n.ends_with(".tmp") || n.ends_with(".old")))
}

/// Replaces the file in one step, so a failure leaves the original intact.
/// `path` must not be a symlink. If the file does not hold `expected`, it is left
/// as it is and the result is `Ok(false)`.
pub fn replace(path: &Path, bytes: &[u8], expected: Option<&[u8]>) -> io::Result<bool> {
    replace_if(path, bytes, expected, || read(path).is_ok_and(|now| now.as_deref() == expected))
}

fn replace_if(path: &Path, bytes: &[u8], expected: Option<&[u8]>, unchanged: impl Fn() -> bool) -> io::Result<bool> {
    let folder = path.parent().ok_or_else(|| io::Error::other("The file has no folder"))?;
    // Swapping would get around a read-only file, so check that it can be written.
    let original = match OpenOptions::new().read(true).write(true).open(path) {
        Ok(file) => Some(file),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(platform::explain(e)),
    };
    // Readable only by the user until the original permissions are applied.
    let mut temp = tempfile::Builder::new().prefix(PREFIX).suffix(".tmp").tempfile_in(folder)?;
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
        // Another program may have written to the file since it was checked. What
        // came out tells, and goes back if so.
        if let Some(displaced) = platform::swap(temp.into_temp_path(), path)?
            && fs::read(&displaced).ok().as_deref() != expected
        {
            platform::swap(displaced, path)?;
            return Ok(false);
        }
    } else if let Err(e) = temp.persist_noclobber(path) {
        return if e.error.kind() == ErrorKind::AlreadyExists { Ok(false) } else { Err(e.error) };
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_at_the_last_moment_is_not_lost() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "old").unwrap();
        let late = || {
            fs::write(&path, "theirs").unwrap();
            true
        };
        assert!(!replace_if(&path, b"ours", Some(b"old"), late).unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"theirs");
        assert!(replace(&path, b"ours", Some(b"theirs")).unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"ours");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "nothing is left behind");
    }
}
