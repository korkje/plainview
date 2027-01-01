//! An open folder: its tree, file finder, text search and Git changes.
//! Paths going in and out are relative to the root and use `/`.

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use grep_regex::RegexMatcherBuilder;
use grep_searcher::{BinaryDetection, SearcherBuilder, sinks::UTF8};
use ignore::{WalkBuilder, WalkState};
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use serde::Serialize;

use crate::env::is_env_file;
use crate::{file, platform};

const MAX_FOUND: usize = 100;
const MAX_MATCHES: usize = 1000;
const MAX_LINE: usize = 300;

pub struct Folder {
    root: PathBuf,
    files: RwLock<Arc<Vec<String>>>,
    /// The number of the newest search, so that older ones stop.
    newest_search: AtomicU64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
    pub ignored: bool,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Match {
    pub path: String,
    pub line: u64,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct Matches {
    pub matches: Vec<Match>,
    /// Whether there were more than could be returned.
    pub more: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Change {
    pub path: String,
    pub kind: ChangeKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
}

fn is_hidden(name: &OsStr) -> bool {
    name == ".git" || file::is_temporary(name)
}

impl Folder {
    pub fn open(path: &Path) -> Result<Self, String> {
        let root = platform::canonical(path).map_err(|e| format!("Cannot open the folder: {e}"))?;
        Ok(Self { root, files: RwLock::default(), newest_search: AtomicU64::new(0) })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Turns a path from the page into a real one inside the folder.
    pub fn resolve(&self, path: &str) -> Result<PathBuf, String> {
        let path = Path::new(path);
        if path.components().all(|c| matches!(c, Component::Normal(_))) {
            // Rebuilt, so that the separators are the system's.
            Ok(self.root.join(path.components().collect::<PathBuf>()))
        } else {
            Err("That path is outside the folder".into())
        }
    }

    fn relative(&self, path: &Path) -> Option<String> {
        let path = path.strip_prefix(&self.root).ok()?;
        path.to_str().is_some().then(|| platform::slashed(path))
    }

    fn walk(&self, from: &Path) -> WalkBuilder {
        let mut walk = WalkBuilder::new(from);
        // Hidden files matter when reading a project, but Git's own do not.
        walk.hidden(false).require_git(false).filter_entry(|e| !is_hidden(e.file_name()));
        walk
    }

    /// Lists one folder: folders first, then by name.
    pub fn list(&self, path: &str) -> Result<Vec<Entry>, String> {
        let folder = self.resolve(path)?;
        let kept: HashSet<OsString> = self
            .walk(&folder)
            .max_depth(Some(1))
            .build()
            .flatten()
            .filter(|e| e.depth() == 1)
            .map(|e| e.file_name().to_owned())
            .collect();
        let mut entries: Vec<Entry> = fs::read_dir(&folder)
            .map_err(|e| format!("Cannot read the folder: {e}"))?
            .flatten()
            .filter(|e| !is_hidden(&e.file_name()) && e.file_name() != ".DS_Store")
            .filter_map(|e| {
                let kind = e.file_type().ok()?;
                Some(Entry {
                    folder: kind.is_dir() || (kind.is_symlink() && e.path().is_dir()),
                    ignored: !kept.contains(&e.file_name()),
                    name: e.file_name().into_string().ok()?,
                })
            })
            .collect();
        entries.sort_by_cached_key(|e| (!e.folder, e.name.to_lowercase(), e.name.clone()));
        Ok(entries)
    }

    /// Finds every file that is not ignored, plus `.env` files, which usually are.
    pub fn index(&self) {
        let found = Mutex::new(Vec::new());
        self.walk(&self.root).build_parallel().run(|| {
            let mut batch = Batch { files: Vec::new(), all: &found };
            Box::new(move |entry| {
                let Ok(entry) = entry else { return WalkState::Continue };
                if entry.file_type().is_some_and(|t| t.is_dir()) {
                    for name in [".env", ".env.local"] {
                        let path = entry.path().join(name);
                        if path.is_file() {
                            batch.files.extend(self.relative(&path));
                        }
                    }
                } else {
                    batch.files.extend(self.relative(entry.path()));
                }
                WalkState::Continue
            })
        });
        let mut files = found.into_inner().unwrap_or_else(|e| e.into_inner());
        files.sort_unstable();
        files.dedup();
        *self.files.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(files);
    }

    /// Matches indexed paths against a fuzzy pattern, best first.
    pub fn find(&self, query: &str) -> Vec<String> {
        let files = self.files.read().unwrap_or_else(|e| e.into_inner()).clone();
        if query.trim().is_empty() {
            return files.iter().take(MAX_FOUND).cloned().collect();
        }
        let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
        let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
        let mut buffer = Vec::new();
        let mut scored: Vec<(u32, &String)> = files
            .iter()
            .filter_map(|f| Some((pattern.score(Utf32Str::new(f, &mut buffer), &mut matcher)?, f)))
            .collect();
        scored.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.len().cmp(&b.1.len())).then(a.1.cmp(b.1)));
        scored.into_iter().take(MAX_FOUND).map(|(_, f)| f.clone()).collect()
    }

    /// Searches for literal text, ignoring case unless the query has capitals.
    /// Returns `None` if a search with a higher `number` has started, in whatever
    /// order they arrive. Skips `.env` files, because the
    /// results would show their values.
    pub fn search(&self, query: &str, number: u64) -> Result<Option<Matches>, String> {
        self.newest_search.fetch_max(number, Ordering::Relaxed);
        let outdated = || self.newest_search.load(Ordering::Relaxed) != number;
        if outdated() {
            return Ok(None);
        }
        if query.is_empty() {
            return Ok(Some(Matches { matches: Vec::new(), more: false }));
        }
        let matcher = RegexMatcherBuilder::new()
            .fixed_strings(true)
            .case_smart(true)
            .line_terminator(Some(b'\n'))
            .build(query)
            .map_err(|e| e.to_string())?;
        let found = Mutex::new(Vec::new());
        let count = AtomicUsize::new(0);
        self.walk(&self.root).build_parallel().run(|| {
            let mut searcher = SearcherBuilder::new()
                .binary_detection(BinaryDetection::quit(0))
                .line_number(true)
                .build();
            let (matcher, found, count, outdated) = (&matcher, &found, &count, &outdated);
            Box::new(move |entry| {
                if outdated() || count.load(Ordering::Relaxed) > MAX_MATCHES {
                    return WalkState::Quit;
                }
                let Ok(entry) = entry else { return WalkState::Continue };
                if !entry.file_type().is_some_and(|t| t.is_file()) || is_env_file(entry.path()) {
                    return WalkState::Continue;
                }
                let Some(path) = self.relative(entry.path()) else { return WalkState::Continue };
                let mut matches = Vec::new();
                let _ = searcher.search_path(
                    matcher,
                    entry.path(),
                    UTF8(|line, text| {
                        let text = text.trim().chars().take(MAX_LINE).collect();
                        matches.push(Match { path: path.clone(), line, text });
                        Ok(count.fetch_add(1, Ordering::Relaxed) < MAX_MATCHES && !outdated())
                    }),
                );
                if !matches.is_empty() {
                    found.lock().unwrap_or_else(|e| e.into_inner()).append(&mut matches);
                }
                WalkState::Continue
            })
        });
        if outdated() {
            return Ok(None);
        }
        let mut matches = found.into_inner().unwrap_or_else(|e| e.into_inner());
        matches.sort_unstable();
        let more = matches.len() > MAX_MATCHES;
        matches.truncate(MAX_MATCHES);
        Ok(Some(Matches { matches, more }))
    }

    fn git(&self, args: &[&str]) -> Option<Vec<u8>> {
        self.git_with(args, &[])
    }

    fn git_with(&self, args: &[&str], settings: &[(String, String)]) -> Option<Vec<u8>> {
        // A project's own settings must not be able to start programs here,
        // and looking must not take locks that get in the way of an agent.
        let mut git = Command::new("git");
        platform::quiet(&mut git);
        // Not as arguments, where a name with "=" in it would mean something else.
        git.env("GIT_CONFIG_COUNT", settings.len().to_string());
        for (i, (key, value)) in settings.iter().enumerate() {
            git.env(format!("GIT_CONFIG_KEY_{i}"), key).env(format!("GIT_CONFIG_VALUE_{i}"), value);
        }
        let output = git
            .env("GIT_NO_LAZY_FETCH", "1")
            .args(["--no-optional-locks", "-c", "core.fsmonitor=false", "-c", "core.quotePath=false"])
            .args(args)
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        output.status.success().then_some(output.stdout)
    }

    /// Settings that undo the filters that the project itself defines. Git would
    /// run them to compare files. Filters that the user has set up still work.
    fn without_own_filters(&self) -> Vec<(String, String)> {
        let found = self.git(&["config", "--includes", "--show-scope", "-z", "--get-regexp", r"^filter\."]);
        let found = String::from_utf8_lossy(&found.unwrap_or_default()).into_owned();
        let mut parts = found.split('\0');
        let (mut own, mut users) = (Vec::new(), HashMap::new());
        while let (Some(scope), Some(setting)) = (parts.next(), parts.next()) {
            let (key, value) = setting.split_once('\n').unwrap_or((setting, "true"));
            if matches!(scope, "local" | "worktree") {
                own.push(key);
            } else {
                users.insert(key, value);
            }
        }
        own.sort_unstable();
        own.dedup();
        let value = |key: &str| match users.get(key) {
            Some(value) => value,
            None if key.ends_with(".required") => "false",
            None => "",
        };
        own.into_iter().map(|key| (key.to_string(), value(key).to_string())).collect()
    }

    /// What changed since the last commit. `None` outside a Git repository.
    pub fn changes(&self) -> Option<Vec<Change>> {
        let prefix = String::from_utf8(self.git(&["rev-parse", "--show-prefix"])?).ok()?;
        let prefix = prefix.trim_end_matches('\n');
        // Looking into submodules would use their settings, filters included.
        let args = ["status", "--porcelain=v1", "-z", "--untracked-files=all", "--ignore-submodules=dirty", "--no-renames"];
        let status = self.git_with(&args, &self.without_own_filters())?;
        let mut changes = Vec::new();
        for item in status.split(|b| *b == 0) {
            let Some((code, path)) = std::str::from_utf8(item).ok().and_then(|i| i.split_at_checked(3)) else {
                continue;
            };
            let Some(path) = path.strip_prefix(prefix) else { continue };
            if Path::new(path).file_name().is_some_and(file::is_temporary) {
                continue;
            }
            let kind = if self.root.join(path).symlink_metadata().is_err() {
                ChangeKind::Deleted
            } else if code.starts_with(['?', 'A']) {
                ChangeKind::Added
            } else {
                ChangeKind::Modified
            };
            changes.push(Change { path: path.into(), kind });
        }
        changes.sort_by(|a, b| a.path.cmp(&b.path));
        Some(changes)
    }

    /// The file as of the last commit, if it was in it and is text.
    pub fn committed(&self, path: &str) -> Option<String> {
        self.resolve(path).ok()?;
        let bytes = self.git(&["show", "--no-textconv", &format!("HEAD:./{path}")])?;
        crate::text::decode(&bytes).ok().map(|d| d.text())
    }
}

/// Collects files on one thread, and hands them over when the thread is done.
struct Batch<'a> {
    files: Vec<String>,
    all: &'a Mutex<Vec<String>>,
}

impl Drop for Batch<'_> {
    fn drop(&mut self) {
        self.all.lock().unwrap_or_else(|e| e.into_inner()).append(&mut self.files);
    }
}
