//! Notices changes on disk.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use ignore::gitignore::Gitignore;
use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};
use plainview_core::folder::Folder;
use plainview_core::{file, platform};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::Plainview;

/// Checks the open files. This looks at one file per window, which is cheap and
/// more dependable than system events for files that are replaced when saved.
pub fn open_files(app: AppHandle) {
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let state = app.state::<Plainview>();
        let open: Vec<_> = state
            .windows()
            .iter_mut()
            .filter(|(_, w)| w.ready)
            .filter_map(|(label, w)| Some((label.clone(), w.file.session()?.path().to_owned())))
            .collect();
        for (label, path) in open {
            // A disk that does not answer must not hold up the other windows.
            let stamp = file::stamp(&path);
            let mut windows = state.windows();
            let session = windows.get_mut(&label).and_then(|w| w.file.session());
            let Some(session) = session.filter(|s| s.path() == path && s.is_outdated(&stamp)) else { continue };
            if let Ok(Some(document)) = session.poll() {
                let _ = app.emit_to(label.as_str(), "disk", document);
            }
        }
    }
}

/// Watches a folder for as long as it exists.
pub struct Watcher {
    #[cfg_attr(any(target_os = "macos", windows), allow(dead_code))]
    inner: RecommendedWatcher,
}

#[derive(Clone, Default, Serialize)]
struct Changed {
    /// Folders in which something was added, removed or renamed.
    folders: BTreeSet<String>,
}

impl Watcher {
    pub fn start(app: AppHandle, label: String, folder: Arc<Folder>) -> Option<Self> {
        let (sender, events) = mpsc::channel();
        let mut inner = notify::recommended_watcher(move |event| {
            let _ = sender.send(event);
        })
        .ok()?;
        // macOS and Windows watch a whole tree at once. Linux needs a watch per
        // folder, `node_modules` included, so only folders in view are added.
        let recursive = cfg!(any(target_os = "macos", windows));
        let mode = if recursive { RecursiveMode::Recursive } else { RecursiveMode::NonRecursive };
        inner.watch(folder.root(), mode).ok()?;
        std::thread::spawn(move || {
            let (ignored, _) = Gitignore::new(folder.root().join(".gitignore"));
            while let Ok(first) = events.recv() {
                std::thread::sleep(Duration::from_millis(100));
                let mut changed = Changed::default();
                let mut relevant = false;
                for event in std::iter::once(first).chain(events.try_iter()).flatten() {
                    for path in event.paths.iter().filter(|p| !p.file_name().is_some_and(file::is_temporary)) {
                        relevant |= is_relevant(folder.root(), path, &ignored);
                        if !event.kind.is_access()
                            && let Some(parent) = path.parent().and_then(|p| p.strip_prefix(folder.root()).ok())
                            && !parent.starts_with(".git")
                        {
                            changed.folders.insert(platform::slashed(parent));
                        }
                    }
                }
                if relevant && app.emit_to(label.as_str(), "changed", ()).is_err() {
                    return;
                }
                let _ = app.emit_to(label.as_str(), "folders", changed);
            }
        });
        Some(Self { inner })
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    pub fn add(&mut self, folder: &Path) {
        let _ = self.inner.watch(folder, RecursiveMode::NonRecursive);
    }
}

/// Whether an event may affect what Git reports.
fn is_relevant(root: &Path, path: &Path, ignored: &Gitignore) -> bool {
    let Ok(relative) = path.strip_prefix(root) else { return false };
    if relative.starts_with(".git") {
        // Commits, staging and switching branches. Everything else is noise.
        return relative == Path::new(".git/index") || relative == Path::new(".git/HEAD") || relative.starts_with(".git/refs");
    }
    !ignored.matched_path_or_any_parents(relative, path.is_dir()).is_ignore()
}
