//! One open file: what the user last saw, what they saved, and what changed.

use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::{env, file, platform, text};

type Bytes = Option<Vec<u8>>;

pub struct Session {
    path: PathBuf,
    is_env: bool,
    hasher: RandomState,
    /// The version shown in the editor. `None` means the file does not exist.
    shown: Bytes,
    /// The file when `poll` last read it.
    stamp: file::Stamp,
    /// A newer version on disk that the user has not accepted or overwritten.
    incoming: Option<Bytes>,
    /// The file just before the user's first save.
    before: Option<Bytes>,
    saved: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Document {
    pub text: String,
    pub version: String,
    pub exists: bool,
    /// Why the text cannot be shown, if it cannot.
    pub problem: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SaveResult {
    Saved { version: String },
    Conflict { disk: Document },
}

impl Session {
    pub fn open(path: &Path) -> Result<Self, String> {
        let name = path.file_name().ok_or("That is not a file")?;
        let resolved = match platform::canonical(path) {
            Ok(path) => path,
            Err(_) if path.is_symlink() => return Err("The link points to a missing file".into()),
            Err(_) if env::is_env_file(path) => path
                .parent()
                .and_then(|folder| platform::canonical(folder).ok())
                .ok_or("The folder does not exist")?
                .join(name),
            Err(e) => return Err(format!("Cannot open the file: {e}")),
        };
        let stamp = file::stamp(&resolved);
        let shown = file::read(&resolved).map_err(|e| e.to_string())?;
        if let Some(bytes) = &shown {
            text::decode(bytes)?;
        }
        Ok(Self {
            is_env: env::is_env_file(path) || env::is_env_file(&resolved),
            path: resolved,
            hasher: RandomState::new(),
            shown,
            stamp,
            incoming: None,
            before: None,
            saved: None,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_env(&self) -> bool {
        self.is_env
    }

    pub fn document(&self) -> Document {
        self.describe(&self.shown)
    }

    fn version(&self, bytes: &Bytes) -> String {
        format!("{:016x}", self.hasher.hash_one(bytes))
    }

    fn describe(&self, bytes: &Bytes) -> Document {
        let decoded = text::decode(bytes.as_deref().unwrap_or_default());
        Document {
            version: self.version(bytes),
            exists: bytes.is_some(),
            problem: decoded.as_ref().err().cloned(),
            text: decoded.map(|d| d.text()).unwrap_or_default(),
        }
    }

    /// Whether `poll` would read the file, given its stamp now.
    pub fn is_outdated(&self, stamp: &file::Stamp) -> bool {
        &self.stamp != stamp
    }

    /// Returns the file's new contents the first time they are seen to differ.
    pub fn poll(&mut self) -> Result<Option<Document>, String> {
        let stamp = file::stamp(&self.path);
        if stamp == self.stamp {
            return Ok(None);
        }
        let disk = file::read(&self.path).map_err(|e| e.to_string())?;
        self.stamp = stamp;
        if &disk == self.incoming.as_ref().unwrap_or(&self.shown) {
            return Ok(None);
        }
        let document = self.describe(&disk);
        self.incoming = Some(disk);
        Ok(Some(document))
    }

    /// The editor now shows `version`. Returns false if that version is outdated.
    pub fn accept(&mut self, version: &str) -> bool {
        match self.incoming.take() {
            Some(bytes) if self.version(&bytes) == version => {
                self.shown = bytes;
                true
            }
            other => {
                self.incoming = other;
                self.version(&self.shown) == version
            }
        }
    }

    /// Saves, unless the file on disk is neither the version shown in the editor
    /// nor `overwrite`, a conflicting version the user chose to replace.
    pub fn save(&mut self, text: &str, overwrite: Option<&str>) -> Result<SaveResult, String> {
        let disk = file::read(&self.path).map_err(|e| e.to_string())?;
        if disk != self.shown && overwrite != Some(self.version(&disk).as_str()) {
            return Ok(self.conflict(disk));
        }
        let bytes = text::decode(self.shown.as_deref().unwrap_or_default())?.encode(text);
        if disk.as_ref() != Some(&bytes) {
            if !file::replace(&self.path, &bytes, disk.as_deref())
                .map_err(|e| format!("The file was not saved: {e}"))?
            {
                let disk = file::read(&self.path).map_err(|e| e.to_string())?;
                return Ok(self.conflict(disk));
            }
            self.before.get_or_insert(disk);
            self.saved = Some(bytes.clone());
        }
        self.shown = Some(bytes);
        self.incoming = None;
        Ok(SaveResult::Saved { version: self.version(&self.shown) })
    }

    fn conflict(&mut self, disk: Bytes) -> SaveResult {
        let document = self.describe(&disk);
        self.incoming = Some(disk);
        SaveResult::Conflict { disk: document }
    }

    /// Whether the user's saves changed the file.
    pub fn changed(&self) -> bool {
        self.before.as_ref().is_some_and(|before| before != &self.saved)
    }

    /// The keys the user's saves changed, for a changed `.env` file.
    pub fn changed_keys(&self) -> Option<Vec<String>> {
        if !self.is_env || !self.changed() {
            return None;
        }
        let text = |bytes: &Bytes| {
            text::decode(bytes.as_deref().unwrap_or_default()).map(|d| d.text()).unwrap_or_default()
        };
        Some(env::changed_keys(&text(self.before.as_ref()?), &text(&self.saved)))
    }
}
