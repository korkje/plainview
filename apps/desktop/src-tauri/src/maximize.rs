//! Windows 11 shows its window layouts when the pointer rests on a maximize button.
//! It only knows one when a window says so, and the web view never does. So an
//! invisible window lies over the button that the page draws, as in Windows
//! Terminal. It takes the mouse there, and tells the page how the button looks.

use std::cell::RefCell;
use std::collections::HashMap;

use tauri::{Emitter, WebviewWindow};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetParent, GetWindowRect, HTMAXBUTTON, HTTRANSPARENT, HWND_TOP, IsZoomed,
    LWA_ALPHA, PostMessageW, RegisterClassExW, SC_MAXIMIZE, SC_RESTORE, SM_CYFRAME, SW_HIDE, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetWindowPos, ShowWindow, WM_NCDESTROY, WM_NCHITTEST,
    WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_SYSCOMMAND,
    WNDCLASSEXW, WS_CHILD, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP,
};
use windows_sys::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("plainview-maximize");

struct Cover {
    page: WebviewWindow,
    look: &'static str,
}

thread_local! {
    /// By handle. Windows are only used on the main thread.
    static COVERS: RefCell<HashMap<usize, Cover>> = RefCell::default();
}

/// Tells the page how the button looks now, and returns how it looked before.
fn look(cover: HWND, look: &'static str) -> Option<&'static str> {
    let (page, before) = COVERS.with_borrow_mut(|covers| {
        let cover = covers.get_mut(&(cover as usize))?;
        Some((cover.page.clone(), std::mem::replace(&mut cover.look, look)))
    })?;
    if before != look {
        let _ = page.emit_to(page.label(), "maximize", look);
    }
    Some(before)
}

unsafe extern "system" fn handle(cover: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Safety: standard calls on this window and its parent, on the thread that owns both.
    unsafe {
        let parent = GetParent(cover);
        match message {
            WM_NCHITTEST => {
                let mut rect = RECT::default();
                GetWindowRect(cover, &mut rect);
                let y = i32::from((lparam >> 16) as i16);
                // The edge above the button still changes the size of the window.
                let edge = GetSystemMetricsForDpi(SM_CYFRAME, GetDpiForWindow(cover));
                if IsZoomed(parent) == 0 && y < rect.top + edge { HTTRANSPARENT as LRESULT } else { HTMAXBUTTON as LRESULT }
            }
            WM_NCMOUSEMOVE => {
                let pressed = COVERS.with_borrow(|covers| covers.get(&(cover as usize)).is_some_and(|c| c.look == "pressed"));
                if !pressed && look(cover, "hovered") == Some("") {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT,
                        hwndTrack: cover,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut track);
                }
                0
            }
            WM_NCMOUSELEAVE => {
                look(cover, "");
                0
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                look(cover, "pressed");
                0
            }
            WM_NCLBUTTONUP => {
                if look(cover, "hovered") == Some("pressed") {
                    let command = if IsZoomed(parent) != 0 { SC_RESTORE } else { SC_MAXIMIZE };
                    PostMessageW(parent, WM_SYSCOMMAND, command as WPARAM, 0);
                }
                0
            }
            WM_NCDESTROY => {
                // Dropped after the borrow has ended, because that may run more code.
                let gone = COVERS.with_borrow_mut(|covers| covers.remove(&(cover as usize)));
                drop(gone);
                DefWindowProcW(cover, message, wparam, lparam)
            }
            _ => DefWindowProcW(cover, message, wparam, lparam),
        }
    }
}

fn find(page: &WebviewWindow) -> Option<HWND> {
    COVERS.with_borrow(|covers| covers.iter().find(|(_, c)| c.page.label() == page.label()).map(|(cover, _)| *cover as HWND))
}

fn create(page: &WebviewWindow) -> Result<HWND, String> {
    let parent = page.hwnd().map_err(|e| e.to_string())?.0 as HWND;
    // Safety: standard calls with valid arguments, on the thread that owns the parent.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(handle),
            hInstance: module,
            lpszClassName: CLASS,
            ..std::mem::zeroed()
        };
        // Fails from the second time on, when it is there already.
        RegisterClassExW(&class);
        // Without a bitmap there is nothing to see.
        let style = WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP;
        let none = std::ptr::null_mut();
        let cover = CreateWindowExW(style, CLASS, w!(""), WS_CHILD, 0, 0, 0, 0, parent, none, module, std::ptr::null());
        if cover.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        SetLayeredWindowAttributes(cover, 0, 255, LWA_ALPHA);
        COVERS.with_borrow_mut(|covers| covers.insert(cover as usize, Cover { page: page.clone(), look: "" }));
        Ok(cover)
    }
}

/// Says where the page draws the button, in pixels of the screen: left, top, width
/// and height. Nowhere, if it does not show it now.
pub fn place(page: &WebviewWindow, place: Option<[i32; 4]>) -> Result<(), String> {
    let cover = find(page).map_or_else(|| create(page), Ok)?;
    // Safety: standard calls on a window of this thread.
    unsafe {
        match place {
            Some([x, y, width, height]) => {
                SetWindowPos(cover, HWND_TOP, x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW)
            }
            None => ShowWindow(cover, SW_HIDE),
        };
    }
    Ok(())
}

/// Clicks the button as Windows would. Returns whether Windows knows what it is.
#[cfg(feature = "e2e")]
pub fn click(page: &WebviewWindow) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;
    let Some(cover) = find(page) else { return false };
    // Safety: standard calls on a window of this thread.
    unsafe {
        let mut rect = RECT::default();
        GetWindowRect(cover, &mut rect);
        let (x, y) = ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
        let point = (((y as u32) << 16) | (x as u32 & 0xffff)) as i32 as LPARAM;
        let found = SendMessageW(cover, WM_NCHITTEST, 0, point);
        SendMessageW(cover, WM_NCLBUTTONDOWN, HTMAXBUTTON as WPARAM, point);
        SendMessageW(cover, WM_NCLBUTTONUP, HTMAXBUTTON as WPARAM, point);
        found == HTMAXBUTTON as LRESULT && rect.right > rect.left
    }
}
