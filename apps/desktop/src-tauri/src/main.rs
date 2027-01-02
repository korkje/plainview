//! The desktop app: one process, one window per open file or folder.

// Keeps Windows from opening a console beside the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod menu;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod maximize;
mod terminal;
mod updates;
mod watch;
#[cfg(windows)]
mod windows;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use plainview_core::env::is_env_file;
use plainview_core::folder::Folder;
use plainview_core::protocol::{self, Command, Open, Updater};
use plainview_core::requests::{Requests, Status};
use plainview_core::session::Session;
use plainview_core::{platform, server};
use serde::Serialize;
use tauri::{
    AppHandle, DragDropEvent, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};
use tauri_plugin_dialog::{DialogExt, MessageDialogBuilder};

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
    /// What the menu bar offers while this window is in front.
    menu: menu::Titles,
    /// Whether the request was cancelled from the command line.
    withdrawn: bool,
    /// Whether the page can answer events.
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
            let real = platform::canonical(path).map_err(|e| e.to_string())?;
            // Something like `.env.png` may well hold secrets.
            if !is_env_file(path) && !is_env_file(&real) {
                return Ok(File::Image(real));
            }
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
            #[cfg(all(feature = "e2e", target_os = "macos"))]
            if macos::is_quiet() {
                return Ok(());
            }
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
        let _ = show(app, Window::default(), "plainview");
    }
}

fn show(app: &AppHandle, window: Window, title: &str) -> Result<(), String> {
    let state = app.state::<Plainview>();
    let (width, height) = if window.folder.is_some() { (1120.0, 760.0) } else { (820.0, 620.0) };
    if let Some(folder) = window.folder.clone() {
        std::thread::spawn(move || folder.index());
    }
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(macos::policy(tauri::ActivationPolicy::Regular));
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
    {
        let mut windows = state.windows();
        // From then on nothing would keep the app running for this window.
        if server::stopped() {
            return Err("plainview is closing".into());
        }
        windows.insert(label.clone(), window);
    }
    let _ = page.emit_to(&label, "begin", ());
    #[cfg(all(feature = "e2e", target_os = "macos"))]
    if macos::is_quiet() {
        let shown = page.clone();
        return page.run_on_main_thread(move || macos::show_quietly(&shown)).map_err(|e| e.to_string());
    }
    page.show().and_then(|()| page.set_focus()).map_err(|e| format!("Cannot show the window: {e}"))
}

/// Makes the next spare window. Call once a page has loaded: on Windows the first
/// one can take long, and the app would be stuck until then.
fn prepare(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        // Let the window that was asked for appear first.
        std::thread::sleep(Duration::from_millis(200));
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
}

/// Makes a hidden window. Its page loads, and then waits for something to show.
fn build(app: &AppHandle) -> Result<(String, WebviewWindow), String> {
    let label = format!("window-{}", app.state::<Plainview>().next.fetch_add(1, Ordering::Relaxed));
    let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::default())
        .visible(false)
        .min_inner_size(420.0, 260.0)
        .on_navigation(|url| {
            // Windows has no custom schemes, so the page is at tauri.localhost there.
            url.scheme() == "tauri"
                || url.host_str() == Some("tauri.localhost")
                || (cfg!(debug_assertions) && url.host_str() == Some("localhost"))
        });
    // The page draws the title bar: behind the system's own buttons on macOS, and with buttons elsewhere.
    #[cfg(target_os = "macos")]
    let builder = builder.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.decorations(false);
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
                say(&app, "Could not open that", message).show(|_| {});
            }
        }
    });
}

/// A message on the window in front. Without a window, macOS would show it as if it
/// came from the system.
fn say(app: &AppHandle, title: &str, message: impl Into<String>) -> MessageDialogBuilder<tauri::Wry> {
    let dialog = app.dialog().message(message).title(title);
    match menu::front(app) {
        Some(window) => dialog.parent(&window),
        None => dialog,
    }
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

    fn launched(&self, paths: Vec<PathBuf>) {
        if !paths.is_empty() {
            return open_all(&self.0, paths);
        }
        let window = self.0.state::<Plainview>().windows().keys().next().cloned();
        match window.and_then(|label| self.0.get_webview_window(&label)) {
            Some(window) => {
                let _ = window.unminimize().and_then(|()| window.set_focus());
            }
            None => welcome(&self.0),
        }
    }

    fn update(&self) -> Result<(Option<String>, Updater), String> {
        updates::update_for_command(&self.0)
    }

    fn quit(&self, restart: bool) -> Result<(), String> {
        updates::quit_for_command(&self.0, restart)
    }

    fn withdrawn(&self, id: &str) {
        let state = self.0.state::<Plainview>();
        let mut windows = state.windows();
        if let Some((label, window)) = windows.iter_mut().find(|(_, w)| w.request.as_deref() == Some(id)) {
            state.conclude(window, true);
            window.withdrawn = true;
            let _ = self.0.emit_to(label.as_str(), "withdrawn", ());
        }
    }
}

fn quit(app: &AppHandle) {
    let state = app.state::<Plainview>();
    let labels: Vec<String> = state.windows().keys().cloned().collect();
    if labels.is_empty() {
        return updates::finish(app);
    }
    state.quitting.store(true, Ordering::Relaxed);
    for window in labels.iter().filter_map(|label| app.get_webview_window(label)) {
        let _ = window.close();
    }
}

// The last `return` is needed where macOS code follows it.
#[cfg_attr(not(target_os = "macos"), allow(clippy::needless_return))]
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
        return updates::finish(app);
    }
    // Stay running without a Dock icon, to answer `plainview status` and open quickly.
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(macos::policy(tauri::ActivationPolicy::Accessory));
}

fn window_event(window: &tauri::Window, event: &WindowEvent) {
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
        WindowEvent::Focused(true) => menu::focused(app, window.label()),
        WindowEvent::Destroyed => {
            window_closed(app, window.label());
            menu::update(app);
        }
        _ => {}
    }
}

/// The files this launch was asked to open. macOS sends them as events instead.
fn arguments() -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        return Vec::new();
    }
    let paths = std::env::args_os().skip(1).filter(|arg| arg != "--background");
    paths.filter_map(|path| std::path::absolute(path).ok()).collect()
}

fn main() {
    // The command passes this when it starts the app, and then says what to open.
    let background = std::env::args_os().any(|arg| arg == "--background");
    let paths = arguments();
    let server = match server::bind() {
        Ok(Some(server)) => server,
        Ok(None) => {
            // macOS hands a second launch to the running app by itself.
            if !background && !cfg!(target_os = "macos") {
                let launch = Command::Launch { paths };
                if let Ok(stream) = protocol::connect() {
                    let _ = protocol::send(stream, &launch);
                }
            }
            return;
        }
        Err(e) => {
            eprintln!("plainview-app: cannot start: {e}");
            std::process::exit(1);
        }
    };
    // Lets the tests stop the app that they started.
    #[cfg(feature = "e2e")]
    if let Ok(folder) = protocol::runtime_dir() {
        let _ = std::fs::write(folder.join("app.pid"), std::process::id().to_string());
    }
    #[cfg_attr(not(all(feature = "e2e", target_os = "macos")), expect(unused_mut))]
    let mut app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Plainview::default())
        .manage(menu::Commands::default())
        .manage(updates::Updates::default())
        .on_menu_event(|app, event| menu::chosen(app, event.id().as_ref()))
        .invoke_handler(commands::all())
        .on_window_event(window_event)
        .setup(move |app| {
            menu::set(app.handle())?;
            let handle = app.handle().clone();
            let requests = app.state::<Plainview>().requests.clone();
            std::thread::spawn(move || server.run(Arc::new(Windows(handle)), requests));
            let handle = app.handle().clone();
            std::thread::spawn(move || watch::open_files(handle));
            #[cfg(target_os = "macos")]
            macos::protect(app.handle());
            updates::start(app.handle());
            updates::show_daily(app.handle());
            if let Some(reopen) = updates::reopen(app.handle()) {
                open_all(app.handle(), reopen.paths);
                if let Some(problem) = reopen.problem {
                    say(app.handle(), "Could not update plainview", problem).show(|_| {});
                }
            } else if !paths.is_empty() {
                open_all(app.handle(), paths);
            } else if !background {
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
    // Before it starts, which would bring it to the front.
    #[cfg(all(feature = "e2e", target_os = "macos"))]
    if macos::is_quiet() {
        app.set_activation_policy(tauri::ActivationPolicy::Prohibited);
    }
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
            server::stop();
            let state = app.state::<Plainview>();
            for window in state.windows().values_mut() {
                state.conclude(window, false);
            }
            state.requests.farewell();
        }
        _ => {}
    });
}
