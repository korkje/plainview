//! Runs the real command against the real server, with a stand-in for the window.

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use plainview_core::protocol::Open;
use plainview_core::requests::{Requests, Status};
use plainview_core::server::{self, App};
use plainview_core::session::Session;
use tempfile::TempDir;

const SECRET: &str = "sk_test_do_not_leak";

struct Windows(Mutex<mpsc::Sender<(Open, Option<String>)>>);

impl App for Windows {
    fn open(&self, open: Open, id: Option<String>) -> Result<(), String> {
        Session::open(&open.path)?;
        self.0.lock().unwrap().send((open, id)).map_err(|e| e.to_string())
    }
    fn withdrawn(&self, _: &str) {}
}

fn plainview(runtime: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_plainview"));
    command.args(args).env("PLAINVIEW_RUNTIME_DIR", runtime).env("PLAINVIEW_APP", "/usr/bin/false");
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    command
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

// One test, because the runtime folder comes from a process-wide variable.
#[test]
fn requests_end_with_the_documented_result() {
    let dir = TempDir::new().unwrap();
    // A name outside ASCII, which the socket's path must survive.
    let runtime = dir.path().join("run æ");
    let env_file = dir.path().join(".env");
    fs::write(&env_file, "A=1\n").unwrap();
    let path = env_file.to_str().unwrap();
    // Safety: no other thread exists yet.
    unsafe { std::env::set_var("PLAINVIEW_RUNTIME_DIR", &runtime) };

    let (sender, opened) = mpsc::channel();
    let requests = Arc::new(Requests::default());
    // The second time finds the socket that the first left behind.
    drop(server::bind().unwrap().unwrap());
    let bound = server::bind().unwrap().unwrap();
    assert!(server::bind().unwrap().is_none(), "only one app may run");
    let store = requests.clone();
    std::thread::spawn(move || bound.run(Arc::new(Windows(Mutex::new(sender))), store));
    let next = || opened.recv_timeout(Duration::from_secs(10)).unwrap();
    let run = |args: &[&str]| plainview(&runtime, args).output().unwrap();

    // Two requests for the same file, answered out of order.
    let first = plainview(&runtime, &[path, "--wait", "--focus", "KEY", "--message", "Hi"]).spawn().unwrap();
    let (open, first_id) = next();
    assert_eq!((open.focus.as_deref(), open.message.as_deref()), (Some("KEY"), Some("Hi")));
    let second = plainview(&runtime, &[path, "--wait"]).spawn().unwrap();
    let second_id = next().1;
    requests.finish(&second_id.unwrap(), Status::Unchanged, None);
    let second = second.wait_with_output().unwrap();
    assert_eq!(second.status.code(), Some(10));

    let mut session = Session::open(&env_file).unwrap();
    session.save(&format!("A=1\nKEY={SECRET}\n"), None).unwrap();
    let first_id = first_id.unwrap();
    requests.finish(&first_id, Status::Saved, session.changed_keys());
    let first = first.wait_with_output().unwrap();
    assert_eq!(first.status.code(), Some(0));
    assert_eq!(
        stdout(&first),
        format!("{{\"version\":1,\"id\":\"{first_id}\",\"status\":\"saved\",\"changed\":[\"KEY\"]}}\n")
    );
    assert!(!String::from_utf8_lossy(&first.stderr).contains(SECRET));

    // Detached: pending, timed out, then withdrawn.
    let detached = run(&[path, "--detach"]);
    let id = next().1.unwrap();
    assert_eq!(detached.status.code(), Some(0));
    assert!(stdout(&detached).contains("\"status\":\"pending\""));
    assert_eq!(run(&["status", &id]).status.code(), Some(12));
    assert_eq!(run(&["wait", &id, "--timeout", "0"]).status.code(), Some(12));
    assert_eq!(run(&["cancel", &id]).status.code(), Some(0));
    assert_eq!(run(&["status", &id]).status.code(), Some(11));

    // Lines in paths.
    assert_eq!(run(&[&format!("{path}:42")]).status.code(), Some(0));
    assert_eq!(next().0.line, Some(42));

    // Errors and incorrect usage.
    assert_eq!(run(&["status", "nope"]).status.code(), Some(1));
    assert_eq!(run(&[dir.path().join("missing.txt").to_str().unwrap()]).status.code(), Some(1));
    for args in [
        &[path, "--wait", "--detach"][..],
        &[path, "--message", "Hi"],
        &["main.rs", "--focus", "KEY"],
        &[path, "--focus", "not a key"],
    ] {
        assert_eq!(run(args).status.code(), Some(2), "{args:?}");
    }

    // Nothing is running here, and the app cannot start.
    let elsewhere = dir.path().join("elsewhere");
    assert_eq!(plainview(&elsewhere, &["status", "x"]).output().unwrap().status.code(), Some(1));
}
