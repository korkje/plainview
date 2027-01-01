//! The app's side of the local channel.

use std::fs::{self, File, Permissions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Arc;
use std::time::Duration;

use crate::protocol::{Command, Open, Reply, runtime_dir, socket_path};
use crate::requests::{Requests, Status};

pub trait App: Send + Sync + 'static {
    fn open(&self, open: Open, request: Option<String>) -> Result<(), String>;
    /// A request was cancelled from the command line.
    fn withdrawn(&self, id: &str);
}

pub struct Server {
    listener: UnixListener,
    _lock: File,
}

/// Returns `None` if another app process is already running.
pub fn bind() -> io::Result<Option<Server>> {
    let dir = runtime_dir()?;
    fs::create_dir_all(&dir)?;
    fs::set_permissions(&dir, Permissions::from_mode(0o700))?;
    let lock = File::create(dir.join("app.lock"))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => return Ok(None),
        Err(fs::TryLockError::Error(e)) => return Err(e),
    }
    // Holding the lock means any socket here was left by a process that ended.
    let socket = socket_path()?;
    match fs::remove_file(&socket) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let listener = UnixListener::bind(&socket)?;
    fs::set_permissions(&socket, Permissions::from_mode(0o600))?;
    Ok(Some(Server { listener, _lock: lock }))
}

impl Server {
    /// Handles connections until the process ends.
    pub fn run(self, app: Arc<dyn App>, requests: Arc<Requests>) {
        for stream in self.listener.incoming().flatten() {
            let (app, requests) = (app.clone(), requests.clone());
            std::thread::spawn(move || {
                let _ = handle(stream, &*app, &requests);
            });
        }
    }
}

fn handle(mut stream: UnixStream, app: &dyn App, requests: &Requests) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut line = String::new();
    BufReader::new(&stream).take(64 * 1024).read_line(&mut line)?;
    let reply = match serde_json::from_str(&line) {
        Ok(command) => run(command, app, requests),
        Err(_) => Reply::Error { message: "The app did not understand the command".into() },
    };
    let mut line = serde_json::to_vec(&reply)?;
    line.push(b'\n');
    stream.write_all(&line)
}

fn run(command: Command, app: &dyn App, requests: &Requests) -> Reply {
    let found = |id: &str, result| match result {
        Some(result) => Reply::Request { result },
        None => Reply::Error { message: format!("There is no request {id}") },
    };
    match command {
        Command::Open(open) => {
            let request = open.request.then(|| requests.create());
            let id = request.as_ref().map(|r| r.id.clone());
            match app.open(open, id.clone()) {
                Ok(()) => request.map_or(Reply::Opened, |result| Reply::Request { result }),
                Err(message) => {
                    if let Some(id) = id {
                        requests.remove(&id);
                    }
                    Reply::Error { message }
                }
            }
        }
        Command::Status { id } => found(&id, requests.get(&id)),
        Command::Wait { id, timeout } => {
            found(&id, requests.wait(&id, timeout.map(Duration::from_secs)))
        }
        Command::Cancel { id } => {
            if requests.finish(&id, Status::Cancelled, None) {
                app.withdrawn(&id);
            }
            found(&id, requests.get(&id))
        }
    }
}
