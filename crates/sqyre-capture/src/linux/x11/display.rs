//! An owned Xlib connection.
//!
//! Every Sqyre-owned `Display*` must be listed in [`super::secondary`] while it
//! is open (so winit's error hook ignores its errors) and closed exactly once.
//! [`XDisplay`] does both: [`XDisplay::open`] registers, dropping unregisters
//! and closes (except while the process is exiting, when closing only delays
//! quit).

use crate::error::CaptureError;
use std::ptr::{self, NonNull};
use x11::xlib::{
    Button1Mask, Button3Mask, Display, Window, XCloseDisplay, XDefaultRootWindow, XDefaultScreen,
    XOpenDisplay, XQueryPointer,
};

/// `XQueryPointer` on the root: position, Button1/3, and the child under the pointer.
#[derive(Debug, Clone, Copy)]
pub struct RootPointer {
    pub x: i32,
    pub y: i32,
    pub button1: bool,
    pub button3: bool,
    /// Direct child of the root that contains the pointer, or 0 when none does.
    pub child: Window,
}

/// An open connection to `$DISPLAY`, closed on drop.
pub struct XDisplay {
    ptr: NonNull<Display>,
    close_off_thread: bool,
}

// SAFETY: `XDisplay` has a single owner and is not `Sync`, so after a move only
// one thread can reach the connection; Xlib connections may be used from any
// thread as long as calls on one connection do not overlap.
unsafe impl Send for XDisplay {}

impl XDisplay {
    /// Connect to the default display and register it as Sqyre-owned.
    pub fn open() -> Result<Self, CaptureError> {
        // SAFETY: a null name selects `$DISPLAY`; the result is null-checked.
        let raw = unsafe { XOpenDisplay(ptr::null()) };
        let Some(ptr) = NonNull::new(raw) else {
            sqyre_next_ports::diag::note(&format!(
                "x11: XOpenDisplay failed secondary={}",
                super::secondary::count()
            ));
            return Err(CaptureError::OpenDisplay);
        };
        super::secondary::register(ptr.as_ptr());
        Ok(Self {
            ptr,
            close_off_thread: false,
        })
    }

    /// Close on a helper thread when dropped. `XCloseDisplay` can block for
    /// seconds under a busy fullscreen XWayland client; Drop paths that run on
    /// the UI thread use this so they stay responsive.
    pub fn closing_off_thread(mut self) -> Self {
        self.close_off_thread = true;
        self
    }

    /// The raw connection, live for as long as `self`.
    pub fn as_ptr(&self) -> *mut Display {
        self.ptr.as_ptr()
    }

    pub fn default_screen(&self) -> i32 {
        // SAFETY: `self.ptr` is a live connection.
        unsafe { XDefaultScreen(self.as_ptr()) }
    }

    pub fn default_root(&self) -> Window {
        // SAFETY: `self.ptr` is a live connection.
        unsafe { XDefaultRootWindow(self.as_ptr()) }
    }

    /// Where the pointer is on the default root, in root pixels.
    pub fn pointer(&self) -> Option<(i32, i32)> {
        self.pointer_state().map(|p| (p.x, p.y))
    }

    /// The pointer on the default root, its buttons and the window under it.
    /// A round-trip: do not call while this connection has `ConfigureWindow`
    /// requests pending.
    pub fn pointer_state(&self) -> Option<RootPointer> {
        let (mut root, mut child) = (0, 0);
        let (mut root_x, mut root_y, mut win_x, mut win_y, mut mask) = (0, 0, 0, 0, 0);
        // SAFETY: `self.ptr` is a live connection; every out-param is a
        // stack local of the type Xlib writes.
        let on_screen = unsafe {
            XQueryPointer(
                self.as_ptr(),
                self.default_root(),
                &mut root,
                &mut child,
                &mut root_x,
                &mut root_y,
                &mut win_x,
                &mut win_y,
                &mut mask,
            )
        };
        (on_screen != 0).then_some(RootPointer {
            x: root_x,
            y: root_y,
            button1: mask & Button1Mask != 0,
            button3: mask & Button3Mask != 0,
            child,
        })
    }
}

impl Drop for XDisplay {
    fn drop(&mut self) {
        let key = self.ptr.as_ptr() as usize;
        if sqyre_next_ports::diag::process_exiting() {
            // The kernel reclaims the socket at exit; `XCloseDisplay` can block
            // for seconds under a busy XWayland client, so skip it.
            super::secondary::unregister(self.ptr.as_ptr());
            return;
        }
        let close = move || {
            let display = key as *mut Display;
            super::secondary::unregister(display);
            // SAFETY: `display` was opened by `XDisplay::open` and its owner is
            // gone, so nothing uses it after this close.
            unsafe { XCloseDisplay(display) };
        };
        if self.close_off_thread {
            let spawned = std::thread::Builder::new()
                .name("sqyre-xclose".into())
                .spawn(close);
            if let Err(e) = spawned {
                sqyre_next_ports::diag::note(&format!(
                    "x11: close thread failed, closing inline: {e}"
                ));
                close();
            }
        } else {
            close();
        }
    }
}

/// Root pointer in virtual-desktop pixels, on a quiet connection that never
/// configures windows. `None` when X11 is unavailable.
///
/// UI thread only: the cached connection is not shared with the hook thread.
pub fn x11_root_pointer() -> Option<(i32, i32)> {
    use parking_lot::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    static DISPLAY: Mutex<Option<XDisplay>> = Mutex::new(None);
    static OPEN_FAILED: AtomicBool = AtomicBool::new(false);
    if OPEN_FAILED.load(Ordering::Relaxed) {
        return None;
    }
    let mut slot = DISPLAY.lock();
    if slot.is_none() {
        let Ok(display) = XDisplay::open() else {
            OPEN_FAILED.store(true, Ordering::Relaxed);
            return None;
        };
        *slot = Some(display);
    }
    slot.as_ref()?.pointer()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_registers_and_drop_unregisters() {
        let Ok(display) = XDisplay::open() else {
            return; // no X server (headless CI)
        };
        let raw = display.as_ptr();
        assert!(super::super::secondary::owns(raw.cast()));
        drop(display);
        assert!(!super::super::secondary::owns(raw.cast()));
    }
}
