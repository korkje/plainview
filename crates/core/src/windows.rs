//! What differs between systems: this is Windows. See `unix.rs`.

use std::ffi::OsStr;
use std::fs::{self, File, Metadata};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::ptr::{null, null_mut};

use tempfile::{NamedTempFile, TempPath};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Authorization::*;
use windows_sys::Win32::Security::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Console::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

// Windows has Unix sockets too. They cannot be reached from other machines, and
// reaching one takes access to its folder.
pub use uds_windows::{UnixListener as Listener, UnixStream as Stream};

/// Where the socket goes unless `PLAINVIEW_RUNTIME_DIR` says otherwise. Other
/// users cannot create files here, so none can pose as the app.
pub fn default_runtime_dir() -> io::Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty());
    let local = local.ok_or_else(|| io::Error::other("LOCALAPPDATA is not set"))?;
    Ok(PathBuf::from(local).join(r"dev.ola.plainview\run"))
}

/// Keeps other users out of a folder and what is later made in it.
pub fn private_folder(path: &Path) -> io::Result<()> {
    allow_only_user(path, SUB_CONTAINERS_AND_OBJECTS_INHERIT)
}

/// The folder already protects the socket.
pub fn private_socket(_path: &Path) -> io::Result<()> {
    Ok(())
}

/// Like `canonicalize`, but without the `\\?\` that Windows adds, which programs
/// such as Git do not understand and people should not have to read.
pub fn canonical(path: &Path) -> io::Result<PathBuf> {
    let path = path.canonicalize()?;
    let Some(text) = path.to_str() else { return Ok(path) };
    Ok(match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.starts_with(r"UNC\") => format!(r"\\{}", &rest[4..]).into(),
        Some(rest) if rest.get(1..2) == Some(":") => rest.into(),
        _ => path,
    })
}

/// The path as the page expects it, with `/` between the parts.
pub fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Tells apart a file from one that replaced it, as far as the creation time can.
pub fn file_id(meta: &Metadata) -> u64 {
    meta.creation_time()
}

/// Call before writing to a temporary file. Without this, it could be read by
/// everyone who can read the folder.
pub fn protect(temp: &NamedTempFile) -> io::Result<()> {
    allow_only_user(temp.path(), NO_INHERITANCE)
}

/// Keeps hidden and similar marks. `swap` keeps the permissions.
pub fn copy_metadata(from: &File, temp: &NamedTempFile) -> io::Result<()> {
    let attributes = from.metadata()?.file_attributes();
    let path = wide(temp.path().as_os_str());
    // Safety: the path ends with a zero.
    check(unsafe { SetFileAttributesW(path.as_ptr(), attributes) })
}

/// Puts the temporary file in the place of an existing one. `ReplaceFileW` gives
/// it the old file's permissions, attributes and other streams. Returns the file
/// that was there.
pub fn swap(temp: TempPath, path: &Path) -> io::Result<Option<TempPath>> {
    // If Windows fails halfway, the old file survives under this name.
    let backup = temp.with_extension(if temp.extension() == Some(OsStr::new("old")) { "tmp" } else { "old" });
    let (new, old, aside) = (wide(temp.as_os_str()), wide(path.as_os_str()), wide(backup.as_os_str()));
    let access = access_list(path)?;
    // Safety: the paths end with a zero, and the last two arguments are reserved.
    let replaced = check(unsafe { ReplaceFileW(old.as_ptr(), new.as_ptr(), aside.as_ptr(), 0, null(), null()) });
    if let Err(error) = replaced {
        if !path.exists() {
            fs::rename(&backup, path)?;
        }
        return Err(explain(error));
    }
    // `ReplaceFileW` can add what the folder hands down to a list that did not
    // have it, so put the list back as it was. The file is saved either way.
    // Safety: the path ends with a zero, and `access` holds a descriptor.
    unsafe { SetFileSecurityW(old.as_ptr(), DACL_SECURITY_INFORMATION, access.as_ptr().cast_mut().cast()) };
    TempPath::try_from_path(backup).map(Some)
}

/// Who may do what with a file, as a security descriptor.
fn access_list(path: &Path) -> io::Result<Vec<u64>> {
    let path = wide(path.as_os_str());
    let mut length = 0;
    // Safety: the path ends with a zero. The first call only asks for the length,
    // and the buffer for the second is that long and aligned.
    unsafe {
        GetFileSecurityW(path.as_ptr(), DACL_SECURITY_INFORMATION, null_mut(), 0, &mut length);
        let mut list = vec![0u64; (length as usize).div_ceil(8)];
        let descriptor = list.as_mut_ptr().cast();
        check(GetFileSecurityW(path.as_ptr(), DACL_SECURITY_INFORMATION, descriptor, length, &mut length))?;
        let (mut control, mut revision) = (0, 0);
        check(GetSecurityDescriptorControl(descriptor, &mut control, &mut revision))?;
        // Without this, writing the list back forgets that it inherits.
        if control & SE_DACL_AUTO_INHERITED != 0 {
            check(SetSecurityDescriptorControl(descriptor, SE_DACL_AUTO_INHERIT_REQ, SE_DACL_AUTO_INHERIT_REQ))?;
        }
        Ok(list)
    }
}

/// Says in plain words why a file could not be written.
pub fn explain(error: io::Error) -> io::Error {
    let code = error.raw_os_error().map(|code| code as u32);
    let reason = match code {
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION | ERROR_UNABLE_TO_REMOVE_REPLACED | ERROR_USER_MAPPED_FILE) => {
            "Another program has this file open. Close it there and try again"
        }
        Some(ERROR_ACCESS_DENIED) => "This file is read-only, or you may not change it",
        _ => return error,
    };
    io::Error::new(error.kind(), reason)
}

/// Starts a program that stays running when the caller's shell is stopped.
pub fn spawn_detached(command: &mut Command) -> io::Result<Child> {
    // The new process would otherwise hold on to the caller's pipes, and whoever
    // reads them would wait until the app quits.
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // Safety: a handle that is missing or invalid only makes the call fail.
        unsafe { SetHandleInformation(GetStdHandle(which), HANDLE_FLAG_INHERIT, 0) };
    }
    // Do not keep the caller's folder from being renamed or removed.
    if let Some(folder) = Path::new(command.get_program()).parent().filter(|p| p.is_dir()).map(Path::to_owned) {
        command.current_dir(folder);
    }
    // Leaving the caller's job keeps the app alive when that job is ended, but
    // not every job allows it.
    let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    if let Ok(child) = command.creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB).spawn() {
        return Ok(child);
    }
    command.creation_flags(flags).spawn()
}

/// Keeps a helper program from showing a console window.
pub fn quiet(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}

/// Lets the app bring its window to the front for the caller. Windows otherwise
/// only flashes it in the taskbar.
pub fn allow_focus() {
    // Safety: takes no pointers.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

/// Opens web addresses that are given as the last argument.
pub fn browser() -> Command {
    let mut command = Command::new("rundll32.exe");
    command.arg("url.dll,FileProtocolHandler");
    command
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

fn check(succeeded: i32) -> io::Result<()> {
    if succeeded == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// Replaces the permissions with one that gives the current user full access, and
/// stops inheriting others. Administrators can still take ownership.
fn allow_only_user(path: &Path, inheritance: u32) -> io::Result<()> {
    // Safety: every pointer is to a live value of the documented type. `user` is
    // large enough for TOKEN_USER and its SID, and aligned for it.
    unsafe {
        let mut token = null_mut();
        check(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token))?;
        let mut user = [0u64; 32];
        let mut length = 0;
        let found = check(GetTokenInformation(token, TokenUser, user.as_mut_ptr().cast(), 256, &mut length));
        CloseHandle(token);
        found?;
        let access = EXPLICIT_ACCESS_W {
            grfAccessPermissions: FILE_ALL_ACCESS,
            grfAccessMode: SET_ACCESS,
            grfInheritance: inheritance,
            Trustee: TRUSTEE_W {
                TrusteeForm: TRUSTEE_IS_SID,
                ptstrName: (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid.cast(),
                ..Default::default()
            },
        };
        let mut list = null_mut();
        let status = SetEntriesInAclW(1, &access, null(), &mut list);
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let path = wide(path.as_os_str());
        let what = DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
        let status = SetNamedSecurityInfoW(path.as_ptr(), SE_FILE_OBJECT, what, null_mut(), null_mut(), list, null());
        LocalFree(list.cast());
        match status {
            ERROR_SUCCESS => Ok(()),
            code => Err(io::Error::from_raw_os_error(code as i32)),
        }
    }
}
