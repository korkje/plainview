//! What the page can ask for. Each command works on the calling window's own
//! folder and file. All but the shortest run off the main thread.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use plainview_core::folder::{Change, Entry, Folder, Matches};
use plainview_core::platform;
use plainview_core::session::{Document, SaveResult};
use serde::Serialize;
use tauri::ipc::{Invoke, Response};
use tauri::{AppHandle, State, WebviewWindow};

use crate::{File, Plainview, Window, plain, watch};

type Result<T> = std::result::Result<T, String>;

pub fn all() -> impl Fn(Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        start, ready, open_file, image, save, accept, finish, keep_open, choose, list, index, find, search, changes,
        committed, open_link,
        set_unsaved, crate::menu::set_menu, crate::menu::show_menu, crate::terminal::command_missing,
        crate::terminal::install_command, crate::updates::newer_version, crate::updates::update, maximize_button, terminate, press, may_log_out, hand_over, sheet, click_maximize, note, window_buttons
    ]
}

#[derive(Serialize)]
struct Start {
    folder: Option<String>,
    file: Option<FileView>,
    line: Option<usize>,
    focus: Option<String>,
    message: Option<String>,
    request: bool,
}

#[derive(Serialize)]
struct FileView {
    path: String,
    env: bool,
    /// `None` for an image, which the page then asks for.
    document: Option<Document>,
}

fn shown(path: &std::path::Path) -> String {
    // Visible, because a name that looks like another is worse than an ugly one.
    platform::slashed(path).chars().map(|c| if c == '\n' || plain(c.encode_utf8(&mut [0; 4])).is_empty() { '\u{fffd}' } else { c }).collect()
}

impl File {
    fn view(&self) -> Option<FileView> {
        let path = shown(self.path()?);
        Some(match self {
            File::Text(session) => FileView { path, env: session.is_env(), document: Some(session.document()) },
            _ => FileView { path, env: false, document: None },
        })
    }
}

fn folder(window: &WebviewWindow, state: &Plainview) -> Result<Arc<Folder>> {
    state.with(window, |w| w.folder.clone())?.ok_or_else(|| "No folder is open".into())
}

fn session<T>(
    window: &WebviewWindow,
    state: &Plainview,
    work: impl FnOnce(&mut plainview_core::session::Session) -> T,
) -> Result<T> {
    state.with(window, |w| w.file.session().map(work))?.ok_or_else(|| "No text file is open".into())
}

/// Returns `None` while the window is a spare one.
#[tauri::command]
fn start(app: AppHandle, window: WebviewWindow, state: State<Plainview>) -> Option<Start> {
    let mut windows = state.windows();
    windows.get_mut(window.label()).map(|w| {
        if let (Some(folder), None) = (&w.folder, &w.watcher) {
            w.watcher = watch::Watcher::start(app, window.label().into(), folder.clone());
        }
        Start {
            folder: w.folder.as_ref().map(|f| shown(f.root())),
            file: w.file.view(),
            line: w.open.line,
            focus: w.open.focus.clone(),
            message: w.open.message.as_deref().map(|m| plain(m).chars().take(500).collect()),
            request: w.request.is_some(),
        }
    })
}

/// The page now answers events. Returns whether the request was withdrawn before
/// it could.
#[tauri::command]
fn ready(app: AppHandle, window: WebviewWindow, state: State<Plainview>) -> Result<bool> {
    crate::prepare(&app);
    state.with(&window, |w| {
        w.ready = true;
        w.withdrawn
    })
}

#[tauri::command(async)]
fn open_file(window: WebviewWindow, state: State<Plainview>, path: String) -> Result<FileView> {
    let file = File::open(&folder(&window, &state)?.resolve(&path)?)?;
    let view = file.view().ok_or("No file is open")?;
    state.with(&window, |w: &mut Window| {
        w.saved_earlier |= w.file.session().is_some_and(|s| s.changed());
        w.file = file;
    })?;
    Ok(view)
}

#[tauri::command(async)]
fn image(window: WebviewWindow, state: State<Plainview>) -> Result<Response> {
    let path = state.with(&window, |w| match &w.file {
        File::Image(path) => Some(path.clone()),
        _ => None,
    })?;
    let bytes = plainview_core::file::read(&path.ok_or("No image is open")?).map_err(|e| e.to_string())?;
    Ok(Response::new(bytes.ok_or("The image was deleted")?))
}

#[tauri::command(async)]
fn save(window: WebviewWindow, state: State<Plainview>, text: String, overwrite: Option<String>) -> Result<SaveResult> {
    session(&window, &state, |s| s.save(&text, overwrite.as_deref()))?
}

#[tauri::command(async)]
fn accept(window: WebviewWindow, state: State<Plainview>, version: String) -> Result<bool> {
    session(&window, &state, |s| s.accept(&version))
}

#[tauri::command]
fn finish(window: WebviewWindow, state: State<Plainview>, cancelled: bool) -> Result<()> {
    state.with(&window, |w| state.conclude(w, cancelled))?;
    window.destroy().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_unsaved(window: WebviewWindow, state: State<Plainview>, unsaved: bool) -> Result<()> {
    #[cfg(target_os = "linux")]
    crate::linux::set_edited(&window, unsaved);
    #[cfg(target_os = "macos")]
    crate::macos::set_edited(&window, unsaved);
    #[cfg(windows)]
    crate::windows::set_edited(&window, unsaved);
    state.with(&window, |w| w.unsaved = unsaved)
}

/// Lets a test quit, on macOS as the Dock does.
#[tauri::command]
fn terminate(app: AppHandle) {
    #[cfg(all(feature = "e2e", target_os = "macos"))]
    crate::macos::terminate();
    // Elsewhere there is only the app's own way to quit.
    #[cfg(all(feature = "e2e", not(target_os = "macos")))]
    crate::quit(&app);
    let _ = app;
}

/// Lets a test press a key with ⌘ held, as the system reports it.
#[tauri::command]
fn press(window: WebviewWindow, key: String) {
    #[cfg(all(feature = "e2e", target_os = "macos"))]
    crate::macos::press(&window, &key);
    let _ = (window, key);
}

/// Lets a test tell what it is doing, in case it hangs.
#[tauri::command(async)]
fn note(text: String) {
    #[cfg(feature = "e2e")]
    if let Ok(folder) = plainview_core::protocol::runtime_dir() {
        use std::io::Write;
        let file = std::fs::OpenOptions::new().create(true).append(true).open(folder.join("notes.txt"));
        let _ = file.and_then(|mut file| writeln!(file, "{text}"));
    }
    let _ = text;
}

/// Lets a test drop files on the window, or open them from the Finder.
#[tauri::command]
fn hand_over(window: WebviewWindow, paths: Vec<std::path::PathBuf>, drop: bool) {
    #[cfg(feature = "e2e")]
    if drop {
        let event = tauri::DragDropEvent::Drop { paths, position: Default::default() };
        crate::window_event(&window.as_ref().window(), &tauri::WindowEvent::DragDrop(event));
    } else {
        #[cfg(target_os = "macos")]
        crate::macos::open_urls(&paths);
    }
    #[cfg(not(feature = "e2e"))]
    let _ = (window, paths, drop);
}

/// Lets a test read the system's dialog on this window, and press one of its buttons.
#[tauri::command]
fn sheet(window: WebviewWindow, press: Option<String>) -> Vec<String> {
    #[cfg(all(feature = "e2e", target_os = "macos"))]
    return crate::macos::sheet(&window, press.as_deref());
    #[cfg(not(all(feature = "e2e", target_os = "macos")))]
    {
        let _ = (window, press);
        Vec::new()
    }
}

/// Lets a test click the maximize button as Windows does.
#[tauri::command]
fn click_maximize(window: WebviewWindow) -> bool {
    #[cfg(all(feature = "e2e", windows))]
    return crate::maximize::click(&window);
    #[cfg(not(all(feature = "e2e", windows)))]
    {
        let _ = window;
        false
    }
}

/// Lets a test ask what Windows does before logging off.
#[tauri::command]
fn may_log_out(window: WebviewWindow) -> bool {
    #[cfg(all(feature = "e2e", windows))]
    return crate::windows::may_log_out(&window);
    #[cfg(not(all(feature = "e2e", windows)))]
    {
        let _ = window;
        true
    }
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
#[allow(dead_code, reason = "each system uses one of them")]
enum Buttons {
    /// The system draws them over the page. See `macos::window_buttons`.
    Over(f64, f64),
    /// The page draws them: those on the left, a colon, and those on the right.
    Draw(String),
}

#[tauri::command]
fn window_buttons(window: WebviewWindow) -> Option<Buttons> {
    #[cfg(target_os = "macos")]
    return crate::macos::window_buttons(&window).map(|(middle, end)| Buttons::Over(middle, end));
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        #[cfg(target_os = "linux")]
        let layout = crate::linux::button_layout();
        #[cfg(not(target_os = "linux"))]
        let layout = ":minimize,maximize,close".into();
        Some(Buttons::Draw(layout))
    }
}

#[tauri::command]
fn maximize_button(window: WebviewWindow, place: Option<[i32; 4]>) -> Result<()> {
    #[cfg(windows)]
    return crate::maximize::place(&window, place);
    #[cfg(not(windows))]
    {
        let _ = (window, place);
        Ok(())
    }
}

#[tauri::command]
fn keep_open(app: AppHandle, state: State<Plainview>) {
    state.quitting.store(false, Ordering::Relaxed);
    crate::updates::stay(&app);
}

#[tauri::command]
fn choose(app: AppHandle, folder: bool) {
    crate::choose(&app, folder);
}

#[tauri::command(async)]
fn list(window: WebviewWindow, state: State<Plainview>, path: String) -> Result<Vec<Entry>> {
    let folder = folder(&window, &state)?;
    #[cfg(not(any(target_os = "macos", windows)))]
    state.with(&window, |w| {
        if let (Some(watcher), Ok(path)) = (&mut w.watcher, folder.resolve(&path)) {
            watcher.add(&path);
        }
    })?;
    folder.list(&path)
}

#[tauri::command(async)]
fn index(window: WebviewWindow, state: State<Plainview>) -> Result<()> {
    folder(&window, &state)?.index();
    Ok(())
}

#[tauri::command(async)]
fn find(window: WebviewWindow, state: State<Plainview>, query: String) -> Result<Vec<String>> {
    Ok(folder(&window, &state)?.find(&query))
}

#[tauri::command(async)]
fn search(window: WebviewWindow, state: State<Plainview>, query: String, number: u64) -> Result<Option<Matches>> {
    folder(&window, &state)?.search(&query, number)
}

#[tauri::command(async)]
fn changes(window: WebviewWindow, state: State<Plainview>) -> Result<Option<Vec<Change>>> {
    Ok(folder(&window, &state)?.changes())
}

#[tauri::command(async)]
fn committed(window: WebviewWindow, state: State<Plainview>, path: String) -> Result<Option<String>> {
    Ok(folder(&window, &state)?.committed(&path))
}

/// Opens a web page in the browser.
#[tauri::command(async)]
pub fn open_link(url: String) -> Result<()> {
    let url = tauri::Url::parse(&url).map_err(|e| e.to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Only web links can be opened".into());
    }
    let status = platform::browser().arg(url.as_str()).status().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err("The link could not be opened".into()) }
}
