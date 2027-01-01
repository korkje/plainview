//! Everything Plainview does without a UI: reading and saving files,
//! understanding `.env` files, and tracking requests from the CLI.

pub mod env;
pub mod file;
pub mod folder;
pub mod protocol;
pub mod requests;
pub mod server;
pub mod session;
pub mod text;
