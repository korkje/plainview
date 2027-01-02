//! On its own, because stopping is for the whole process.

use std::io::{Read, Write};
use std::sync::Arc;

use plainview_core::protocol::{self, Command, LOST, Open};
use plainview_core::requests::Requests;
use plainview_core::server::{self, App};

/// Begins to end while it opens something, and so cannot open it.
struct Ending;

impl App for Ending {
    fn open(&self, _: Open, _: Option<String>) -> Result<(), String> {
        server::stop();
        Err("Cannot open a window".into())
    }

    fn withdrawn(&self, _: &str) {}
}

#[test]
fn a_command_hears_nothing_from_an_app_that_is_ending_so_it_starts_it_again() {
    let dir = tempfile::tempdir().unwrap();
    // Safety: no other thread is running yet.
    unsafe { std::env::set_var("PLAINVIEW_RUNTIME_DIR", dir.path()) };
    let server = server::bind().unwrap().unwrap();
    std::thread::spawn(move || server.run(Arc::new(Ending), Arc::new(Requests::default())));
    let open = Command::Open(Open { request: true, ..Open::default() });
    assert_eq!(protocol::send(protocol::connect().unwrap(), &open).unwrap_err(), LOST);
    // Neither does one that comes later, but it can still ask about requests.
    assert_eq!(protocol::send(protocol::connect().unwrap(), &open).unwrap_err(), LOST);
    let mut stream = protocol::connect().unwrap();
    stream.write_all(b"{\"command\":\"status\",\"id\":\"x\"}\n").unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    assert!(reply.contains("There is no request x"), "{reply}");
}
