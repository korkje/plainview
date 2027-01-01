//! Everything plainview does without a UI: reading and saving files,
//! understanding `.env` files, and tracking requests from the CLI.

pub mod env;
pub mod file;
pub mod folder;
pub mod install;
#[cfg_attr(unix, path = "unix.rs")]
#[cfg_attr(windows, path = "windows.rs")]
pub mod platform;
pub mod protocol;
pub mod requests;
pub mod server;
pub mod session;
pub mod text;
