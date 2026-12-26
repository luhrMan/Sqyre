//! Track Sqyre's own X11 `Display*` connections, so the X error handler in
//! [`super::errors`] can tell their errors from winit's.

use parking_lot::Mutex;
use std::os::raw::c_void;
use x11::xlib::Display;

static SECONDARY: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Remember a Sqyre-owned Display. Xlib may hand a closed connection's address
/// to the next one before the first is unregistered, so an address is listed
/// once per registration.
pub fn register(display: *mut Display) {
    if display.is_null() {
        return;
    }
    let key = display as usize;
    SECONDARY.lock().push(key);
}

/// Undo one [`register`], after `XCloseDisplay` (which can still report errors).
pub fn unregister(display: *mut Display) {
    if display.is_null() {
        return;
    }
    let key = display as usize;
    let mut list = SECONDARY.lock();
    if let Some(at) = list.iter().position(|&d| d == key) {
        list.swap_remove(at);
    }
}

/// True if `display` is a Sqyre secondary connection (not winit's).
pub fn owns(display: *mut c_void) -> bool {
    if display.is_null() {
        return false;
    }
    let key = display as usize;
    SECONDARY.lock().contains(&key)
}

/// How many Sqyre-owned secondary `Display*`s are currently registered.
pub fn count() -> usize {
    SECONDARY.lock().len()
}
