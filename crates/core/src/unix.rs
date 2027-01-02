//! What differs between systems: this is macOS and Linux. See `windows.rs`.

use std::ffi::CString;
use std::fs::{self, File, Metadata, Permissions};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt, fchown};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use tempfile::{NamedTempFile, TempPath};

pub use std::os::unix::net::{UnixListener as Listener, UnixStream as Stream};

/// Where the socket goes unless `PLAINVIEW_RUNTIME_DIR` says otherwise.
pub fn default_runtime_dir() -> io::Result<PathBuf> {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = || var("HOME").ok_or_else(|| io::Error::other("HOME is not set"));
    if cfg!(target_os = "macos") {
        return Ok(home()?.join("Library/Application Support/Plainview"));
    }
    match var("XDG_RUNTIME_DIR") {
        Some(dir) => Ok(dir.join("plainview")),
        None => Ok(home()?.join(".local/state/plainview")),
    }
}

/// Keeps other users out of a folder.
pub fn private_folder(path: &Path) -> io::Result<()> {
    fs::set_permissions(path, Permissions::from_mode(0o700))
}

pub fn private_socket(path: &Path) -> io::Result<()> {
    fs::set_permissions(path, Permissions::from_mode(0o600))
}

pub fn canonical(path: &Path) -> io::Result<PathBuf> {
    path.canonicalize()
}

/// The path as the page expects it, with `/` between the parts.
pub fn slashed(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Tells apart a file from one that replaced it.
pub fn file_id(meta: &Metadata) -> u64 {
    meta.ino()
}

/// Call before writing to a temporary file, which is readable only by the user already.
pub fn protect(_temp: &NamedTempFile) -> io::Result<()> {
    Ok(())
}

/// Gives the temporary file the owner and permissions of the file it replaces.
pub fn copy_metadata(from: &File, temp: &NamedTempFile) -> io::Result<()> {
    let to = temp.as_file();
    let (old, new) = (from.metadata()?, to.metadata()?);
    if (old.uid(), old.gid()) != (new.uid(), new.gid()) {
        fchown(to, Some(old.uid()), Some(old.gid())).map_err(|_| {
            io::Error::other("Saving would change who owns this file, so it was not saved")
        })?;
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::AsRawFd;
        // Safety: both descriptors are open for the duration of the call.
        let status = unsafe {
            libc::fcopyfile(
                from.as_raw_fd(),
                to.as_raw_fd(),
                std::ptr::null_mut(),
                libc::COPYFILE_ACL | libc::COPYFILE_XATTR,
            )
        };
        if status != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    to.set_permissions(old.permissions())
}

/// Puts the temporary file in the place of an existing one, in one step. Returns
/// the file that was there, unless the file system cannot exchange files.
pub fn swap(temp: TempPath, path: &Path) -> io::Result<Option<TempPath>> {
    let (from, to) = (CString::new(temp.as_os_str().as_bytes())?, CString::new(path.as_os_str().as_bytes())?);
    // Safety: both paths end with a zero and outlive the call.
    #[cfg(target_os = "macos")]
    let status = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_SWAP) };
    // Called by number, because not every C library has a function for it.
    #[cfg(target_os = "linux")]
    let status = unsafe {
        let here = libc::AT_FDCWD;
        libc::syscall(libc::SYS_renameat2, here, from.as_ptr(), here, to.as_ptr(), libc::RENAME_EXCHANGE)
    };
    if status == 0 {
        return Ok(Some(temp));
    }
    temp.persist(path)?;
    Ok(None)
}

/// Says in plain words why a file could not be written, where the system does not.
pub fn explain(error: io::Error) -> io::Error {
    error
}

/// Starts a program that stays running when the caller's shell is stopped.
pub fn spawn_detached(command: &mut Command) -> io::Result<Child> {
    // Safety: setsid is safe to call between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    command.spawn()
}

/// Keeps a helper program from showing a window of its own.
pub fn quiet(_command: &mut Command) {}

/// Lets the app bring its window to the front for the caller.
pub fn allow_focus() {}

/// Opens web addresses that are given as the last argument.
pub fn browser() -> Command {
    Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" })
}
