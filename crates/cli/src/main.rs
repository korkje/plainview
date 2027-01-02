use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command as Process, ExitCode, Stdio};
use std::time::{Duration, Instant};

use clap::{CommandFactory, Parser, Subcommand, error::ErrorKind};
use plainview_core::env::{is_env_file, is_key};
use plainview_core::install::{Version, is_npm, parse_version};
use plainview_core::platform::{self, Stream};
use plainview_core::protocol::{Command, LOST, Open, Reply, Updater, connect, send};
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
    /// Install the newest version
    Update,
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
        Some(Action::Update) => update(),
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
    let reply = ask(&Command::Open(open))?;
    match reply {
        Reply::Opened => Ok(0),
        Reply::Request { result } if args.wait => {
            eprintln!("plainview: waiting for request {}", result.id);
            wait(result.id, args.timeout)
        }
        Reply::Request { result } => print(&result).map(|_| 0),
        Reply::Error { message } => Err(message),
        Reply::Update { .. } => Err(UNEXPECTED.into()),
    }
}

const UNEXPECTED: &str = "unexpected reply from the app";

/// Sends a command to the app, and starts it first if needed.
fn ask(command: &Command) -> Result<Reply, String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match send(connect_or_start()?, command) {
            // It is quitting, so wait for it to end and start it again.
            Err(message) if message == LOST && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            reply => return reply,
        }
    }
}

/// The launcher that npm installs knows this one, and then has npm do it. On Windows
/// npm cannot replace a command that is running.
const LEAVE_IT_TO_NPM: u8 = 86;

fn update() -> Result<u8, String> {
    eprintln!("Looking for a newer version");
    let (version, by) = match ask(&Command::Update)? {
        Reply::Update { version: Some(version), by } => (version, by),
        Reply::Update { version: None, .. } => {
            println!("plainview is up to date");
            return Ok(0);
        }
        Reply::Error { message } => return Err(message),
        _ => return Err(UNEXPECTED.into()),
    };
    match by {
        // The installer replaces this command too, so it must not wait for it.
        Updater::App if cfg!(windows) => {
            println!("Installing plainview {version}. What you had open comes back when it is done.");
            Ok(0)
        }
        Updater::App => installed(&version),
        Updater::Script => {
            println!("Installing plainview {version} with {}", by.command());
            let status = Process::new("sh").args(["-c", by.command()]).status().map_err(|e| e.to_string())?;
            if !status.success() {
                return Err("the new version was not installed".into());
            }
            if quit(&Command::Restart).is_err() {
                println!("The new version opens the next time plainview starts.");
            }
            Ok(0)
        }
        Updater::Npm if std::env::var_os("PLAINVIEW_NPM").is_some() => {
            quit(&Command::Quit)?;
            Ok(LEAVE_IT_TO_NPM)
        }
        Updater::Npm | Updater::Nobody => {
            println!("plainview {version} is out. To get it, run {}", by.command());
            Ok(0)
        }
    }
}

/// Waits until the app has installed a version.
fn installed(version: &str) -> Result<u8, String> {
    println!("Installing plainview {version}");
    let app = find_app().ok_or("cannot find the plainview app")?;
    let folder = app.parent().unwrap_or(Path::new("/"));
    // macOS may ask for a password first.
    let deadline = Instant::now() + Duration::from_secs(120);
    while version_in(folder) != parse_version(version) {
        if Instant::now() > deadline {
            return Err("the new version was not installed".into());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    println!("plainview is now {version}");
    Ok(0)
}

/// Ends or restarts the app, if it is running. Fails if something would be lost.
fn quit(command: &Command) -> Result<(), String> {
    let Ok(stream) = connect() else { return Ok(()) };
    match send(stream, command)? {
        Reply::Error { message } => Err(message),
        _ => Ok(()),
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
        _ => Err(UNEXPECTED.into()),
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
    let mut process = platform::spawn_detached(&mut process).map_err(|e| format!("cannot start the app: {e}"))?;
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if let Ok(stream) = connect() {
            return Ok(stream);
        }
        match process.try_wait() {
            // What the system says when a library is missing. Packages for Linux bring it, but npm can't.
            Ok(Some(status)) if cfg!(target_os = "linux") && status.code() == Some(127) => {
                return Err("the app needs WebKitGTK 4.1, which is libwebkit2gtk-4.1-0 on Debian and Ubuntu, and webkit2gtk4.1 on Fedora".into());
            }
            Ok(Some(status)) if !status.success() => return Err(format!("the app stopped while starting ({status})")),
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err("the app did not start in time".into())
}

const APP: &str = if cfg!(windows) { "plainview-app.exe" } else { "plainview-app" };

fn find_app() -> Option<PathBuf> {
    if let Some(app) = std::env::var_os("PLAINVIEW_APP") {
        return Some(app.into());
    }
    let command = platform::canonical(&std::env::current_exe().ok()?).ok()?;
    choose_app(&command, &app_folders(), version_in)
}

/// The app beside the command, except that npm's copy leaves it to an installed one
/// that is at least as new. So nobody ends up with two different apps.
fn choose_app(command: &Path, folders: &[PathBuf], version: impl Fn(&Path) -> Option<Version>) -> Option<PathBuf> {
    let beside = command.with_file_name(APP);
    let mut installed = folders.iter().filter(|folder| !is_npm(folder) && folder.join(APP).is_file());
    let found = if !beside.is_file() {
        installed.next()
    } else if is_npm(command) {
        let own = parse_version(env!("CARGO_PKG_VERSION"));
        installed.find(|folder| version(folder) >= own)
    } else {
        None
    };
    found.map(|folder| folder.join(APP)).or_else(|| beside.is_file().then_some(beside))
}

/// Where the app may be installed. On Windows and Linux that is on the PATH.
fn app_folders() -> Vec<PathBuf> {
    let home = |name: &str, rest: &str| std::env::var_os(name).map(|home| Path::new(&home).join(rest));
    let mut folders = Vec::new();
    if cfg!(target_os = "macos") {
        folders.push("/Applications/Plainview.app/Contents/MacOS".into());
        folders.extend(home("HOME", "Applications/Plainview.app/Contents/MacOS"));
    } else if cfg!(windows) {
        // A terminal that was open during the installation has the old PATH.
        folders.extend(home("LOCALAPPDATA", "Plainview"));
    }
    if let Some(path) = std::env::var_os("PATH") {
        folders.extend(std::env::split_paths(&path).filter(|folder| folder.is_absolute()));
    }
    folders
}

/// The version of the app in a folder, which the command beside it knows.
fn version_in(folder: &Path) -> Option<Version> {
    let mut command = Process::new(folder.join(format!("plainview{}", std::env::consts::EXE_SUFFIX)));
    platform::quiet(&mut command);
    let output = command.arg("--version").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    parse_version(std::str::from_utf8(&output.stdout).ok()?.strip_prefix("plainview ")?)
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
    #[test]
    fn the_copy_from_npm_leaves_it_to_a_newer_installed_app() {
        let dir = tempfile::tempdir().unwrap();
        let folder = |name: &str, has_app: bool| {
            let folder = dir.path().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            if has_app {
                std::fs::write(folder.join(APP), "").unwrap();
            }
            folder
        };
        let (npm, global) = (folder("node_modules/plainview-x", true), folder("lib/node_modules/y", true));
        let (empty, old, new, cargo) = (folder("empty", false), folder("old", true), folder("new", true), folder("cargo", false));
        let version = |path: &Path| {
            assert!(!is_npm(path), "npm's own folders are not an installed app");
            if path.ends_with("new") { parse_version(env!("CARGO_PKG_VERSION")) } else { Some([0, 0, 9]) }
        };
        let choose = |from: &Path, folders: &[&PathBuf]| {
            let folders: Vec<PathBuf> = folders.iter().map(|folder| folder.to_path_buf()).collect();
            choose_app(&from.join("plainview"), &folders, version)
        };
        assert_eq!(choose(&npm, &[&global, &empty, &old, &new]), Some(new.join(APP)));
        assert_eq!(choose(&npm, &[&global, &empty, &old]), Some(npm.join(APP)), "the installed one is too old");
        assert_eq!(choose(&npm, &[]), Some(npm.join(APP)));
        assert_eq!(choose(&old, &[&new]), Some(old.join(APP)), "an installed command keeps to its own app");
        assert_eq!(choose(&cargo, &[&global, &empty, &old]), Some(old.join(APP)), "a command alone takes what there is");
        assert_eq!(choose(&cargo, &[&global, &empty]), None);
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(parse_version("0.10.0\n") > parse_version("0.9.12"));
        assert_eq!(parse_version("0.1"), None);
        assert!(None < parse_version("0.0.1"));
    }
}
