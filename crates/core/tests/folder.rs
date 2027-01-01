use std::fs;
use std::path::Path;
use std::process::Command;

use plainview_core::folder::{ChangeKind, Folder};
use tempfile::TempDir;

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn project() -> (TempDir, Folder) {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".gitignore", "node_modules/\n.env\n*.log\n");
    write(dir.path(), ".env", "TOKEN=needle\n");
    write(dir.path(), "src/main.ts", "const a = 1;\nconst Needle = 2;\n");
    write(dir.path(), "src/deep/other.ts", "// needle\n");
    write(dir.path(), "node_modules/pkg/index.js", "needle\n");
    write(dir.path(), "Readme.md", "hello\n");
    write(dir.path(), "debug.log", "needle\n");
    let folder = Folder::open(dir.path()).unwrap();
    (dir, folder)
}

#[test]
fn lists_folders_first_and_marks_ignored_files() {
    let (_dir, folder) = project();
    let list: Vec<_> = folder.list("").unwrap().into_iter().map(|e| (e.name, e.folder, e.ignored)).collect();
    let expected = [
        ("node_modules", true, true),
        ("src", true, false),
        (".env", false, true),
        (".gitignore", false, false),
        ("debug.log", false, true),
        ("Readme.md", false, false),
    ];
    assert_eq!(list, expected.map(|(name, folder, ignored)| (name.to_string(), folder, ignored)));
}

#[test]
fn paths_cannot_leave_the_folder() {
    let (_dir, folder) = project();
    for path in ["../x", "/etc/passwd", "src/../../x"] {
        assert!(folder.resolve(path).is_err(), "{path}");
        assert!(folder.list(path).is_err(), "{path}");
    }
    #[cfg(windows)]
    for path in [r"..\x", r"C:\Windows", "C:x", r"\x", r"\\server\share"] {
        assert!(folder.resolve(path).is_err(), "{path}");
    }
}

#[test]
fn paths_use_slashes_and_no_system_prefix() {
    let (_dir, folder) = project();
    assert_eq!(folder.list("src/deep").unwrap()[0].name, "other.ts");
    folder.index();
    assert_eq!(folder.find("other"), ["src/deep/other.ts"]);
    assert!(!folder.root().to_str().unwrap().starts_with(r"\\?\"));
}

#[test]
fn finds_files_by_fuzzy_path() {
    let (_dir, folder) = project();
    folder.index();
    assert_eq!(folder.find("smain")[0], "src/main.ts");
    assert_eq!(folder.find("env"), [".env"]);
    assert!(folder.find("index.js").is_empty());
}

#[test]
fn search_skips_ignored_and_secret_files() {
    let (dir, folder) = project();
    let paths = |query| -> Vec<(String, u64)> {
        let found = folder.search(query, 1).unwrap().unwrap();
        found.matches.into_iter().map(|m| (m.path, m.line)).collect()
    };
    assert_eq!(paths("needle"), [("src/deep/other.ts".into(), 1), ("src/main.ts".into(), 2)]);
    assert_eq!(paths("Needle"), [("src/main.ts".into(), 2)], "capitals make it exact");
    assert!(paths("a.=").is_empty(), "the query is not a pattern");

    fs::remove_file(dir.path().join(".gitignore")).unwrap();
    assert!(paths("needle").iter().all(|(path, _)| path != ".env"));
}

#[test]
fn an_older_search_arriving_late_does_not_stop_a_newer_one() {
    let (_dir, folder) = project();
    assert!(folder.search("needle", 2).unwrap().is_some());
    assert!(folder.search("", 1).unwrap().is_none());
    assert!(folder.search("needle", 2).unwrap().is_some());
}

#[test]
fn reports_changes_since_the_last_commit() {
    let (dir, folder) = project();
    assert!(folder.changes().is_none());
    let git = |args: &[&str]| {
        let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
        let status = Command::new("git").args(identity).args(args).current_dir(dir.path()).output().unwrap();
        assert!(status.status.success(), "{status:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&["commit", "-qm", "x"]);
    assert_eq!(folder.changes().unwrap(), []);

    write(dir.path(), "src/main.ts", "changed\n");
    write(dir.path(), "src/new æ.ts", "new\n");
    fs::remove_file(dir.path().join("Readme.md")).unwrap();
    let list = |folder: &Folder| -> Vec<_> {
        folder.changes().unwrap().into_iter().map(|c| (c.path, c.kind)).collect()
    };
    assert_eq!(
        list(&folder),
        [
            ("Readme.md".into(), ChangeKind::Deleted),
            ("src/main.ts".into(), ChangeKind::Modified),
            ("src/new æ.ts".into(), ChangeKind::Added),
        ]
    );
    assert_eq!(folder.committed("Readme.md").unwrap(), "hello\n");
    assert!(folder.committed("src/new æ.ts").is_none());

    // A folder inside the repository sees only its own changes.
    let inner = Folder::open(&dir.path().join("src")).unwrap();
    assert_eq!(list(&inner), [("main.ts".into(), ChangeKind::Modified), ("new æ.ts".into(), ChangeKind::Added)]);
    assert!(inner.committed("main.ts").unwrap().starts_with("const a"));
}
