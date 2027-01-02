//! The app's side of the local channel.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::platform::{self, Listener, Stream};
use crate::protocol::{self, Command, Open, Reply, Updater, runtime_dir, socket_path};
use crate::requests::{Requests, Status};

pub trait App: Send + Sync + 'static {
    fn open(&self, open: Open, request: Option<String>) -> Result<(), String>;
    /// A request is cancelled from the command line. Ends it, if its window is open.
    fn withdrawn(&self, id: &str);
    /// The app was started again, from the system, with these files or none.
    fn launched(&self, _paths: Vec<PathBuf>) {}
    /// Gives the newer version, if there is one, and what installs it.
    fn update(&self) -> Result<(Option<String>, Updater), String> {
        Ok((None, Updater::Nobody))
    }
    /// Ends the app, and starts it again if asked to, unless something would be lost.
    fn quit(&self, _restart: bool) -> Result<(), String> {
        Ok(())
    }
}

pub struct Server {
    listener: Listener,
    _lock: File,
}

static STOPPED: AtomicBool = AtomicBool::new(false);

/// Call when the app is about to end. From then on it only tells how requests
/// ended. A command that wants to open something starts the app again.
pub fn stop() {
    STOPPED.store(true, Ordering::SeqCst);
}

pub fn stopped() -> bool {
    STOPPED.load(Ordering::SeqCst)
}

/// Whether an app is running that can still open things.
fn answers() -> bool {
    protocol::connect().is_ok_and(|stream| {
        // One that is still starting does not answer yet.
        let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
        protocol::send(stream, &Command::Ping).is_ok()
    })
}

/// Returns `None` if another app process is already running. Waits for one that is
/// about to end.
pub fn bind() -> io::Result<Option<Server>> {
    let dir = runtime_dir()?;
    fs::create_dir_all(&dir)?;
    platform::private_folder(&dir)?;
    let lock = File::create(dir.join("app.lock"))?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match lock.try_lock() {
            Ok(()) => break,
            // It answers, or it is still starting or already stopping.
            Err(fs::TryLockError::WouldBlock) if answers() || Instant::now() > deadline => {
                return Ok(None);
            }
            Err(fs::TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(20)),
            Err(fs::TryLockError::Error(e)) => return Err(e),
        }
    }
    // Holding the lock means any socket here was left by a process that ended.
    let socket = socket_path()?;
    match fs::remove_file(&socket) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let listener = Listener::bind(&socket)?;
    platform::private_socket(&socket)?;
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

fn handle(mut stream: Stream, app: &dyn App, requests: &Requests) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut line = String::new();
    BufReader::new(&stream).take(64 * 1024).read_line(&mut line)?;
    let command = serde_json::from_str(&line);
    let needs_app = matches!(command, Ok(Command::Open(_) | Command::Launch { .. } | Command::Ping | Command::Update));
    // Without a reply, the command knows that it should start the app again.
    if needs_app && stopped() {
        return Ok(());
    }
    let reply = match command {
        Ok(command) => run(command, app, requests),
        Err(_) => Reply::Error { message: "The app did not understand the command".into() },
    };
    // It failed because the app began to end meanwhile.
    if needs_app && stopped() && matches!(reply, Reply::Error { .. }) {
        return Ok(());
    }
    let mut line = serde_json::to_vec(&reply)?;
    line.push(b'\n');
    stream.write_all(&line)
}

fn run(command: Command, app: &dyn App, requests: &Requests) -> Reply {
    let found = |id: &str, result| match result {
        Some(result) => Reply::Request { result },
        None => Reply::Error { message: format!("There is no request {id}") },
    };
    let done = |result: Result<(), String>| match result {
        Ok(()) => Reply::Opened,
        Err(message) => Reply::Error { message },
    };
    match command {
        Command::Ping => Reply::Opened,
        Command::Update => match app.update() {
            Ok((version, by)) => Reply::Update { version, by },
            Err(message) => Reply::Error { message },
        },
        Command::Restart => done(app.quit(true)),
        Command::Quit => done(app.quit(false)),
        Command::Launch { paths } => {
            app.launched(paths);
            Reply::Opened
        }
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
            // The window knows what was saved before this, so it goes first.
            app.withdrawn(&id);
            requests.finish(&id, Status::Cancelled, None);
            found(&id, requests.get(&id))
        }
    }
}
