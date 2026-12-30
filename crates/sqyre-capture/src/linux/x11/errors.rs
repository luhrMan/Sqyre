//! The process-wide Xlib error handler for Sqyre's own connections.
//!
//! Xlib's default handler exits the process on any error, and a window can
//! always be destroyed between learning its id and asking about it. On a
//! Wayland session nothing else replaces that default; on X11 winit does, but
//! its handler stores every error, whichever connection it came from, and
//! panics on it later. So this handler takes the errors of the connections in
//! [`super::secondary`] and passes all others to the handler it replaced.

use super::secondary;
use crate::error::CaptureError;
use parking_lot::Mutex;
use sqyre_domain::LogType;
use std::cell::Cell;
use x11::xlib::{Display, XErrorEvent, XSetErrorHandler, XSync};

type Handler = unsafe extern "C" fn(*mut Display, *mut XErrorEvent) -> i32;

/// The handler ours replaced: Xlib's default, or winit's.
static REPLACED: Mutex<Option<Handler>> = Mutex::new(None);

#[derive(Clone, Copy)]
enum Catch {
    /// No [`with_capture_error_handler`] is running on this thread.
    Off,
    Armed,
    Caught(X11Error),
}

thread_local! {
    static CATCH: Cell<Catch> = const { Cell::new(Catch::Off) };
}

#[derive(Clone, Copy, Debug)]
struct X11Error {
    error_code: u8,
    request_code: u8,
    minor_code: u8,
    serial: u64,
}

/// Make ours the process's X error handler. Called whenever a connection is
/// opened or a long-lived one is used, since winit installs its own when its
/// event loop starts.
pub(super) fn install() {
    let mut replaced = REPLACED.lock();
    // SAFETY: `on_x_error` is a static function that makes no Xlib calls.
    let previous = unsafe { XSetErrorHandler(Some(on_x_error)) };
    if previous.map(|f| f as usize) != Some(on_x_error as Handler as usize) {
        *replaced = previous;
    }
}

unsafe extern "C" fn on_x_error(display: *mut Display, event: *mut XErrorEvent) -> i32 {
    if !secondary::owns(display.cast()) {
        let replaced = *REPLACED.lock();
        // SAFETY: the replaced handler gets exactly the arguments Xlib passed.
        return replaced.map_or(0, |handler| unsafe { handler(display, event) });
    }
    // SAFETY: Xlib passes a valid event that outlives this call.
    let Some(e) = (unsafe { event.as_ref() }) else {
        return 0;
    };
    match CATCH.get() {
        Catch::Off => sqyre_ports::diag::note(
            LogType::DesktopSession.failed(),
            &format!(
                "x11: request failed error={} request={} minor={} resource={:#x} serial={}",
                e.error_code, e.request_code, e.minor_code, e.resourceid, e.serial
            ),
        ),
        Catch::Armed | Catch::Caught(_) => CATCH.set(Catch::Caught(X11Error {
            error_code: e.error_code,
            request_code: e.request_code,
            minor_code: e.minor_code,
            serial: e.serial,
        })),
    }
    0
}

/// Run `f` on a Sqyre-owned `display`; an X error it causes becomes a
/// [`CaptureError`].
pub fn with_capture_error_handler<F, T>(display: *mut Display, f: F) -> Result<T, CaptureError>
where
    F: FnOnce() -> Result<T, CaptureError>,
{
    install();
    CATCH.set(Catch::Armed);
    let result = f();
    // SAFETY: `display` is the caller's live connection.
    unsafe { XSync(display, 0) };
    match CATCH.replace(Catch::Off) {
        Catch::Caught(err) => Err(x11_error_to_capture(err)),
        Catch::Off | Catch::Armed => result,
    }
}

fn x11_error_to_capture(err: X11Error) -> CaptureError {
    let name = match err.error_code {
        8 => "BadMatch",
        9 => "BadDrawable",
        10 => "BadAccess",
        11 => "BadAlloc",
        12 => "BadColor",
        13 => "BadGC",
        14 => "BadIDChoice",
        15 => "BadName",
        16 => "BadLength",
        17 => "BadImplementation",
        _ => "XError",
    };
    CaptureError::X11 {
        op: name,
        detail: format!(
            "request {} minor {} serial {}",
            err.request_code, err.minor_code, err.serial
        ),
    }
}

#[cfg(test)]
mod tests {
    use crate::linux::x11::display::XDisplay;
    use x11::xlib::{XCreateSimpleWindow, XDestroyWindow, XSync};

    /// Without the handler this ends the test process: Xlib's default one
    /// exits on the BadWindow.
    #[test]
    fn reading_a_closed_window_is_not_fatal() {
        let Ok(display) = XDisplay::open() else {
            return; // no X server (headless CI)
        };
        let d = display.as_ptr();
        // SAFETY: `d` is live; the window is made and destroyed on it.
        let closed = unsafe {
            let win = XCreateSimpleWindow(d, display.default_root(), 0, 0, 1, 1, 0, 0, 0);
            XDestroyWindow(d, win);
            XSync(d, 0);
            win
        };
        // SAFETY: `d` is live; a destroyed window id is what is under test.
        let title = unsafe { crate::linux::x11::focus::window_title_of(d, closed) };
        assert_eq!(title, None);
        assert!(display.pointer().is_some(), "the connection still works");
    }
}
