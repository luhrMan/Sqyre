//! An owned Xlib connection.
//!
//! Every Sqyre-owned `Display*` must be listed in [`super::secondary`] while it
//! is open (so its X errors are not fatal, see [`super::errors`]) and closed exactly once.
//! [`XDisplay`] does both: [`XDisplay::open`] registers, dropping unregisters
//! and closes (except while the process is exiting, when closing only delays
//! quit).

use crate::error::CaptureError;
use parking_lot::Mutex;
use sqyre_domain::LogType;
use std::ptr::{self, NonNull};
use x11::xlib::{
    Button1Mask, Button3Mask, Display, Window, XCloseDisplay, XDefaultRootWindow, XDefaultScreen,
    XOpenDisplay, XQueryPointer,
};
use x11::xtest::XTestQueryExtension;

/// A connection that stays open for the life of the process, so that closing
/// the others is safe on any thread.
///
/// libXext keeps one process-wide record of the connections that use an
/// extension. Closing the last of them frees the record without a lock, so two
/// connections closing together can both free it. While this one is in the
/// record, no close is the last. A lock around `XCloseDisplay` would instead
/// make every open and close wait for a slow one.
static KEEP_EXTENSION_RECORD: Mutex<Option<XDisplay>> = Mutex::new(None);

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
        {
            let mut keep = KEEP_EXTENSION_RECORD.lock();
            if keep.is_none() {
                let display = Self::connect()?;
                display.join_extension_record();
                *keep = Some(display);
            }
        }
        Self::connect()
    }

    fn connect() -> Result<Self, CaptureError> {
        // SAFETY: a null name selects `$DISPLAY`; the result is null-checked.
        let raw = unsafe { XOpenDisplay(ptr::null()) };
        let Some(ptr) = NonNull::new(raw) else {
            sqyre_ports::diag::note(
                LogType::DesktopSession.failed(),
                &format!(
                    "x11: XOpenDisplay failed secondary={}",
                    super::secondary::count()
                ),
            );
            return Err(CaptureError::OpenDisplay);
        };
        super::secondary::register(ptr.as_ptr());
        super::errors::install();
        Ok(Self {
            ptr,
            close_off_thread: false,
        })
    }

    /// Add this connection to libXext's record, which happens on a connection's
    /// first use of an extension the server has.
    fn join_extension_record(&self) {
        let (mut event, mut error, mut major, mut minor) = (0, 0, 0, 0);
        // SAFETY: `self.ptr` is a live connection; the out-params are stack locals.
        let has_xtest = unsafe {
            XTestQueryExtension(
                self.as_ptr(),
                &mut event,
                &mut error,
                &mut major,
                &mut minor,
            )
        };
        if has_xtest == 0 {
            sqyre_ports::diag::note(
                LogType::DesktopSession,
                "x11: no XTEST extension; closing connections may race",
            );
        }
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
        if sqyre_ports::diag::process_exiting() {
            // The kernel reclaims the socket at exit; `XCloseDisplay` can block
            // for seconds under a busy XWayland client, so skip it.
            super::secondary::unregister(self.ptr.as_ptr());
            return;
        }
        let close = move || {
            let display = key as *mut Display;
            // SAFETY: `display` was opened by `XDisplay::open` and its owner is
            // gone, so nothing uses it after this close.
            unsafe { XCloseDisplay(display) };
            super::secondary::unregister(display);
        };
        if self.close_off_thread {
            let spawned = std::thread::Builder::new()
                .name("sqyre-xclose".into())
                .spawn(close);
            if let Err(e) = spawned {
                sqyre_ports::diag::note(
                    LogType::DesktopSession.failed(),
                    &format!("x11: close thread failed, closing inline: {e}"),
                );
                close();
            }
        } else {
            close();
        }
    }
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

    #[test]
    #[ignore = "requires an X server; `make x11-test` runs it under Xvfb"]
    fn connections_using_extensions_close_together() {
        use std::sync::Barrier;

        const CLOSERS: usize = 4;
        for _ in 0..500 {
            let together = Barrier::new(CLOSERS);
            std::thread::scope(|scope| {
                for _ in 0..CLOSERS {
                    let display = XDisplay::open().expect("open display");
                    display.join_extension_record();
                    let together = &together;
                    scope.spawn(move || {
                        together.wait();
                        drop(display);
                    });
                }
            });
        }
    }
}
