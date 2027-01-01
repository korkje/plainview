//! Quitting from the Dock, logging out and shutting down all end the app without
//! asking its windows. macOS asks the app's delegate first, but Tauri's delegate
//! has no answer, so this adds one that protects unsaved changes.

use std::ffi::CStr;
use std::sync::OnceLock;

use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{class, ffi, msg_send, sel};
use tauri::{AppHandle, Manager};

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
