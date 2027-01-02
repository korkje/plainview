//! Messages between the CLI and the app: one JSON line each way per connection.

use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::platform::{self, Stream};
use crate::requests::RequestResult;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "lowercase")]
pub enum Command {
    Open(Open),
    /// The app was started again, from the system, with these files or none.
    Launch { paths: Vec<PathBuf> },
    /// Answered by an app that can still open things.
    Ping,
    Status { id: String },
    Wait { id: String, timeout: Option<u64> },
    Cancel { id: String },
    /// Look for a newer version, and install it if this app can do that itself.
    Update,
    /// Start again, because another version was installed. Refused if anything would be lost.
    Restart,
    /// Make room for another version. Refused if anything would be lost.
    Quit,
}

/// What installs a newer version of the app that is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Updater {
    /// The app itself.
    App,
    /// The install script, which uses the system's packages.
    Script,
    Npm,
    /// It was built by hand.
    Nobody,
}

impl Updater {
    /// What to type to get the newest version.
    pub fn command(self) -> &'static str {
        match self {
            Updater::App => "plainview update",
            Updater::Script => "curl -fsSL https://pv.ola.dev/install.sh | sh",
            Updater::Npm => "npm install -g plainview@latest",
            Updater::Nobody => "git pull && pnpm build",
        }
    }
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
    /// The newer version, if there is one. If the app installs it, that happens next.
    Update { version: Option<String>, by: Updater },
    Error { message: String },
}

/// The folder that holds the socket. Only the current user may open it.
pub fn runtime_dir() -> io::Result<PathBuf> {
    match std::env::var_os("PLAINVIEW_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        Some(dir) => Ok(dir.into()),
        None => platform::default_runtime_dir(),
    }
}

pub fn socket_path() -> io::Result<PathBuf> {
    Ok(runtime_dir()?.join("app.sock"))
}

pub fn connect() -> io::Result<Stream> {
    Stream::connect(socket_path()?)
}

/// What `send` says if the app ended meanwhile.
pub const LOST: &str = "the app closed before it could answer";

/// Sends a command to the app and waits for its reply.
pub fn send(mut stream: Stream, command: &Command) -> Result<Reply, String> {
    let mut line = serde_json::to_vec(command).map_err(|e| e.to_string())?;
    line.push(b'\n');
    platform::allow_focus();
    stream.write_all(&line).map_err(|_| LOST)?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).map_err(|_| LOST)?;
    if reply.is_empty() {
        return Err(LOST.into());
    }
    serde_json::from_str(&reply).map_err(|_| "unexpected reply from the app".into())
}
