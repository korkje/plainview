//! Sets up the command for the terminal. On macOS nothing else installs it. The
//! packages for Windows and Linux do, so there this only adds `pv`.

use std::path::{Path, PathBuf};

use plainview_core::install::{self, NAMES, State};
use tauri::AppHandle;
use tauri_plugin_dialog::{MessageDialogButtons, MessageDialogResult};

/// The command that comes with this app.
fn command() -> Option<PathBuf> {
    let app = std::env::current_exe().ok()?;
    Some(app.with_file_name(format!("plainview{}", std::env::consts::EXE_SUFFIX)))
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Where the names go.
fn target(command: &Path) -> Option<PathBuf> {
    #[cfg(feature = "e2e")]
    if let Some(folder) = std::env::var_os("PLAINVIEW_E2E_BIN") {
        return Some(folder.into());
    }
    if cfg!(target_os = "macos") {
        Some("/usr/local/bin".into())
    } else if cfg!(windows) {
        // The installer put this on the PATH.
        command.parent().map(Path::to_path_buf)
    } else {
        Some(home()?.join(".local/bin"))
    }
}

fn states(command: &Path) -> [State; 2] {
    let folders = install::folders(std::env::var_os("PATH"), home().as_deref());
    // What the developer has installed must not matter to the tests.
    #[cfg(feature = "e2e")]
    let folders = std::env::var_os("PLAINVIEW_E2E_BIN").map_or(folders, |folder| vec![folder.into()]);
    NAMES.map(|name| install::state(name, command, &folders))
}

/// Whether npm brought this copy. npm takes care of the command then, and may remove
/// the copy at any time, so nothing should lead to it.
fn is_npm(command: &Path) -> bool {
    command.components().any(|part| part.as_os_str() == "node_modules")
}

/// Whether the terminal does not know `plainview` yet.
#[tauri::command(async)]
pub fn command_missing() -> bool {
    command().is_some_and(|command| !is_npm(&command) && matches!(states(&command)[0], State::Missing | State::Outdated))
}

/// Asks what to install, and installs it.
#[tauri::command(async)]
pub fn install_command(app: AppHandle) {
    let say = |title: &str, text: String, buttons: MessageDialogButtons| {
        crate::say(&app, title, text).buttons(buttons).blocking_show_with_result()
    };
    let tell = |title: &str, text: String| drop(say(title, text, MessageDialogButtons::Ok));
    let (Some(command), cancel) = (command().filter(|command| command.is_file()), || "Cancel".to_owned()) else {
        return tell("Command not found", "This copy of plainview came without its command.".into());
    };
    // Where macOS runs a downloaded app from until it is moved.
    if command.starts_with("/Volumes") || command.components().any(|part| part.as_os_str() == "AppTranslocation") {
        return tell("Move plainview first", "Drag Plainview to your Applications folder and open it from there. Then the command can find it.".into());
    }
    if is_npm(&command) {
        return tell("This copy came with npm", "To get plainview in every terminal, run npm install -g plainview, or download the app from plainview.ola.dev.".into());
    }
    let [full, short] = states(&command);
    let needed = |state: &State| matches!(state, State::Missing | State::Outdated);
    let taken = match &short {
        State::Taken(path) => format!("The short name pv already belongs to another program, {}, which stays as it is.", path.display()),
        _ => String::new(),
    };
    let password = if cfg!(target_os = "macos") { " macOS may ask for your password." } else { "" };
    let names: &[&str] = match (needed(&full), needed(&short)) {
        (true, true) => {
            let (both, one) = ("Install with pv".to_owned(), "Only plainview".to_owned());
            let text = format!("Open files from the terminal with plainview, or pv for short.{password}");
            let buttons = MessageDialogButtons::YesNoCancelCustom(both.clone(), one.clone(), cancel());
            match say("Install the plainview command?", text, buttons) {
                MessageDialogResult::Custom(chosen) if chosen == both => &NAMES,
                MessageDialogResult::Custom(chosen) if chosen == one => &NAMES[..1],
                _ => return,
            }
        }
        (true, false) => {
            let text = format!("Open files from the terminal with plainview.{password} {taken}");
            let buttons = MessageDialogButtons::OkCancelCustom("Install".into(), cancel());
            match say("Install the plainview command?", text.trim().into(), buttons) {
                MessageDialogResult::Custom(chosen) if chosen == "Install" => &NAMES[..1],
                _ => return,
            }
        }
        (false, true) => {
            let text = format!("Then pv does the same as plainview in the terminal.{password}");
            let buttons = MessageDialogButtons::OkCancelCustom("Add".into(), cancel());
            match say("Add pv as a short name?", text, buttons) {
                MessageDialogResult::Custom(chosen) if chosen == "Add" => &NAMES[1..],
                _ => return,
            }
        }
        (false, false) if taken.is_empty() => {
            return tell("Already installed", "Use plainview or pv in the terminal.".into());
        }
        (false, false) => return tell("plainview is installed", taken),
    };
    let Some(folder) = target(&command) else {
        return tell("Could not install the command", "Your home folder is not known.".into());
    };
    match put(names, &command, &folder) {
        Ok(false) => {}
        Ok(true) => {
            let known = std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|f| f == folder));
            let later = if cfg!(target_os = "linux") && !known {
                format!(" It is in {}. If the terminal does not find it, log out and in again.", folder.display())
            } else {
                String::new()
            };
            tell("Installed", format!("Type {} in a terminal to look at the folder you are in.{later}", names[names.len() - 1]));
        }
        Err(message) => tell("Could not install the command", message),
    }
}

/// Returns false if the user changed their mind.
#[cfg(unix)]
fn put(names: &[&str], command: &Path, folder: &Path) -> Result<bool, String> {
    use std::process::Command;
    let script = install::script(names, command, folder)?;
    let run = |command: &mut Command| -> Result<(), String> {
        let output = command.output().map_err(|e| e.to_string())?;
        if output.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&output.stderr).trim().into()) }
    };
    let result = run(Command::new("/bin/sh").arg("-c").arg(&script));
    if result.is_ok() || !cfg!(target_os = "macos") {
        return result.map(|()| true);
    }
    // The folder usually belongs to the system.
    const ASK: &str = "do shell script (item 1 of argv) with prompt \
        \"plainview wants to install its command in /usr/local/bin.\" with administrator privileges";
    match run(Command::new("/usr/bin/osascript").args(["-e", "on run argv", "-e", ASK, "-e", "end run"]).arg(&script)) {
        // What AppleScript calls it when the user cancels.
        Err(message) if message.contains("(-128)") => Ok(false),
        result => result.map(|()| true),
    }
}

#[cfg(windows)]
fn put(names: &[&str], command: &Path, folder: &Path) -> Result<bool, String> {
    for name in names {
        // A copy, because making links takes special rights. The installer renews it.
        std::fs::copy(command, folder.join(format!("{name}.exe"))).map_err(|e| e.to_string())?;
    }
    Ok(true)
}
