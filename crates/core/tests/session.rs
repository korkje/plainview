use std::fs;
#[cfg(unix)]
use std::fs::Permissions;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use plainview_core::session::{SaveResult, Session};
use tempfile::TempDir;

fn setup(contents: &str) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".env");
    fs::write(&path, contents).unwrap();
    (dir, path)
}

fn saved(result: Result<SaveResult, String>) -> bool {
    matches!(result.unwrap(), SaveResult::Saved { .. })
}

#[cfg(unix)]
#[test]
fn saving_keeps_permissions_and_symlinks() {
    let (dir, path) = setup("A=1\n");
    fs::set_permissions(&path, Permissions::from_mode(0o640)).unwrap();
    let link = dir.path().join(".env.local");
    symlink(&path, &link).unwrap();

    let mut session = Session::open(&link).unwrap();
    assert!(saved(session.save("A=2\n", None)));

    assert!(link.is_symlink());
    assert_eq!(fs::read_to_string(&path).unwrap(), "A=2\n");
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o640);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2, "no temporary files left");
}

#[cfg(unix)]
#[test]
fn a_failed_save_leaves_the_original() {
    let (dir, path) = setup("A=1\n");
    let mut session = Session::open(&path).unwrap();

    fs::set_permissions(&path, Permissions::from_mode(0o400)).unwrap();
    let error = session.save("A=SECRET\n", None).unwrap_err();
    assert!(!error.contains("SECRET"));

    fs::set_permissions(&path, Permissions::from_mode(0o600)).unwrap();
    fs::set_permissions(dir.path(), Permissions::from_mode(0o500)).unwrap();
    assert!(session.save("A=SECRET\n", None).is_err());
    fs::set_permissions(dir.path(), Permissions::from_mode(0o700)).unwrap();

    assert_eq!(fs::read_to_string(&path).unwrap(), "A=1\n");
    assert!(!session.changed());
}

#[test]
fn a_change_on_disk_is_never_overwritten_silently() {
    let (_dir, path) = setup("A=1\n");
    let mut session = Session::open(&path).unwrap();
    fs::write(&path, "A=agent\n").unwrap();

    let SaveResult::Conflict { disk } = session.save("A=user\n", None).unwrap() else {
        panic!("expected a conflict");
    };
    assert_eq!(disk.text, "A=agent\n");

    // Choosing to overwrite applies only to the version the user was shown.
    fs::write(&path, "A=newer\n").unwrap();
    let SaveResult::Conflict { disk } = session.save("A=user\n", Some(&disk.version)).unwrap() else {
        panic!("expected a second conflict");
    };
    assert!(saved(session.save("A=user\n", Some(&disk.version))));
    assert_eq!(fs::read_to_string(&path).unwrap(), "A=user\n");
}

#[test]
fn deleting_the_file_is_a_conflict() {
    let (_dir, path) = setup("A=1\n");
    let mut session = Session::open(&path).unwrap();
    fs::remove_file(&path).unwrap();
    let SaveResult::Conflict { disk } = session.save("A=2\n", None).unwrap() else {
        panic!("expected a conflict");
    };
    assert!(!disk.exists);
}

#[test]
fn polling_reports_each_change_once() {
    let (_dir, path) = setup("A=1\n");
    let mut session = Session::open(&path).unwrap();
    assert!(session.poll().unwrap().is_none());
    // Windows gives writes within one tick of its clock the same time.
    std::thread::sleep(std::time::Duration::from_millis(50));
    fs::write(&path, "A=2\n").unwrap();
    let document = session.poll().unwrap().unwrap();
    assert!(session.poll().unwrap().is_none());
    assert!(!session.accept("outdated"));
    assert!(session.accept(&document.version));
    assert!(saved(session.save("A=3\n", None)));
}

#[test]
fn results_cover_only_what_the_user_changed() {
    let (_dir, path) = setup("A=1\nB=1\n");
    let mut session = Session::open(&path).unwrap();
    fs::write(&path, "A=other\nB=1\n").unwrap();
    let document = session.poll().unwrap().unwrap();
    session.accept(&document.version);
    assert!(saved(session.save("A=other\nB=2\n", None)));
    assert_eq!(session.changed_keys().unwrap(), ["B"]);

    assert!(saved(session.save("A=other\nB=1\n", None)));
    assert!(!session.changed(), "undone changes do not count");
}

#[test]
fn a_missing_env_file_is_created_privately() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".env");
    let mut session = Session::open(&path).unwrap();
    assert!(!session.document().exists);
    assert!(saved(session.save("A=1\n", None)));
    #[cfg(unix)]
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    #[cfg(windows)]
    {
        // One entry, and nothing inherited from the folder.
        let permissions = windows::permissions(&path);
        assert!(permissions.len() == 1 && !permissions[0].contains("(I)"), "{permissions:?}");
    }
    assert_eq!(session.changed_keys().unwrap(), ["A"]);
    assert!(Session::open(&dir.path().join("missing.txt")).is_err());
}

#[cfg(windows)]
mod windows {
    use std::fs::{self, OpenOptions};
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt, symlink_file};
    use std::path::Path;
    use std::process::Command;

    use plainview_core::session::Session;

    use super::{saved, setup};

    const HIDDEN: u32 = 0x2;
    const SHARE_READ: u32 = 0x1;
    const SHARE_WRITE: u32 = 0x2;

    fn run(program: &str, args: &[&str]) -> String {
        let output = Command::new(program).args(args).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// Who may do what with a file, one entry per line. Inherited ones have `(I)`.
    pub fn permissions(path: &Path) -> Vec<String> {
        let name = path.to_str().unwrap();
        let listed = run("icacls", &[name]).replace(name, "");
        let entries = listed.lines().map(str::trim).filter(|line| line.contains(":("));
        entries.map(String::from).collect()
    }

    fn count(folder: &Path) -> usize {
        fs::read_dir(folder).unwrap().count()
    }

    #[test]
    fn saving_keeps_inherited_permissions() {
        let (_dir, path) = setup("A=1\n");
        let before = permissions(&path);
        assert!(saved(Session::open(&path).unwrap().save("A=2\n", None)));
        assert_eq!(permissions(&path), before);
    }

    #[test]
    fn saving_keeps_permissions_attributes_and_symlinks() {
        let (dir, path) = setup("A=1\n");
        let name = path.to_str().unwrap();
        // An access list of its own: the user, and everyone in Users may read.
        let user = format!("{}:F", std::env::var("USERNAME").unwrap());
        run("icacls", &[name, "/inheritance:r", "/grant:r", &user, "*S-1-5-32-545:R"]);
        run("attrib", &["+h", name]);
        let before = permissions(&path);
        let link = dir.path().join(".env.local");
        symlink_file(&path, &link).unwrap();

        let mut session = Session::open(&link).unwrap();
        assert!(saved(session.save("A=2\n", None)));

        assert!(link.is_symlink());
        assert_eq!(fs::read_to_string(&path).unwrap(), "A=2\n");
        assert_eq!(permissions(&path), before);
        assert_ne!(fs::metadata(&path).unwrap().file_attributes() & HIDDEN, 0);
        assert_eq!(count(dir.path()), 2, "no temporary files left");
    }

    #[test]
    fn a_failed_save_leaves_the_original() {
        let (dir, path) = setup("A=1\n");
        let mut session = Session::open(&path).unwrap();
        let mut refused = || {
            let error = session.save("A=SECRET\n", None).unwrap_err();
            assert!(!error.contains("SECRET"));
            assert_eq!(fs::read_to_string(&path).unwrap(), "A=1\n");
            assert_eq!(count(dir.path()), 1, "no temporary files left");
            error
        };

        let writable = fs::metadata(&path).unwrap().permissions();
        let mut read_only = writable.clone();
        read_only.set_readonly(true);
        fs::set_permissions(&path, read_only).unwrap();
        assert!(refused().contains("read-only"));
        fs::set_permissions(&path, writable).unwrap();

        // Held by another program: first so that it cannot be written, then so
        // that it can be written but not replaced.
        for share in [SHARE_READ, SHARE_READ | SHARE_WRITE] {
            let held = OpenOptions::new().read(true).share_mode(share).open(&path).unwrap();
            let error = refused();
            assert!(error.contains("Another program has this file open"), "{error}");
            drop(held);
        }
        assert!(!session.changed());
    }
}
