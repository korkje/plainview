use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command as Process, ExitCode, Stdio};
use std::time::{Duration, Instant};

use clap::{CommandFactory, Parser, Subcommand, error::ErrorKind};
use plainview_core::env::{is_env_file, is_key};
use plainview_core::platform::{self, Stream};
use plainview_core::protocol::{Command, LOST, Open, Reply, connect, send};
use plainview_core::requests::RequestResult;

/// Look at a file, change a value, and tell the caller what happened.
#[derive(Parser)]
#[command(name = "plainview", version, args_conflicts_with_subcommands = true)]
struct Args {
    /// File or folder to open, optionally with a line: src/app.ts:42 [default: this folder]
    path: Option<String>,
    /// Block until the user finishes, then print the result as JSON
    #[arg(long, conflicts_with = "detach")]
    wait: bool,
    /// Print a request ID as JSON and return at once
    #[arg(long)]
    detach: bool,
    /// Jump to a key in a .env file and edit its value
    #[arg(long, value_name = "KEY")]
    focus: Option<String>,
    /// Show a short request above the file (needs --wait or --detach)
    #[arg(long, value_name = "TEXT")]
    message: Option<String>,
    /// Stop waiting after this many seconds; the request stays open
    #[arg(long, value_name = "SECONDS", requires = "wait")]
    timeout: Option<u64>,
    #[command(subcommand)]
    action: Option<Action>,
}

#[derive(Subcommand)]
enum Action {
    /// Print the current state of a request
    Status { id: String },
    /// Wait for a request to finish
    Wait {
        id: String,
        #[arg(long, value_name = "SECONDS")]
        timeout: Option<u64>,
    },
    /// Withdraw a request
    Cancel { id: String },
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("plainview: {message}");
            ExitCode::from(1)
        }
    }
}

fn usage(message: &str) -> ! {
    Args::command().error(ErrorKind::ValueValidation, message).exit()
}

fn run(args: Args) -> Result<u8, String> {
    match args.action {
        Some(Action::Status { id }) => print(&request(Command::Status { id })?).map(|r| r.status.exit_code()),
        Some(Action::Wait { id, timeout }) => wait(id, timeout),
        Some(Action::Cancel { id }) => print(&request(Command::Cancel { id })?).map(|_| 0),
        None => open(args),
    }
}

fn open(args: Args) -> Result<u8, String> {
    let (path, line) = split_line(args.path.as_deref().unwrap_or("."));
    let is_request = args.wait || args.detach;
    if args.message.is_some() && !is_request {
        usage("--message needs --wait or --detach");
    }
    if let Some(key) = &args.focus {
        if !is_env_file(&path) {
            usage("--focus only works with .env files");
        }
        if !is_key(key) {
            usage("--focus needs a valid key name");
        }
    }
    let open = Open {
        path: std::path::absolute(path).map_err(|e| e.to_string())?,
        line,
        focus: args.focus,
        message: args.message,
        request: is_request,
    };
    let open = Command::Open(open);
    let deadline = Instant::now() + Duration::from_secs(10);
    let reply = loop {
        match send(connect_or_start()?, &open) {
            // It is quitting, so wait for it to end and start it again.
            Err(message) if message == LOST && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            reply => break reply?,
        }
    };
    match reply {
        Reply::Opened => Ok(0),
        Reply::Request { result } if args.wait => {
            eprintln!("plainview: waiting for request {}", result.id);
            wait(result.id, args.timeout)
        }
        Reply::Request { result } => print(&result).map(|_| 0),
        Reply::Error { message } => Err(message),
    }
}

fn wait(id: String, timeout: Option<u64>) -> Result<u8, String> {
    print(&request(Command::Wait { id, timeout })?).map(|r| r.status.exit_code())
}

fn print(result: &RequestResult) -> Result<&RequestResult, String> {
    let json = serde_json::to_string(result).map_err(|e| e.to_string())?;
    writeln!(io::stdout(), "{json}").map_err(|e| e.to_string())?;
    Ok(result)
}

/// Splits `file:42` and `file:42:7`, unless a file with that exact name exists.
fn split_line(arg: &str) -> (PathBuf, Option<usize>) {
    let whole = PathBuf::from(arg);
    if whole.exists() {
        return (whole, None);
    }
    let number = |s: &str| s.parse::<usize>().ok().filter(|n| *n > 0);
    let Some((rest, last)) = arg.rsplit_once(':') else { return (whole, None) };
    let Some(last) = number(last) else { return (whole, None) };
    match rest.rsplit_once(':').and_then(|(path, line)| Some((path, number(line)?))) {
        Some((path, line)) => (path.into(), Some(line)),
        None => (rest.into(), Some(last)),
    }
}

/// Asks about an existing request, so there is no point in starting the app.
fn request(command: Command) -> Result<RequestResult, String> {
    let stream = connect().map_err(|_| "the app is not running, so its requests are gone")?;
    match send(stream, &command)? {
        Reply::Request { result } => Ok(result),
        Reply::Error { message } => Err(message),
        Reply::Opened => Err("unexpected reply from the app".into()),
    }
}

fn connect_or_start() -> Result<Stream, String> {
    match connect() {
        Ok(stream) => return Ok(stream),
        // Such as a path that is too long for a socket. Starting the app would not help.
        Err(e) if e.kind() == io::ErrorKind::InvalidInput => return Err(format!("cannot reach the app: {e}")),
        Err(_) => {}
    }
    let app = find_app().ok_or("cannot find the plainview app")?;
    let mut process = Process::new(app);
    process.arg("--background");
    process.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    platform::spawn_detached(&mut process).map_err(|e| format!("cannot start the app: {e}"))?;
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if let Ok(stream) = connect() {
            return Ok(stream);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err("the app did not start in time".into())
}

fn find_app() -> Option<PathBuf> {
    if let Some(app) = std::env::var_os("PLAINVIEW_APP") {
        return Some(app.into());
    }
    let name = format!("plainview-app{}", std::env::consts::EXE_SUFFIX);
    let beside = platform::canonical(&std::env::current_exe().ok()?).ok()?.with_file_name(name);
    let installed = Path::new("/Applications/Plainview.app/Contents/MacOS/plainview-app");
    [beside.as_path(), installed].into_iter().find(|p| p.is_file()).map(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_split_from_paths() {
        for (arg, path, line) in [
            ("app.ts", "app.ts", None),
            ("app.ts:42", "app.ts", Some(42)),
            ("app.ts:42:7", "app.ts", Some(42)),
            (r"C:\x\app.ts", r"C:\x\app.ts", None),
            (r"C:\x\app.ts:42", r"C:\x\app.ts", Some(42)),
            ("C:/x/app.ts:42:7", "C:/x/app.ts", Some(42)),
        ] {
            assert_eq!(split_line(arg), (path.into(), line), "{arg}");
        }
    }
}
