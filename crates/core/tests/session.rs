use std::fs::{self, Permissions};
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
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(session.changed_keys().unwrap(), ["A"]);
    assert!(Session::open(&dir.path().join("missing.txt")).is_err());
}
