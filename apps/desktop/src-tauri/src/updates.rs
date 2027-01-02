//! Newer versions: looks for one once a day, and installs it when asked to.
//!
//! On macOS and Windows the app replaces itself, with a download that must carry
//! plainview's own signature. On Linux, and for a copy from npm, it only says what
//! to run.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use plainview_core::install::{is_npm, parse_version};
use plainview_core::protocol::Updater;
use plainview_core::{platform, server};
use serde::{Deserialize, Serialize};
use tauri::menu::CheckMenuItem;
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_dialog::{MessageDialogButtons, MessageDialogResult};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::{Plainview, say};

const DAY: u64 = 24 * 60 * 60;

#[derive(Default)]
pub struct Updates {
    known: Mutex<Known>,
    /// What happens when the last window has closed.
    next: Mutex<Next>,
    /// The menu item that turns the daily look on and off.
    daily: Mutex<Option<CheckMenuItem<Wry>>>,
    /// Held while downloading, so that it happens once.
    working: Mutex<()>,
}

/// Kept between sessions.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    off: bool,
    /// When it last looked, in seconds since 1970.
    looked: u64,
    newest: Option<String>,
}

#[derive(Default)]
enum Next {
    #[default]
    Quit,
    Restart(Vec<PathBuf>),
    Install(Box<Update>, Vec<u8>, Vec<PathBuf>),
}

/// What to open again after a restart.
#[derive(Default, Serialize, Deserialize)]
pub struct Reopen {
    pub paths: Vec<PathBuf>,
    /// Why the new version could not be installed, if it could not.
    pub problem: Option<String>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs network work to its end. On a thread of its own, because commands from the
/// page run where waiting like this is not allowed.
fn wait<T: Send>(work: impl Future<Output = T> + Send) -> T {
    std::thread::scope(|scope| scope.spawn(|| tauri::async_runtime::block_on(work)).join().expect("network work does not panic"))
}

/// Where the file called `name` is kept. Tests have a folder of their own.
fn kept(app: &AppHandle, name: &str) -> Option<PathBuf> {
    let folder = match std::env::var_os("PLAINVIEW_RUNTIME_DIR").filter(|dir| !dir.is_empty()) {
        Some(folder) => folder.into(),
        None => app.path().app_config_dir().ok()?,
    };
    Some(folder.join(name))
}

fn read<T: for<'a> Deserialize<'a>>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn write(path: Option<PathBuf>, value: &impl Serialize) {
    let (Some(path), Ok(bytes)) = (path, serde_json::to_vec(value)) else { return };
    // Without it, plainview only looks again sooner than it has to.
    let _ = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(path, bytes));
}

fn change(app: &AppHandle, work: impl FnOnce(&mut Known)) {
    let state = app.state::<Updates>();
    let mut known = lock(&state.known);
    work(&mut known);
    write(kept(app, "updates.json"), &*known);
}

/// This program. Linux marks the path of one that was replaced while it runs.
fn program() -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?;
    let text = path.to_str().and_then(|path| path.strip_suffix(" (deleted)")).map(PathBuf::from);
    Some(text.unwrap_or(path))
}

/// What installed this copy, and so has to bring the next version.
fn by() -> Updater {
    #[cfg(feature = "e2e")]
    match std::env::var("PLAINVIEW_E2E_UPDATER").as_deref() {
        Ok("app") => return Updater::App,
        Ok("script") => return Updater::Script,
        _ => {}
    }
    let Some(program) = program() else { return Updater::Nobody };
    let within = |part: &str| program.components().any(|found| found.as_os_str() == part);
    if is_npm(&program) {
        Updater::Npm
    } else if cfg!(target_os = "macos") {
        // An app that was not moved from its disk image cannot be replaced.
        let fixed = program.starts_with("/Volumes") || within("AppTranslocation");
        if within("Contents") && !fixed { Updater::App } else { Updater::Nobody }
    } else if cfg!(windows) {
        if program.with_file_name("uninstall.exe").is_file() { Updater::App } else { Updater::Nobody }
    } else if program.starts_with("/usr/bin") {
        Updater::Script
    } else {
        Updater::Nobody
    }
}

/// Asks GitHub for the newest version. Says nothing about this computer.
fn look(app: &AppHandle) -> Result<Option<Update>, String> {
    let builder = app.updater_builder().timeout(Duration::from_secs(20));
    #[cfg(feature = "e2e")]
    let builder = match std::env::var("PLAINVIEW_E2E_UPDATES").ok().and_then(|url| url.parse().ok()) {
        Some(url) => builder.endpoints(vec![url]).map_err(|e| e.to_string())?,
        None => return Ok(None),
    };
    let found = builder.build().and_then(|updater| wait(updater.check()));
    let found = found.map_err(|e| format!("Could not look for a newer version: {e}"))?;
    let newest = found.as_ref().map(|update| update.version.clone());
    change(app, |known| {
        known.looked = now();
        known.newest = newest.clone();
    });
    let _ = app.emit("update", newest);
    Ok(found)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

/// Looks once a day from now on, unless that is turned off.
pub fn start(app: &AppHandle) {
    if let Some(known) = kept(app, "updates.json").and_then(|path| read(&path)) {
        *lock(&app.state::<Updates>().known) = known;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        // Opening what was asked for comes first.
        std::thread::sleep(Duration::from_secs(if cfg!(feature = "e2e") { 0 } else { 10 }));
        loop {
            let Known { off, looked, .. } = lock(&app.state::<Updates>().known).clone();
            // A clock that was set back must not stop it for long.
            if !off && by() != Updater::Nobody && now().abs_diff(looked) >= DAY {
                // Without a connection it tries again later.
                let _ = look(&app);
            }
            std::thread::sleep(Duration::from_secs(60 * 60));
        }
    });
}

/// The newer version, if one was found earlier.
#[tauri::command]
pub fn newer_version(app: AppHandle) -> Option<String> {
    let newest = lock(&app.state::<Updates>().known).newest.clone()?;
    (parse_version(&newest) > parse_version(&current(&app))).then_some(newest)
}

fn current(app: &AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Installs the newest version, which closes all windows and opens them again.
/// Gives the command to run instead, if the app cannot do that.
#[tauri::command(async)]
pub fn update(app: AppHandle) -> Result<Option<&'static str>, String> {
    if by() != Updater::App {
        return Ok(Some(by().command()));
    }
    let state = app.state::<Plainview>();
    if state.windows().values().any(|window| window.request.is_some()) {
        return Err("A command is waiting for your answer in another window. Finish that first.".into());
    }
    if let Some(update) = look(&app)? {
        prepare(&app, update)?;
        crate::quit(&app);
    }
    Ok(None)
}

/// Downloads a version, to be installed when the last window has closed.
fn prepare(app: &AppHandle, mut update: Update) -> Result<(), String> {
    let updates = app.state::<Updates>();
    let _working = lock(&updates.working);
    update.timeout = Some(Duration::from_secs(15 * 60));
    // This checks the signature too.
    let bytes = wait(update.download(|_, _| {}, || {})).map_err(|e| format!("Could not get plainview {}: {e}", update.version))?;
    *lock(&updates.next) = Next::Install(Box::new(update), bytes, open_paths(app));
    Ok(())
}

/// What is open now, apart from requests.
fn open_paths(app: &AppHandle) -> Vec<PathBuf> {
    let state = app.state::<Plainview>();
    let windows = state.windows();
    let windows = windows.values().filter(|window| window.request.is_none());
    windows.filter_map(|w| w.folder.as_ref().map(|f| f.root()).or(w.file.path()).map(Path::to_path_buf)).collect()
}

/// Fails if quitting now would lose something or leave a command without an answer.
fn idle(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<Plainview>();
    let windows = state.windows();
    if windows.values().any(|window| window.request.is_some()) {
        return Err("a request is still open in plainview, so finish that first".into());
    }
    if windows.values().any(|window| window.unsaved) {
        return Err("plainview has unsaved changes, so save them first".into());
    }
    Ok(())
}

/// For `plainview update`.
pub fn update_for_command(app: &AppHandle) -> Result<(Option<String>, Updater), String> {
    let Some(update) = look(app)? else { return Ok((None, by())) };
    let version = update.version.clone();
    if by() == Updater::App {
        idle(app)?;
        prepare(app, update)?;
        quit_soon(app);
    }
    Ok((Some(version), by()))
}

/// For a command that installs another version.
pub fn quit_for_command(app: &AppHandle, restart: bool) -> Result<(), String> {
    idle(app)?;
    if restart {
        *lock(&app.state::<Updates>().next) = Next::Restart(open_paths(app));
    }
    quit_soon(app);
    Ok(())
}

/// Lets the command hear about it and end. Windows cannot replace it while it runs.
fn quit_soon(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(1));
        crate::quit(&app);
    });
}

/// Call when the user decides to stay, so that quitting later only quits.
pub fn stay(app: &AppHandle) {
    let was = std::mem::take(&mut *lock(&app.state::<Updates>().next));
    if !matches!(was, Next::Quit) {
        let _ = app.emit("update", newer_version(app.clone()));
    }
}

/// Call when everything is closed and the app should end.
pub fn finish(app: &AppHandle) {
    let state = app.state::<Plainview>();
    let windows = state.windows();
    if !windows.is_empty() {
        // Something was opened at the last moment, so stay for that.
        drop(windows);
        state.quitting.store(false, Ordering::Relaxed);
        return stay(app);
    }
    server::stop();
    drop(windows);
    let (update, bytes, paths) = match std::mem::take(&mut *lock(&app.state::<Updates>().next)) {
        Next::Quit => return app.exit(0),
        Next::Restart(paths) => return restart(app, Reopen { paths, problem: None }),
        Next::Install(update, bytes, paths) => (update, bytes, paths),
    };
    let app = app.clone();
    // macOS may ask for a password, which needs the main thread.
    std::thread::spawn(move || {
        app.state::<Plainview>().requests.farewell();
        let path = kept(&app, "reopen.json");
        // On Windows, installing ends this process, and starts the app again.
        write(path, &Reopen { paths: paths.clone(), problem: None });
        let problem = update.install(bytes).err().map(|e| format!("plainview {} was not installed: {e}", update.version));
        restart(&app, Reopen { paths, problem });
    });
}

fn restart(app: &AppHandle, reopen: Reopen) {
    write(kept(app, "reopen.json"), &reopen);
    if let Some(program) = program() {
        let mut command = std::process::Command::new(program);
        // It waits for this process to end.
        let _ = platform::spawn_detached(command.arg("--background"));
    }
    app.exit(0);
}

/// What to open after an update, if the app was started by one.
pub fn reopen(app: &AppHandle) -> Option<Reopen> {
    let path = kept(app, "reopen.json")?;
    let reopen = read(&path);
    let _ = std::fs::remove_file(path);
    reopen
}

/// Makes the menu item for the daily look.
pub fn menu_item(app: &AppHandle) -> tauri::Result<CheckMenuItem<Wry>> {
    let item = CheckMenuItem::with_id(app, "daily-updates", "Check for Updates Daily", true, true, None::<&str>)?;
    *lock(&app.state::<Updates>().daily) = Some(item.clone());
    Ok(item)
}

/// Makes the menu show whether it looks every day. Call once that is known.
pub fn show_daily(app: &AppHandle) {
    let updates = app.state::<Updates>();
    let on = !lock(&updates.known).off;
    if let Some(item) = &*lock(&updates.daily) {
        let _ = item.set_checked(on);
    }
}

pub fn toggle_daily(app: &AppHandle) {
    change(app, |known| known.off = !known.off);
    show_daily(app);
}

/// Looks now, and says what it found. For the menu, and not on the main thread.
pub fn look_and_tell(app: &AppHandle) {
    let found = match look(app) {
        Ok(Some(update)) => update.version,
        Ok(None) => {
            let text = format!("{} is the newest version.", current(app));
            return say(app, "plainview is up to date", text).show(|_| {});
        }
        Err(message) => return say(app, "Could not check for updates", message).show(|_| {}),
    };
    let title = format!("plainview {found} is out");
    if by() != Updater::App {
        return say(app, &title, format!("To get it, run this in a terminal:\n\n{}", by().command())).show(|_| {});
    }
    let text = format!("You have {}. Your windows open again after the update.", current(app));
    let buttons = MessageDialogButtons::OkCancelCustom("Update".into(), "Later".into());
    match say(app, &title, text).buttons(buttons).blocking_show_with_result() {
        MessageDialogResult::Custom(chosen) if chosen == "Update" => {}
        _ => return,
    }
    if let Err(message) = update(app.clone()) {
        say(app, "Could not update plainview", message).show(|_| {});
    }
}
