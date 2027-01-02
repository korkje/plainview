//! What macOS expects of an app and Tauri does not offer.
//!
//! Quitting from the Dock, logging out and shutting down all end the app without
//! asking its windows. macOS asks the app's delegate first, but Tauri's delegate
//! has no answer, so this adds one that protects unsaved changes.

use std::ffi::CStr;
use std::sync::OnceLock;

use objc2::encode::{Encode, Encoding};
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{class, ffi, msg_send, sel};
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::{Plainview, quit};

static APP: OnceLock<AppHandle> = OnceLock::new();

const CANCEL: usize = 0;
const NOW: usize = 1;

extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: *mut AnyObject) -> usize {
    let Some(app) = APP.get() else { return NOW };
    if !app.state::<Plainview>().windows().values().any(|w| w.unsaved) {
        return NOW;
    }
    quit(app);
    CANCEL
}

/// Call on the main thread, once the app has started.
pub fn protect(app: &AppHandle) {
    if APP.set(app.clone()).is_err() {
        return;
    }
    // NSUInteger (self, selector, NSApplication *)
    const TYPES: &CStr = c"Q@:@";
    // Safety: the class is alive, and the function has the signature that TYPES
    // describes and that AppKit expects. If the class already has the method,
    // nothing is added.
    unsafe {
        let shared: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let delegate: *mut AnyObject = msg_send![shared, delegate];
        let Some(delegate) = delegate.as_ref() else { return };
        let class: *const AnyClass = delegate.class();
        let method = should_terminate as extern "C-unwind" fn(&'static AnyObject, Sel, *mut AnyObject) -> usize;
        let method = std::mem::transmute::<extern "C-unwind" fn(&'static AnyObject, Sel, *mut AnyObject) -> usize, Imp>(method);
        ffi::class_addMethod(class.cast_mut(), sel!(applicationShouldTerminate:), method, TYPES.as_ptr());
        // AppKit looks up what a delegate can do when it is set, so set it again.
        let _: () = msg_send![shared, setDelegate: std::ptr::null_mut::<AnyObject>()];
        let _: () = msg_send![shared, setDelegate: delegate];
    }
}

/// Puts the system's dot for unsaved changes in the close button. Call on the main thread.
pub fn set_edited(window: &WebviewWindow, edited: bool) {
    let Ok(window) = window.ns_window() else { return };
    // Safety: a standard call on a window that is open, made on the main thread.
    unsafe {
        let _: () = msg_send![window.cast::<AnyObject>(), setDocumentEdited: edited];
    }
}

/// How the app appears in the Dock: as asked, except in quiet tests.
pub fn policy(wanted: tauri::ActivationPolicy) -> tauri::ActivationPolicy {
    #[cfg(feature = "e2e")]
    if is_quiet() {
        return tauri::ActivationPolicy::Prohibited;
    }
    wanted
}

/// Whether the tests must leave whoever uses this computer alone.
#[cfg(feature = "e2e")]
pub fn is_quiet() -> bool {
    std::env::var_os("PLAINVIEW_E2E_QUIET").is_some()
}

/// Shows a window that nobody sees or clicks. It is above the others, because macOS
/// does not draw windows that are covered. Call on the main thread.
#[cfg(feature = "e2e")]
pub fn show_quietly(window: &WebviewWindow) {
    const ABOVE: isize = 25;
    let Ok(window) = window.ns_window() else { return };
    let window = window.cast::<AnyObject>();
    // Safety: standard calls on a window that is open, made on the main thread.
    unsafe {
        let _: () = msg_send![window, setAlphaValue: 0.01f64];
        let _: () = msg_send![window, setIgnoresMouseEvents: true];
        let _: () = msg_send![window, setLevel: ABOVE];
        let _: () = msg_send![window, orderFrontRegardless];
    }
}

/// Does what quitting from the Dock does.
#[cfg(feature = "e2e")]
pub fn terminate() {
    // Safety: a standard call, made on the main thread.
    unsafe {
        let shared: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        // Later, from the run loop, which is where the system's request arrives.
        let _: () = msg_send![
            shared,
            performSelector: sel!(terminate:),
            withObject: std::ptr::null_mut::<AnyObject>(),
            afterDelay: 0.05f64
        ];
    }
}

/// The texts and buttons of the dialog on this window. Clicks the one called `press`.
#[cfg(feature = "e2e")]
pub fn sheet(window: &WebviewWindow, press: Option<&str>) -> Vec<String> {
    unsafe fn walk(view: *mut AnyObject, press: Option<&str>, found: &mut Vec<String>) {
        // Safety: standard calls on views that are alive, made on the main thread.
        unsafe {
            let is = |class: &AnyClass| -> bool { msg_send![view, isKindOfClass: class] };
            let text: *mut AnyObject = if is(class!(NSButton)) {
                msg_send![view, title]
            } else if is(class!(NSTextField)) {
                msg_send![view, stringValue]
            } else {
                std::ptr::null_mut()
            };
            if !text.is_null() {
                let text: *const std::ffi::c_char = msg_send![text, UTF8String];
                let text = CStr::from_ptr(text).to_string_lossy().into_owned();
                if press == Some(&text) {
                    let _: () = msg_send![view, performClick: std::ptr::null_mut::<AnyObject>()];
                }
                found.push(text);
            }
            let children: *mut AnyObject = msg_send![view, subviews];
            let count: usize = msg_send![children, count];
            for i in 0..count {
                walk(msg_send![children, objectAtIndex: i], press, found);
            }
        }
    }
    let mut found = Vec::new();
    let Ok(window) = window.ns_window() else { return found };
    // Safety: as above.
    unsafe {
        let sheet: *mut AnyObject = msg_send![window.cast::<AnyObject>(), attachedSheet];
        if !sheet.is_null() {
            walk(msg_send![sheet, contentView], press, &mut found);
        }
    }
    found
}

/// Does what opening files from the Finder does.
#[cfg(feature = "e2e")]
pub fn open_urls(paths: &[std::path::PathBuf]) {
    // Safety: standard calls with the arguments AppKit documents, made on the main thread.
    unsafe {
        let urls: *mut AnyObject = msg_send![class!(NSMutableArray), array];
        for path in paths {
            let path = std::ffi::CString::new(path.to_string_lossy().as_bytes()).unwrap_or_default();
            let path: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: path.as_ptr()];
            let url: *mut AnyObject = msg_send![class!(NSURL), fileURLWithPath: path];
            let _: () = msg_send![urls, addObject: url];
        }
        let shared: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let delegate: *mut AnyObject = msg_send![shared, delegate];
        let _: () = msg_send![delegate, application: shared, openURLs: urls];
    }
}

#[cfg(feature = "e2e")]
pub fn press(window: &WebviewWindow, key: &str) {
    #[repr(C)]
    struct Point(f64, f64);
    // Safety: this is how CGPoint is laid out and described.
    unsafe impl Encode for Point {
        const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
    }
    const KEY_DOWN: usize = 10;
    const COMMAND: usize = 1 << 20;
    let code: u16 = match key {
        "=" => 24,
        "z" => 6,
        _ => 0,
    };
    let Ok(window) = window.ns_window() else { return };
    let text = std::ffi::CString::new(key).unwrap_or_default();
    // Safety: standard calls with the arguments AppKit documents, made on the main thread.
    unsafe {
        let number: isize = msg_send![window.cast::<AnyObject>(), windowNumber];
        let text: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: text.as_ptr()];
        let event: *mut AnyObject = msg_send![
            class!(NSEvent), keyEventWithType: KEY_DOWN, location: Point(0.0, 0.0), modifierFlags: COMMAND,
            timestamp: 0.0f64, windowNumber: number, context: std::ptr::null_mut::<AnyObject>(),
            characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code
        ];
        let shared: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![shared, postEvent: event, atStart: false];
    }
}

/// Where the system puts its window buttons: the middle of them from the top, and
/// the end of the last from the left. This differs between versions of macOS.
/// Call on the main thread.
pub fn window_buttons(window: &WebviewWindow) -> Option<(f64, f64)> {
    #[repr(C)]
    struct Rect([f64; 4]);
    const PAIR: [Encoding; 2] = [f64::ENCODING, f64::ENCODING];
    // Safety: this is how CGRect is laid out and described.
    unsafe impl Encode for Rect {
        const ENCODING: Encoding =
            Encoding::Struct("CGRect", &[Encoding::Struct("CGPoint", &PAIR), Encoding::Struct("CGSize", &PAIR)]);
    }
    const ZOOM: usize = 2;
    let window = window.ns_window().ok()?.cast::<AnyObject>();
    // Safety: standard calls on a window that is open, made on the main thread.
    unsafe {
        let button: *mut AnyObject = msg_send![window, standardWindowButton: ZOOM];
        let button = button.as_ref()?;
        let bounds: Rect = msg_send![button, bounds];
        let Rect([x, y, width, height]) =
            msg_send![button, convertRect: bounds, toView: std::ptr::null_mut::<AnyObject>()];
        let Rect([.., window_height]) = msg_send![window, frame];
        Some((window_height - y - height / 2.0, x + width))
    }
}
