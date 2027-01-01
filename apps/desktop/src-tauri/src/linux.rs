//! What Linux desktops expect of an app and Tauri does not offer.

use std::cell::RefCell;
use std::collections::HashMap;

use gtk::prelude::*;
use tauri::WebviewWindow;

thread_local! {
    /// What keeps the user logged in, by window.
    static KEPT: RefCell<HashMap<String, u32>> = RefCell::default();
}

/// Keeps the user logged in while the window has unsaved changes, on desktops that
/// let apps ask for it. Call on the main thread.
pub fn set_edited(window: &WebviewWindow, edited: bool) {
    let Ok(page) = window.gtk_window() else { return };
    let Some(app) = page.application() else { return };
    KEPT.with_borrow_mut(|kept| {
        if let Some(cookie) = kept.remove(window.label()) {
            app.uninhibit(cookie);
        }
        if edited {
            let logout = gtk::ApplicationInhibitFlags::LOGOUT;
            let cookie = app.inhibit(Some(&page), logout, Some("You have unsaved changes"));
            // Zero means that the desktop has no such thing.
            if cookie != 0 {
                kept.insert(window.label().into(), cookie);
            }
        }
    });
}

/// Which buttons the user wants on windows, and on which side: `close:minimize,maximize`.
pub fn button_layout() -> String {
    let chosen = gtk::Settings::default().and_then(|settings| settings.gtk_decoration_layout());
    chosen.map_or_else(|| ":minimize,maximize,close".into(), Into::into)
}
