//! The desktop app: one process, one window per open file or folder.

mod commands;
#[cfg(target_os = "macos")]
mod terminate;
mod watch;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use plainview_core::folder::Folder;
use plainview_core::protocol::Open;
use plainview_core::requests::{Requests, Status};
use plainview_core::server;
use plainview_core::session::Session;
use serde::Serialize;
use tauri::menu::{AboutMetadata, Menu, MenuBuilder, MenuItem, SubmenuBuilder};
use tauri::{
    AppHandle, DragDropEvent, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};
use tauri_plugin_dialog::DialogExt;

#[derive(Default)]
struct Window {
    folder: Option<Arc<Folder>>,
    watcher: Option<watch::Watcher>,
    file: File,
    open: Open,
    request: Option<String>,
    /// Whether the user changed a file they have since left.
    saved_earlier: bool,
    unsaved: bool,
    /// Whether the page has loaded and can answer events.
    ready: bool,
}

#[derive(Default)]
enum File {
    #[default]
    None,
    Text(Box<Session>),
    Image(PathBuf),
}

impl File {
    fn open(path: &Path) -> Result<Self, String> {
        if is_image(path) && path.is_file() {
            return Ok(File::Image(path.canonicalize().map_err(|e| e.to_string())?));
        }
        Session::open(path).map(|session| File::Text(Box::new(session)))
    }

    fn path(&self) -> Option<&Path> {
        match self {
            File::None => None,
            File::Text(session) => Some(session.path()),
            File::Image(path) => Some(path),
        }
    }

    fn session(&mut self) -> Option<&mut Session> {
        match self {
            File::Text(session) => Some(session),
            _ => None,
        }
    }
}

fn is_image(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        ["png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "ico"].contains(&e.to_ascii_lowercase().as_str())
    })
}

#[derive(Default)]
struct Plainview {
    windows: Mutex<HashMap<String, Window>>,
    requests: Arc<Requests>,
    next: AtomicUsize,
    /// A hidden window whose page has loaded, so that opening something is quick.
    spare: Mutex<Option<String>>,
    quitting: AtomicBool,
}

impl Plainview {
    fn windows(&self) -> MutexGuard<'_, HashMap<String, Window>> {
        self.windows.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn spare(&self) -> MutexGuard<'_, Option<String>> {
        self.spare.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn with<T>(&self, window: &WebviewWindow, work: impl FnOnce(&mut Window) -> T) -> Result<T, String> {
        self.windows().get_mut(window.label()).map(work).ok_or_else(|| "This window is closed".into())
    }

    /// Ends the window's request, if it has one that is still open.
    fn conclude(&self, window: &mut Window, cancelled: bool) {
        let Some(id) = window.request.take() else { return };
        let (changed, keys) = match window.file.session() {
            Some(session) if window.folder.is_none() => (session.changed(), session.changed_keys()),
            Some(session) => (session.changed(), None),
            None => (false, None),
        };
        let status = match (cancelled, changed || window.saved_earlier) {
            (true, _) => Status::Cancelled,
            (false, true) => Status::Saved,
            (false, false) => Status::Unchanged,
        };
        self.requests.finish(&id, status, keys);
    }
}

#[derive(Clone, Serialize)]
struct GoTo {
    line: Option<usize>,
    focus: Option<String>,
}

/// Drops control and text-direction characters, which could disguise what is shown.
fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| {
            *c == '\n'
                || !(c.is_control()
                    || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        })
        .collect()
}

fn open(app: &AppHandle, open: Open, request: Option<String>) -> Result<(), String> {
    let mut window = Window { request, ..Window::default() };
    if open.path.is_dir() {
        window.folder = Some(Arc::new(Folder::open(&open.path)?));
    } else {
        window.file = File::open(&open.path)?;
    }
    let path = window.folder.as_ref().map(|f| f.root()).or(window.file.path()).unwrap_or(&open.path).to_path_buf();
    if window.request.is_none() {
        let existing = app
            .state::<Plainview>()
            .windows()
            .iter()
            .find(|(_, w)| {
                w.ready
                    && w.request.is_none()
                    && w.folder.as_ref().map(|f| f.root()).or(w.file.path()) == Some(path.as_path())
            })
            .map(|(label, _)| label.clone());
        if let Some(existing) = existing.and_then(|label| app.get_webview_window(&label)) {
            let _ = existing.emit_to(existing.label(), "goto", GoTo { line: open.line, focus: open.focus });
            let _ = existing.unminimize();
            return existing.set_focus().map_err(|e| e.to_string());
        }
    }
    window.open = open;
    show(app, window, &path.file_name().unwrap_or(path.as_os_str()).to_string_lossy())
}

/// Opens an empty window that asks what to open, unless there is a window already.
fn welcome(app: &AppHandle) {
    if app.state::<Plainview>().windows().is_empty() {
        let _ = show(app, Window::default(), "Plainview");
    }
}

fn show(app: &AppHandle, window: Window, title: &str) -> Result<(), String> {
    let state = app.state::<Plainview>();
    let (width, height) = if window.folder.is_some() { (1120.0, 760.0) } else { (820.0, 620.0) };
    if let Some(folder) = window.folder.clone() {
        std::thread::spawn(move || folder.index());
    }
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    let spare = state.spare().take();
    let (label, page) = match spare.and_then(|label| Some((label.clone(), app.get_webview_window(&label)?))) {
        Some((label, page)) => (label, page),
        None => build(app)?,
    };
    let _ = page.set_title(&plain(title));
    #[cfg(not(feature = "e2e"))]
    let _ = page.set_size(tauri::LogicalSize::new(width, height)).and_then(|()| page.center());
    #[cfg(feature = "e2e")]
    let _ = (width, height);
    state.windows().insert(label.clone(), window);
    let _ = page.emit_to(&label, "begin", ());
    let shown = page.show().and_then(|()| page.set_focus());
    let app = app.clone();
    std::thread::spawn(move || {
        // Let the window that was asked for appear first.
        std::thread::sleep(Duration::from_millis(400));
        let state = app.state::<Plainview>();
        // Building needs the main thread, which may itself be waiting for this lock.
        if state.spare().is_some() {
            return;
        }
        let Ok((label, page)) = build(&app) else { return };
        let extra = state.spare().replace(label);
        if let Some(extra) = extra.and_then(|label| app.get_webview_window(&label)).filter(|e| e.label() != page.label()) {
            let _ = extra.destroy();
        }
    });
    shown.map_err(|e| format!("Cannot show the window: {e}"))
}

/// Makes a hidden window. Its page loads, and then waits for something to show.
fn build(app: &AppHandle) -> Result<(String, WebviewWindow), String> {
    let label = format!("window-{}", app.state::<Plainview>().next.fetch_add(1, Ordering::Relaxed));
    let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::default())
        .visible(false)
        .min_inner_size(420.0, 260.0)
        .on_navigation(|url| url.scheme() == "tauri" || (cfg!(debug_assertions) && url.host_str() == Some("localhost")));
    #[cfg(feature = "e2e")]
    let builder = match std::env::var("PLAINVIEW_E2E_SCRIPT").map(std::fs::read_to_string) {
        Ok(Ok(script)) => {
            // Side by side, because macOS does not draw windows that are covered.
            let slot: u32 = std::env::var("PLAINVIEW_E2E_SLOT").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
            builder
                .initialization_script(script)
                .inner_size(430.0, 360.0)
                .position(f64::from(slot % 4) * 435.0, 30.0 + f64::from(slot / 4) * 395.0)
        }
        _ => builder,
    };
    let window = builder.build().map_err(|e| format!("Cannot open a window: {e}"))?;
    Ok((label, window))
}

/// Opens paths chosen in the app or the system, showing what went wrong if needed.
fn open_all(app: &AppHandle, paths: Vec<PathBuf>) {
    let app = app.clone();
    std::thread::spawn(move || {
        for path in paths {
            if let Err(message) = open(&app, Open { path, ..Open::default() }, None) {
                app.dialog().message(message).title("Plainview").show(|_| {});
            }
        }
    });
}

fn choose(app: &AppHandle, folder: bool) {
    let handle = app.clone();
    let done = move |paths: Option<Vec<tauri_plugin_dialog::FilePath>>| {
        let paths = paths.into_iter().flatten().filter_map(|p| p.into_path().ok()).collect();
        open_all(&handle, paths);
    };
    if folder {
        app.dialog().file().pick_folders(done);
    } else {
        app.dialog().file().pick_files(done);
    }
}

struct Windows(AppHandle);

impl server::App for Windows {
    fn open(&self, request: Open, id: Option<String>) -> Result<(), String> {
        open(&self.0, request, id)
    }

    fn withdrawn(&self, id: &str) {
        let state = self.0.state::<Plainview>();
        let mut windows = state.windows();
        if let Some((label, window)) = windows.iter_mut().find(|(_, w)| w.request.as_deref() == Some(id)) {
            window.request = None;
            let _ = self.0.emit_to(label.as_str(), "withdrawn", ());
        }
    }
}

fn quit(app: &AppHandle) {
    let state = app.state::<Plainview>();
    let labels: Vec<String> = state.windows().keys().cloned().collect();
    if labels.is_empty() {
        return app.exit(0);
    }
    state.quitting.store(true, Ordering::Relaxed);
    for window in labels.iter().filter_map(|label| app.get_webview_window(label)) {
        let _ = window.close();
    }
}

fn window_closed(app: &AppHandle, label: &str) {
    let state = app.state::<Plainview>();
    let (closed, empty) = {
        let mut windows = state.windows();
        let mut closed = windows.remove(label);
        if let Some(window) = &mut closed {
            state.conclude(window, false);
        }
        (closed, windows.is_empty())
    };
    // Stopping a watcher can take a moment, so do not hold the lock meanwhile.
    drop(closed);
    if !empty {
        return;
    }
    if state.quitting.load(Ordering::Relaxed) {
        return app.exit(0);
    }
    // Stay running without a Dock icon, to answer `plainview status` and open quickly.
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let item = |id, text, keys| MenuItem::with_id(app, id, text, true, Some(keys));
    // The system's own Quit item would skip the unsaved-changes question.
    let quit = item("quit", "Quit Plainview", "CmdOrCtrl+Q")?;
    let open_file = item("open-file", "Open File…", "CmdOrCtrl+O")?;
    let open_folder = item("open-folder", "Open Folder…", "CmdOrCtrl+Shift+O")?;
    let main = SubmenuBuilder::new(app, "Plainview")
        .about(Some(AboutMetadata::default()))
        .separator()
        .hide()
        .hide_others()
        .separator()
        .item(&quit)
        .build()?;
    let file =
        SubmenuBuilder::new(app, "File").items(&[&open_file, &open_folder]).separator().close_window().build()?;
    let edit = SubmenuBuilder::new(app, "Edit").cut().copy().paste().select_all().build()?;
    let window = SubmenuBuilder::new(app, "Window").minimize().fullscreen().build()?;
    MenuBuilder::new(app).items(&[&main, &file, &edit, &window]).build()
}

fn main() {
    let server = match server::bind() {
        Ok(Some(server)) => server,
        Ok(None) => return,
        Err(e) => {
            eprintln!("plainview-app: cannot start: {e}");
            std::process::exit(1);
        }
    };
    // The command passes this when it starts the app, and then says what to open.
    let background = std::env::args().any(|arg| arg == "--background");
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Plainview::default())
        .menu(menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "quit" => quit(app),
            "open-file" => choose(app, false),
            "open-folder" => choose(app, true),
            _ => {}
        })
        .invoke_handler(commands::all())
        .on_window_event(|window, event| {
            let app = window.app_handle();
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    let ready = app.state::<Plainview>().windows().get(window.label()).is_some_and(|w| w.ready);
                    if ready {
                        api.prevent_close();
                        let _ = app.emit_to(window.label(), "close", ());
                    }
                }
                WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => open_all(app, paths.clone()),
                WindowEvent::Destroyed => window_closed(app, window.label()),
                _ => {}
            }
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            let requests = app.state::<Plainview>().requests.clone();
            std::thread::spawn(move || server.run(Arc::new(Windows(handle)), requests));
            let handle = app.handle().clone();
            std::thread::spawn(move || watch::open_files(handle));
            #[cfg(target_os = "macos")]
            terminate::protect(app.handle());
            if !background {
                // Files opened from the system arrive just after the app starts.
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(300));
                    welcome(&handle);
                });
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the app is configured correctly");
    app.run(|app, event| match event {
        // Without a code, this only means that the last window closed.
        RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
        #[cfg(target_os = "macos")]
        RunEvent::Opened { urls } => {
            open_all(app, urls.iter().filter_map(|url| url.to_file_path().ok()).collect());
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { has_visible_windows: false, .. } => welcome(app),
        RunEvent::Exit => {
            let state = app.state::<Plainview>();
            for window in state.windows().values_mut() {
                state.conclude(window, false);
            }
            // Give waiting commands a moment to receive their results.
            std::thread::sleep(Duration::from_millis(200));
        }
        _ => {}
    });
}
