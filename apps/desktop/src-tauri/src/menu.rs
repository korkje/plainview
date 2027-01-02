//! The menu: a menu bar on macOS, and behind a button elsewhere. It belongs to the
//! whole app, but most of its commands act on the window in front, so that
//! window's page says which ones it can do now.

use std::collections::HashMap;
use std::sync::Mutex;

use tauri::menu::{AboutMetadata, Menu, MenuBuilder, MenuItem, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow, Wry};

use crate::{Plainview, choose, quit};

/// What the page calls each command it can do. Those it cannot do are missing.
pub type Titles = HashMap<String, String>;

struct Command {
    item: MenuItem<Wry>,
    /// What it says now, or `None` while it is disabled.
    shown: Option<String>,
}

#[derive(Default)]
pub struct Commands {
    items: Mutex<HashMap<&'static str, Command>>,
    /// The label of the window in front.
    front: Mutex<String>,
    /// Shown by `show_menu`. Empty on macOS.
    popup: Mutex<Option<Menu<Wry>>>,
}

/// Call once, when the app starts.
pub fn set(app: &AppHandle) -> tauri::Result<()> {
    let menu = build(app)?;
    if cfg!(target_os = "macos") {
        app.set_menu(menu)?;
    } else {
        *lock(&app.state::<Commands>().popup) = Some(menu);
    }
    Ok(())
}

/// Opens the menu at the pointer.
#[tauri::command]
pub fn show_menu(window: WebviewWindow, commands: State<Commands>) -> Result<(), String> {
    let menu = lock(&commands.popup).clone();
    menu.map_or(Ok(()), |menu| window.popup_menu(&menu)).map_err(|e| e.to_string())
}

fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let mut commands = HashMap::new();
    let mut command = |id: &'static str, title: &str, keys: Option<&str>| -> tauri::Result<MenuItem<Wry>> {
        let item = MenuItem::with_id(app, id, title, false, keys)?;
        commands.insert(id, Command { item: item.clone(), shown: None });
        Ok(item)
    };
    let item = |id, title, keys| MenuItem::with_id(app, id, title, true, keys);

    // The system's own Quit item would skip the unsaved-changes question.
    let quit = item("quit", "Quit Plainview", Some("CmdOrCtrl+Q"))?;
    // Elsewhere the command is there already, and only the short one is missing.
    let title = if cfg!(target_os = "macos") { "Install Command…" } else { "Add Short Command…" };
    let install = item("install-command", title, None)?;
    let updates = item("check-updates", "Check for Updates…", None)?;
    let daily = crate::updates::menu_item(app)?;
    #[cfg(target_os = "macos")]
    let main = SubmenuBuilder::new(app, "Plainview")
        .about(Some(AboutMetadata::default()))
        .item(&updates)
        .item(&daily)
        .separator()
        .item(&install)
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .item(&quit)
        .build()?;
    let file = SubmenuBuilder::new(app, "File")
        .item(&item("open-file", "Open File…", Some("CmdOrCtrl+O"))?)
        .item(&item("open-folder", "Open Folder…", Some("CmdOrCtrl+Shift+O"))?)
        .separator()
        .close_window()
        .item(&command("save", "Save", Some("CmdOrCtrl+S"))?)
        .separator()
        .item(&command("finish", "Finish Request", Some("CmdOrCtrl+Enter"))?)
        .item(&command("cancel", "Cancel Request", None)?)
        .build()?;
    let find = SubmenuBuilder::new(app, "Find")
        .item(&command("find", "Find…", Some("CmdOrCtrl+F"))?)
        .item(&command("findNext", "Find Next", Some("CmdOrCtrl+G"))?)
        .item(&command("findPrevious", "Find Previous", Some("CmdOrCtrl+Shift+G"))?)
        .build()?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .item(&command("undo", "Undo", Some("CmdOrCtrl+Z"))?)
        .item(&command("redo", "Redo", Some("CmdOrCtrl+Shift+Z"))?)
        .separator()
        .cut()
        .copy()
        .item(&command("copyReference", "Copy Reference", Some("CmdOrCtrl+Shift+C"))?)
        .paste()
        .select_all()
        .separator()
        .item(&find)
        .separator()
        .item(&command("edit", "Edit File", None)?)
        .build()?;
    let view = SubmenuBuilder::new(app, "View")
        .item(&command("sidebar", "Hide Sidebar", Some(if cfg!(target_os = "macos") { "Ctrl+Cmd+S" } else { "Ctrl+B" }))?)
        .separator()
        .item(&command("changes", "Show Changes", None)?)
        .item(&command("preview", "Show Preview", None)?)
        .item(&command("values", "Show Values", None)?)
        .item(&command("wrap", "Wrap Lines", None)?)
        .separator()
        .item(&command("actualSize", "Actual Size", Some("CmdOrCtrl+0"))?)
        .item(&command("zoomIn", "Zoom In", Some("CmdOrCtrl+="))?)
        .item(&command("zoomOut", "Zoom Out", Some("CmdOrCtrl+-"))?)
        .separator()
        .fullscreen()
        .build()?;
    let go = SubmenuBuilder::new(app, "Go")
        .item(&command("back", "Back", Some(if cfg!(target_os = "macos") { "Cmd+[" } else { "Alt+Left" }))?)
        .item(&command("forward", "Forward", Some(if cfg!(target_os = "macos") { "Cmd+]" } else { "Alt+Right" }))?)
        .separator()
        .item(&command("findFile", "Find File…", Some("CmdOrCtrl+P"))?)
        .item(&command("searchFolder", "Search in Folder…", Some("CmdOrCtrl+Shift+F"))?)
        .build()?;
    let help = SubmenuBuilder::new(app, "Help").item(&item("help", "Plainview Help", None::<&str>)?);
    *lock(&app.state::<Commands>().items) = commands;
    #[cfg(target_os = "macos")]
    {
        let window =
            SubmenuBuilder::new(app, "Window").minimize().maximize().separator().bring_all_to_front().build()?;
        let help = help.build()?;
        // The system adds the list of windows, and a search for commands.
        window.set_as_windows_menu_for_nsapp()?;
        help.set_as_help_menu_for_nsapp()?;
        MenuBuilder::new(app).items(&[&main, &file, &edit, &view, &go, &window, &help]).build()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let help = help.item(&install).separator().item(&updates).item(&daily).separator().about(Some(AboutMetadata::default())).build()?;
        MenuBuilder::new(app).items(&[&file, &edit, &view, &go, &help]).separator().item(&quit).build()
    }
}

pub fn chosen(app: &AppHandle, id: &str) {
    match id {
        "quit" => quit(app),
        "open-file" => choose(app, false),
        "open-folder" => choose(app, true),
        "install-command" => {
            let app = app.clone();
            std::thread::spawn(move || crate::terminal::install_command(app));
        }
        "check-updates" => {
            let app = app.clone();
            std::thread::spawn(move || crate::updates::look_and_tell(&app));
        }
        "daily-updates" => crate::updates::toggle_daily(app),
        "help" => drop(crate::commands::open_link("https://plainview.ola.dev/getting-started/".into())),
        _ => {
            let front = lock(&app.state::<Commands>().front).clone();
            let _ = app.emit_to(&front, "command", id);
        }
    }
}

/// Call when a window comes to the front.
pub fn focused(app: &AppHandle, label: &str) {
    *lock(&app.state::<Commands>().front) = label.into();
    update(app);
}

pub fn front(app: &AppHandle) -> Option<WebviewWindow> {
    let label = lock(&app.state::<Commands>().front).clone();
    app.get_webview_window(&label)
}

/// Makes the menu match the window in front, if there is one. Always on the main
/// thread, one at a time, so that an older state cannot win.
pub fn update(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let commands = handle.state::<Commands>();
        let front = lock(&commands.front).clone();
        let titles = handle.state::<Plainview>().windows().get(&front).map(|w| w.menu.clone()).unwrap_or_default();
        for (id, command) in lock(&commands.items).iter_mut() {
            let title = titles.get(*id).cloned();
            if command.shown == title {
                continue;
            }
            if let Some(title) = &title {
                let _ = command.item.set_text(title);
            }
            let _ = command.item.set_enabled(title.is_some());
            command.shown = title;
        }
    });
}

#[tauri::command(async)]
pub fn set_menu(app: AppHandle, window: WebviewWindow, state: State<Plainview>, titles: Titles) -> Result<(), String> {
    state.with(&window, |w| w.menu = titles)?;
    update(&app);
    Ok(())
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
