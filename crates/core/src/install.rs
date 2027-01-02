//! Puts the command where shells look for it, with `pv` as an optional short name.
//! Another program that already has a name always keeps it.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

pub const NAMES: [&str; 2] = ["plainview", "pv"];

pub type Version = [u32; 3];

pub fn parse_version(text: &str) -> Option<Version> {
    let numbers: Vec<u32> = text.trim().split('.').map(|part| part.parse().ok()).collect::<Option<_>>()?;
    numbers.try_into().ok()
}

/// Whether npm brought this copy. npm takes care of the command then, and may remove
/// the copy at any time, so nothing should lead to it.
pub fn is_npm(path: &Path) -> bool {
    path.components().any(|part| part.as_os_str() == "node_modules")
}

#[derive(Debug, PartialEq)]
pub enum State {
    Missing,
    /// It is there, but leads to an app that was moved or to another copy of it.
    Outdated,
    Installed,
    /// Another program has the name.
    Taken(PathBuf),
}

/// What `name` stands for in `folders`, where `command` is the real one.
pub fn state(name: &str, command: &Path, folders: &[PathBuf]) -> State {
    let mut outdated = false;
    for folder in folders {
        for file in file_names(name) {
            let path = folder.join(file);
            // Without following links, so that a broken one counts too.
            let Ok(found) = fs::symlink_metadata(&path) else { continue };
            if found.is_dir() {
                continue;
            }
            let same = matches!((fs::canonicalize(&path), fs::canonicalize(command)), (Ok(a), Ok(b)) if a == b);
            // On Windows the short name is a copy beside the command.
            if same || (cfg!(windows) && Some(folder.as_path()) == command.parent()) {
                return State::Installed;
            }
            let leads_to = fs::read_link(&path).ok();
            if leads_to.is_some_and(|to| to.file_name() == command.file_name()) {
                outdated = true;
            } else {
                return State::Taken(path);
            }
        }
    }
    if outdated { State::Outdated } else { State::Missing }
}

fn file_names(name: &str) -> Vec<String> {
    if cfg!(windows) {
        ["exe", "cmd", "bat", "com", "ps1"].map(|extension| format!("{name}.{extension}")).into()
    } else {
        vec![name.into()]
    }
}

/// Where a terminal may find commands. An app that was not started from one does
/// not know all of its PATH, so this adds the usual places.
pub fn folders(path: Option<OsString>, home: Option<&Path>) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = path.iter().flat_map(std::env::split_paths).collect();
    if cfg!(unix) {
        folders.extend(["/usr/local/bin", "/opt/homebrew/bin", "/opt/local/bin"].map(PathBuf::from));
        folders.extend([".local/bin", "bin", ".cargo/bin"].iter().filter_map(|folder| Some(home?.join(folder))));
    }
    folders
}

/// A shell script that links `names` in `folder` to the command. It replaces links,
/// but fails if it meets a file.
#[cfg(unix)]
pub fn script(names: &[&str], command: &Path, folder: &Path) -> Result<String, String> {
    let quoted = |path: &Path| {
        let path = path.to_str().ok_or("The path of the app is not valid text")?;
        Ok::<_, String>(format!("'{}'", path.replace('\'', r"'\''")))
    };
    let mut script = format!("set -e; mkdir -p {}", quoted(folder)?);
    for name in names {
        let link = quoted(&folder.join(name))?;
        script += &format!("; if [ -L {link} ]; then rm {link}; fi; ln -s {} {link}", quoted(command)?);
    }
    Ok(script)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::process::Command;

    #[test]
    fn links_are_made_and_renewed_but_other_programs_stay() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("Ola's $(apps)");
        let (command, bin) = (app.join("plainview"), dir.path().join("some bin"));
        fs::create_dir(&app).unwrap();
        fs::write(&command, "ours").unwrap();
        let folders = [dir.path().join("missing"), bin.clone()];
        let state = |name: &str| state(name, &command, &folders);
        let install = |names: &[&str]| {
            Command::new("/bin/sh").arg("-c").arg(script(names, &command, &bin).unwrap()).status().unwrap().success()
        };

        assert_eq!(state("pv"), State::Missing);
        assert!(install(&NAMES));
        assert_eq!((state("plainview"), state("pv")), (State::Installed, State::Installed));
        assert_eq!(fs::read(bin.join("pv")).unwrap(), b"ours");

        // The app was moved.
        fs::remove_file(bin.join("pv")).unwrap();
        symlink("/nowhere/plainview", bin.join("pv")).unwrap();
        assert_eq!(state("pv"), State::Outdated);
        assert!(install(&["pv"]));
        assert_eq!(state("pv"), State::Installed);

        // Pipe Viewer, as a file and as Homebrew links it.
        fs::remove_file(bin.join("pv")).unwrap();
        fs::write(bin.join("pv"), "theirs").unwrap();
        assert_eq!(state("pv"), State::Taken(bin.join("pv")));
        assert!(!install(&["pv"]), "a file is never replaced");
        assert_eq!(fs::read(bin.join("pv")).unwrap(), b"theirs");
        fs::rename(bin.join("pv"), dir.path().join("cellar-pv")).unwrap();
        symlink("../cellar-pv", bin.join("pv")).unwrap();
        assert_eq!(state("pv"), State::Taken(bin.join("pv")));
    }
}
