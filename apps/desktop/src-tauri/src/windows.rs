//! What Windows expects of an app and Tauri does not offer.
//!
//! Logging off and shutting down ask each window whether that is fine, and Tauri
//! always says yes. A window with unsaved changes says no here, and Windows then
//! shows the reason and lets the user go back.

use tauri::WebviewWindow;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_NCDESTROY, WM_QUERYENDSESSION};
use windows_sys::w;

const ID: usize = 1;

unsafe extern "system" fn stay(
    window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize,
) -> LRESULT {
    if message == WM_QUERYENDSESSION {
        return 0;
    }
    // Safety: passes on what the system sent, and lets go of a window that is going away.
    unsafe {
        if message == WM_NCDESTROY {
            RemoveWindowSubclass(window, Some(stay), ID);
        }
        DefSubclassProc(window, message, wparam, lparam)
    }
}

/// Keeps the user logged in while the window has unsaved changes. Call on the main thread.
pub fn set_edited(window: &WebviewWindow, edited: bool) {
    let Ok(window) = window.hwnd() else { return };
    let window = window.0 as HWND;
    // Safety: standard calls on a window that is open, made on the thread that owns it.
    unsafe {
        if edited {
            ShutdownBlockReasonCreate(window, w!("You have unsaved changes"));
            SetWindowSubclass(window, Some(stay), ID, 0);
        } else {
            RemoveWindowSubclass(window, Some(stay), ID);
            ShutdownBlockReasonDestroy(window);
        }
    }
}

/// Asks the window what Windows asks before logging off.
#[cfg(feature = "e2e")]
pub fn may_log_out(window: &WebviewWindow) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;
    let Ok(window) = window.hwnd() else { return true };
    // Safety: a standard call on a window that is open.
    unsafe { SendMessageW(window.0 as HWND, WM_QUERYENDSESSION, 0, 0) != 0 }
}
