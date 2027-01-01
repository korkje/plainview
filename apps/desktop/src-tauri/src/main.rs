//! The desktop app: one process, one window per open file.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use plainview_core::protocol::Open;
use plainview_core::requests::{Requests, Status};
use plainview_core::server;
use plainview_core::session::{Document, SaveResult, Session};
use serde::Serialize;
use tauri::menu::{AboutMetadata, MenuBuilder, MenuItem, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

struct Window {
    session: Session,
    open: Open,
    request: Option<String>,
    /// Whether the page has loaded and can answer events.
    ready: bool,
}

#[derive(Default)]
struct Plainview {
    windows: Mutex<HashMap<String, Window>>,
    requests: Arc<Requests>,
    next: AtomicUsize,
    quitting: AtomicBool,
}

impl Plainview {
    fn windows(&self) -> MutexGuard<'_, HashMap<String, Window>> {
        self.windows.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn with<T>(&self, window: &WebviewWindow, work: impl FnOnce(&mut Window) -> T) -> Result<T, String> {
        self.windows().get_mut(window.label()).map(work).ok_or_else(|| "This file is closed".into())
    }

    /// Ends the window's request, if it has one that is still open.
    fn conclude(&self, window: &mut Window, cancelled: bool) {
        let Some(id) = window.request.take() else { return };
        let status = match (cancelled, window.session.changed()) {
            (true, _) => Status::Cancelled,
            (false, true) => Status::Saved,
            (false, false) => Status::Unchanged,
        };
        self.requests.finish(&id, status, window.session.changed_keys());
    }
}

#[derive(Serialize)]
struct Start {
    path: String,
    env: bool,
    document: Document,
    line: Option<usize>,
    focus: Option<String>,
    message: Option<String>,
    request: bool,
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

#[tauri::command]
fn start(window: WebviewWindow, state: State<Plainview>) -> Result<Start, String> {
    state.with(&window, |w| {
        w.ready = true;
        Start {
            path: plain(&w.session.path().to_string_lossy()).replace('\n', " "),
            env: w.session.is_env(),
            document: w.session.document(),
            line: w.open.line,
            focus: w.open.focus.clone(),
            message: w.open.message.as_deref().map(|m| plain(m).chars().take(500).collect()),
            request: w.request.is_some(),
        }
    })
}

#[tauri::command]
fn save(window: WebviewWindow, state: State<Plainview>, text: &str, overwrite: Option<&str>) -> Result<SaveResult, String> {
    state.with(&window, |w| w.session.save(text, overwrite))?
}

#[tauri::command]
fn accept(window: WebviewWindow, state: State<Plainview>, version: &str) -> Result<bool, String> {
    state.with(&window, |w| w.session.accept(version))
}

#[tauri::command]
fn finish(window: WebviewWindow, state: State<Plainview>, cancelled: bool) -> Result<(), String> {
    state.with(&window, |w| state.conclude(w, cancelled))?;
    window.destroy().map_err(|e| e.to_string())
}

#[tauri::command]
fn keep_open(state: State<Plainview>) {
    state.quitting.store(false, Ordering::Relaxed);
}

struct Windows(AppHandle);

impl server::App for Windows {
    fn open(&self, open: Open, request: Option<String>) -> Result<(), String> {
        let state = self.0.state::<Plainview>();
        let session = Session::open(&open.path)?;
        if request.is_none() {
            let existing = state
                .windows()
                .iter()
                .find(|(_, w)| w.ready && w.request.is_none() && w.session.path() == session.path())
                .map(|(label, _)| label.clone());
            if let Some(window) = existing.and_then(|label| self.0.get_webview_window(&label)) {
                let _ = window.emit_to(window.label(), "goto", GoTo { line: open.line, focus: open.focus });
                let _ = window.unminimize();
                return window.set_focus().map_err(|e| e.to_string());
            }
        }
        let label = format!("file-{}", state.next.fetch_add(1, Ordering::Relaxed));
        let title = session.path().file_name().map(|n| plain(&n.to_string_lossy())).unwrap_or_default();
        // The page asks for its file as soon as it loads, so this comes first.
        state.windows().insert(label.clone(), Window { session, open, request, ready: false });
        #[cfg(target_os = "macos")]
        let _ = self.0.set_activation_policy(tauri::ActivationPolicy::Regular);
        let builder = WebviewWindowBuilder::new(&self.0, &label, WebviewUrl::default())
            .title(title)
            .inner_size(820.0, 620.0)
            .min_inner_size(420.0, 260.0)
            .on_navigation(|url| {
                url.scheme() == "tauri" || (cfg!(debug_assertions) && url.host_str() == Some("localhost"))
            });
        #[cfg(feature = "e2e")]
        let builder = match std::env::var("PLAINVIEW_E2E_SCRIPT").map(std::fs::read_to_string) {
            Ok(Ok(script)) => builder.initialization_script(script),
            _ => builder,
        };
        match builder.build() {
            Ok(window) => {
                let _ = window.set_focus();
                Ok(())
            }
            Err(e) => {
                state.windows().remove(&label);
                Err(format!("Cannot open a window: {e}"))
            }
        }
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

fn watch(app: AppHandle) {
    loop {
        std::thread::sleep(Duration::from_millis(500));
        for (label, window) in app.state::<Plainview>().windows().iter_mut().filter(|(_, w)| w.ready) {
            if let Ok(Some(document)) = window.session.poll() {
                let _ = app.emit_to(label.as_str(), "disk", document);
            }
        }
    }
}

fn quit(app: &AppHandle) {
    let state = app.state::<Plainview>();
    let windows = app.webview_windows();
    if windows.is_empty() {
        return app.exit(0);
    }
    state.quitting.store(true, Ordering::Relaxed);
    for window in windows.values() {
        let _ = window.close();
    }
}

fn window_closed(app: &AppHandle, label: &str) {
    let state = app.state::<Plainview>();
    let empty = {
        let mut windows = state.windows();
        if let Some(mut window) = windows.remove(label) {
            state.conclude(&mut window, false);
        }
        windows.is_empty()
    };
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

fn menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    // The system's own Quit item would skip the unsaved-changes question.
    let quit = MenuItem::with_id(app, "quit", "Quit Plainview", true, Some("CmdOrCtrl+Q"))?;
    let main = SubmenuBuilder::new(app, "Plainview")
        .about(Some(AboutMetadata::default()))
        .separator()
        .hide()
        .hide_others()
        .separator()
        .item(&quit)
        .build()?;
    let file = SubmenuBuilder::new(app, "File").close_window().build()?;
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
    let app = tauri::Builder::default()
        .manage(Plainview::default())
        .menu(menu)
        .on_menu_event(|app, event| {
            if event.id() == "quit" {
                quit(app);
            }
        })
        .invoke_handler(tauri::generate_handler![start, save, accept, finish, keep_open])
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
                WindowEvent::Destroyed => window_closed(app, window.label()),
                _ => {}
            }
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let requests = app.state::<Plainview>().requests.clone();
            std::thread::spawn(move || server.run(Arc::new(Windows(handle)), requests));
            let handle = app.handle().clone();
            std::thread::spawn(move || watch(handle));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the app is configured correctly");
    app.run(|app, event| match event {
        // Without a code, this only means that the last window closed.
        RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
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
