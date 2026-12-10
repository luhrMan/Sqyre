//! Fullscreen X11 pointer grab for screen-click recording.
//!
//! Creates an override-redirect `InputOnly` window covering the virtual desktop and
//! grabs the pointer (and keyboard for Esc) so games that confine/relative-capture
//! the mouse cannot block Point / Color / SearchArea selection.

use std::os::raw::{c_int, c_uint};
use x11::xlib::{
    Above, ButtonPress, ButtonPressMask, ButtonRelease, ButtonReleaseMask, CWHeight, CWStackMode,
    CWWidth, CurrentTime, Display, GrabModeAsync, KeyPress, KeyPressMask, MotionNotify,
    PointerMotionMask, RevertToParent, Success, True, Window, XConfigureWindow, XCreateFontCursor,
    XDefaultScreen, XDestroyWindow, XDisplayHeight, XDisplayWidth, XEvent, XFlush, XFreeCursor,
    XGrabKeyboard, XGrabPointer, XKeycodeToKeysym, XMapRaised, XNextEvent, XPending, XSelectInput,
    XSetInputFocus, XUngrabKeyboard, XUngrabPointer, XUnmapWindow, XWindowChanges, CWX, CWY,
};

use crate::linux::x11::display::XDisplay;
use crate::linux::x11::window::OverlayWindow;
use crate::selection_grab::GrabPoll;
use crate::CaptureError;

/// X11 cursorfont crosshair (from `X11/cursorfont.h`).
const XC_CROSSHAIR: c_uint = 34;
/// Keysym for Escape.
const XK_ESCAPE: u64 = 0xFF1B;

/// Fullscreen invisible layer that owns the pointer while screen-click recording is armed.
pub struct X11SelectionGrab {
    /// Closed after `Drop` frees the window and cursor created on it.
    display: XDisplay,
    window: Window,
    cursor: u64,
    armed: bool,
    last_pos: (i32, i32),
}

impl X11SelectionGrab {
    pub fn open() -> Result<Self, CaptureError> {
        let display = XDisplay::open()?;
        let screen = display.default_screen();
        // SAFETY: `display` is live; the window and cursor are created on it and
        // released by `Drop` before the connection closes.
        unsafe {
            let width = XDisplayWidth(display.as_ptr(), screen).max(1) as c_uint;
            let height = XDisplayHeight(display.as_ptr(), screen).max(1) as c_uint;
            let window = OverlayWindow::input_only(0, 0, width, height)
                .create(display.as_ptr(), "selection grab")?
                .window;
            XSelectInput(
                display.as_ptr(),
                window,
                ButtonPressMask | ButtonReleaseMask | PointerMotionMask | KeyPressMask,
            );
            let cursor = XCreateFontCursor(display.as_ptr(), XC_CROSSHAIR);
            Ok(Self {
                display,
                window,
                cursor,
                armed: false,
                last_pos: (0, 0),
            })
        }
    }

    /// Map the grab window, take pointer + keyboard, and free any prior confinement.
    pub fn arm(&mut self) -> Result<(), CaptureError> {
        // SAFETY: `self.display.as_ptr()` / `self.window` are live since `open`.
        unsafe {
            let screen = XDefaultScreen(self.display.as_ptr());
            let width = XDisplayWidth(self.display.as_ptr(), screen).max(1);
            let height = XDisplayHeight(self.display.as_ptr(), screen).max(1);
            let mut changes = XWindowChanges {
                x: 0,
                y: 0,
                width,
                height,
                border_width: 0,
                sibling: 0,
                stack_mode: Above,
            };
            let mask = (CWX | CWY | CWWidth | CWHeight | CWStackMode) as c_uint;
            XConfigureWindow(self.display.as_ptr(), self.window, mask, &mut changes);
            XMapRaised(self.display.as_ptr(), self.window);
            // Prefer keyboard focus on the grab so Esc is delivered here even when
            // the game previously owned the focus.
            let _ = XSetInputFocus(
                self.display.as_ptr(),
                self.window,
                RevertToParent,
                CurrentTime,
            );
            let grab = XGrabPointer(
                self.display.as_ptr(),
                self.window,
                0, // owner_events = False — do not deliver to the game underneath
                (ButtonPressMask | ButtonReleaseMask | PointerMotionMask) as c_uint,
                GrabModeAsync,
                GrabModeAsync,
                0, // confine_to = None (free across the desktop)
                self.cursor,
                CurrentTime,
            );
            if grab != Success as c_int {
                XUnmapWindow(self.display.as_ptr(), self.window);
                XFlush(self.display.as_ptr());
                return Err(CaptureError::Message(format!(
                    "XGrabPointer failed (status {grab})"
                )));
            }
            let key_grab = XGrabKeyboard(
                self.display.as_ptr(),
                self.window,
                True,
                GrabModeAsync,
                GrabModeAsync,
                CurrentTime,
            );
            if key_grab != Success as c_int {
                XUngrabPointer(self.display.as_ptr(), CurrentTime);
                XUnmapWindow(self.display.as_ptr(), self.window);
                XFlush(self.display.as_ptr());
                return Err(CaptureError::Message(format!(
                    "XGrabKeyboard failed (status {key_grab})"
                )));
            }
            XFlush(self.display.as_ptr());
        }
        self.armed = true;
        Ok(())
    }

    pub fn disarm(&mut self) {
        if !self.armed {
            return;
        }
        // SAFETY: display/window still live while armed.
        unsafe {
            XUngrabPointer(self.display.as_ptr(), CurrentTime);
            XUngrabKeyboard(self.display.as_ptr(), CurrentTime);
            XUnmapWindow(self.display.as_ptr(), self.window);
            XFlush(self.display.as_ptr());
        }
        self.armed = false;
    }

    pub fn is_armed(&self) -> bool {
        self.armed
    }

    /// Drain X events into a [`GrabPoll`]. Call from the UI thread.
    pub fn poll(&mut self) -> GrabPoll {
        let mut out = GrabPoll {
            x: self.last_pos.0,
            y: self.last_pos.1,
            ..GrabPoll::default()
        };
        if !self.armed {
            return out;
        }
        // SAFETY: live display; events are stack-local.
        unsafe {
            while XPending(self.display.as_ptr()) != 0 {
                let mut event: XEvent = std::mem::zeroed();
                XNextEvent(self.display.as_ptr(), &mut event);
                apply_x_event(self.display.as_ptr(), &event, &mut out, &mut self.last_pos);
            }
        }
        out.x = self.last_pos.0;
        out.y = self.last_pos.1;
        out
    }
}

impl Drop for X11SelectionGrab {
    fn drop(&mut self) {
        self.disarm();
        // SAFETY: destroy the window and free the cursor we created on the
        // still-open display (the `display` field closes it afterwards).
        unsafe {
            if self.window != 0 {
                XDestroyWindow(self.display.as_ptr(), self.window);
                self.window = 0;
            }
            if self.cursor != 0 {
                XFreeCursor(self.display.as_ptr(), self.cursor);
                self.cursor = 0;
            }
        }
    }
}

/// Fold one pointer or key event of a selection grab into `out`.
///
/// # Safety
/// `event` is a fully initialized XEvent from XNextEvent on `display`.
pub(super) unsafe fn apply_x_event(
    display: *mut Display,
    event: &XEvent,
    out: &mut GrabPoll,
    last_pos: &mut (i32, i32),
) {
    // SAFETY: caller passes an `XEvent` filled by `XNextEvent` on live `display`; each
    // cast reads the union variant matching the checked `get_type()`.
    unsafe {
        // Compare against Xlib event-type constants with `==` (not `match`) so Clippy's
        // `non_upper_case_globals` lint does not fire on the X11 names.
        let ty = event.get_type();
        if ty == MotionNotify {
            let motion = &*(event as *const XEvent as *const x11::xlib::XMotionEvent);
            *last_pos = (motion.x_root, motion.y_root);
            out.moved = true;
        } else if ty == ButtonPress {
            let button = &*(event as *const XEvent as *const x11::xlib::XButtonEvent);
            *last_pos = (button.x_root, button.y_root);
            out.moved = true;
            if button.button == 1 {
                out.left_clicks = out.left_clicks.saturating_add(1);
            }
        } else if ty == ButtonRelease {
            let button = &*(event as *const XEvent as *const x11::xlib::XButtonEvent);
            *last_pos = (button.x_root, button.y_root);
            out.moved = true;
            if button.button == 1 {
                out.left_releases = out.left_releases.saturating_add(1);
            }
        } else if ty == KeyPress {
            let key = &*(event as *const XEvent as *const x11::xlib::XKeyEvent);
            let keysym = XKeycodeToKeysym(display, key.keycode as u8, 0);
            if keysym == XK_ESCAPE {
                out.escape = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::X11SelectionGrab;

    #[test]
    fn open_or_skip() {
        let _ = X11SelectionGrab::open();
    }
}
