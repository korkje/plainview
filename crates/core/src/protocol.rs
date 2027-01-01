//! Messages between the CLI and the app: one JSON line each way per connection.

use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::requests::RequestResult;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "lowercase")]
pub enum Command {
    Open(Open),
    Status { id: String },
    Wait { id: String, timeout: Option<u64> },
    Cancel { id: String },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Open {
    pub path: PathBuf,
    pub line: Option<usize>,
    pub focus: Option<String>,
    pub message: Option<String>,
    /// Whether the caller wants to know how this ends.
    pub request: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "lowercase")]
pub enum Reply {
    Opened,
    Request { result: RequestResult },
    Error { message: String },
}

/// The folder that holds the socket. Only the current user may open it.
pub fn runtime_dir() -> io::Result<PathBuf> {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = var("PLAINVIEW_RUNTIME_DIR") {
        return Ok(dir);
    }
    let home = || var("HOME").ok_or_else(|| io::Error::other("HOME is not set"));
    if cfg!(target_os = "macos") {
        return Ok(home()?.join("Library/Application Support/Plainview"));
    }
    match var("XDG_RUNTIME_DIR") {
        Some(dir) => Ok(dir.join("plainview")),
        None => Ok(home()?.join(".local/state/plainview")),
    }
}

pub fn socket_path() -> io::Result<PathBuf> {
    Ok(runtime_dir()?.join("app.sock"))
}
