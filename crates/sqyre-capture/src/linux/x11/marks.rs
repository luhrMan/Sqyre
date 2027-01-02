//! The X11 [`Marks`]: override-redirect windows with the stroke color as
//! background, positioned with `ConfigureWindow`. A see-through mark has a
//! 32-bit visual; without a compositor nothing blends it.
//!
//! Windows are parked (1×1, off screen) instead of unmapped, so showing them
//! again only configures: `XMapRaised` over a fullscreen XWayland game is what
//! delayed the outline by seconds.

use sqyre_domain::{LogType, Rgb};
use std::os::raw::{c_int, c_uint, c_ulong};
use std::ptr;
use x11::xfixes::{
    XFixesCreateRegion, XFixesDestroyRegion, XFixesQueryExtension, XFixesQueryVersion,
    XFixesSetWindowShapeRegion,
};
use x11::xlib::{
    CWHeight, CWWidth, Display, Window, XClearWindow, XConfigureWindow, XDefaultVisual,
    XDestroyWindow, XDisplayHeight, XDisplayWidth, XEvent, XFlush, XFreeColormap, XMapWindow,
    XNextEvent, XPending, XRaiseWindow, XVisualInfo, XWindowChanges, CWX, CWY,
};

use crate::linux::x11::display::XDisplay;
use crate::linux::x11::window::{
    alloc_pixel, argb_pixel, blending_visual, CreatedWindow, OverlayWindow,
};
use crate::marks::{alpha, Marks};
use crate::CaptureError;
use sqyre_ports::diag::event_log;
use sqyre_ports::outline_geometry::MarkFill;
use sqyre_ports::DesktopRect;

/// `ShapeInput` from `X11/extensions/shapeconst.h` — empty region = click-through.
const SHAPE_INPUT: c_int = 2;

/// Where a hidden window waits: one pixel, off screen.
const PARK: DesktopRect = DesktopRect {
    x: -20,
    y: -20,
    w: 1,
    h: 1,
};

// SAFETY: the visual pointer belongs to `display`, which this struct owns;
// both are only touched from `&mut self`, `open` and `Drop`.
unsafe impl Send for X11Marks {}

pub struct X11Marks {
    /// Closed (off-thread) after `Drop` destroys the windows.
    display: XDisplay,
    pixel: c_ulong,
    /// The visual of see-through marks, where they can be blended.
    blending: Option<XVisualInfo>,
    windows: Vec<CreatedWindow>,
    /// Empty `ShapeInput` on every window (the cursor is never inside one).
    input_passthrough: bool,
    monitor_rects: Vec<DesktopRect>,
}

impl X11Marks {
    /// Connect, with no windows yet.
    pub fn open(fill: MarkFill, color: Rgb) -> Result<Self, CaptureError> {
        let display = XDisplay::open()?.closing_off_thread();
        let raw = display.as_ptr();
        let screen = display.default_screen();
        // SAFETY: `raw` is live for as long as `display`; `screen` is its default.
        let (pixel, blending, root) = unsafe {
            let blending = match fill {
                MarkFill::Solid => None,
                MarkFill::Wash => blending_visual(raw),
            };
            let pixel = match &blending {
                Some(found) => argb_pixel(found.visual, color, alpha(fill)),
                None => alloc_pixel(raw, screen, XDefaultVisual(raw, screen), color),
            };
            let root = (XDisplayWidth(raw, screen), XDisplayHeight(raw, screen));
            (pixel, blending, root)
        };
        // Do not XQueryPointer here. Over a fullscreen XWayland game that
        // round-trip stalls open() for seconds.
        let monitor_rects = crate::linux::x11::capture::xinerama_monitor_rects_on(
            raw,
            DesktopRect {
                x: 0,
                y: 0,
                w: root.0,
                h: root.1,
            },
        );
        Ok(Self {
            display,
            pixel,
            blending,
            windows: Vec::new(),
            input_passthrough: true,
            monitor_rects,
        })
    }
}

impl Marks for X11Marks {
    /// Create, shape and map one parked window.
    fn add(&mut self) -> Result<(), CaptureError> {
        let raw = self.display.as_ptr();
        // SAFETY: `raw` is live and `self.pixel` belongs to it; the new
        // window is created on it.
        unsafe {
            let mark = match &self.blending {
                Some(v) => OverlayWindow::argb(PARK.x, PARK.y, 1, 1, v.visual, v.depth),
                None => OverlayWindow::default_visual(PARK.x, PARK.y, 1, 1),
            };
            let created = mark
                .background(self.pixel)
                .border(self.pixel)
                .create(raw, "mark")?;
            self.input_passthrough &= shape_input_empty(raw, created.window);
            XMapWindow(raw, created.window);
            self.windows.push(created);
        }
        Ok(())
    }

    fn place(&mut self, index: usize, rect: DesktopRect) -> Result<(), CaptureError> {
        // SAFETY: the display is live and the window was created on it.
        unsafe { configure(self.display.as_ptr(), self.windows[index].window, rect) };
        Ok(())
    }

    fn park(&mut self, index: usize) -> Result<(), CaptureError> {
        self.place(index, PARK)
    }

    fn send(&mut self, raise: usize) {
        let raw = self.display.as_ptr();
        // SAFETY: `raw` is live and every window was created on it.
        unsafe {
            // Parked windows sit at the bottom of the stack. Raise once when
            // showing, not on every rubber-band move.
            for mark in &self.windows[..raise] {
                XRaiseWindow(raw, mark.window);
            }
            XFlush(raw);
            drain_x_events(raw);
        }
    }

    fn blends(&self) -> bool {
        self.blending.is_some()
    }

    fn log_open(&self) {
        let input = if self.input_passthrough {
            "passthrough"
        } else {
            "opaque"
        };
        event_log(
            LogType::DesktopMarks,
            "SQYRE_OUTLINE",
            &[
                ("backend", "x11"),
                ("input", input),
                ("blends", if self.blends() { "yes" } else { "no" }),
                ("x11_outputs", &self.monitor_rects.len().to_string()),
            ],
        );
    }

    fn virtual_rects(&self) -> Vec<DesktopRect> {
        self.monitor_rects.clone()
    }

    fn backend(&self) -> &'static str {
        "x11"
    }
}

impl Drop for X11Marks {
    fn drop(&mut self) {
        sqyre_ports::diag::mark_site("marks:drop:start");
        // Destroy windows without XFlush (avoids multi-second stalls under a busy
        // fullscreen XWayland client). The connections then close on a helper
        // thread: leaking their client slots every open/drop cycle hits "Maximum
        // number of clients reached" and then the run's XTest input cannot connect.
        // SAFETY: the windows were created on `self.display`, still open here.
        unsafe {
            for mark in &self.windows {
                XDestroyWindow(self.display.as_ptr(), mark.window);
                if mark.colormap != 0 {
                    XFreeColormap(self.display.as_ptr(), mark.colormap);
                }
            }
        }
        sqyre_ports::diag::mark_site("marks:drop:done");
    }
}

/// Empty `ShapeInput` so XWayland/Mutter does not treat the cursor as inside a
/// window we move every mouse-move (that freezes tracking).
///
/// # Safety
/// `display` is live and `win` was created on it.
unsafe fn shape_input_empty(display: *mut Display, win: Window) -> bool {
    // SAFETY: the caller's contract; the region is created and destroyed on
    // `display` before return, and the out-params are stack locals.
    unsafe {
        let (mut event_base, mut error_base) = (0, 0);
        if XFixesQueryExtension(display, &mut event_base, &mut error_base) == 0 {
            return false;
        }
        let mut major: c_int = 4;
        let mut minor: c_int = 0;
        if XFixesQueryVersion(
            display,
            &mut major,
            &mut minor as *mut c_int as *const c_int,
        ) == 0
        {
            return false;
        }
        let region = XFixesCreateRegion(display, ptr::null_mut(), 0);
        if region == 0 {
            return false;
        }
        XFixesSetWindowShapeRegion(display, win, SHAPE_INPUT, 0, 0, region);
        XFixesDestroyRegion(display, region);
        true
    }
}

/// # Safety
/// `display` is a live Xlib connection. Unread events are discarded so the
/// input buffer cannot stall later `XFlush` / `XConfigureWindow` calls.
unsafe fn drain_x_events(display: *mut Display) {
    // SAFETY: caller guarantees a live connection; `event` is a zeroed stack
    // local that `XNextEvent` fully overwrites.
    unsafe {
        while XPending(display) != 0 {
            let mut event: XEvent = std::mem::zeroed();
            XNextEvent(display, &mut event);
        }
    }
}

/// Move and size `win` to `rect`, without raising it.
///
/// # Safety
/// `display` is live and `win` was created on it.
unsafe fn configure(display: *mut Display, win: Window, rect: DesktopRect) {
    // SAFETY: the caller's contract; `changes` initializes every field the
    // mask names and outlives the call.
    unsafe {
        let mut changes = XWindowChanges {
            x: rect.x,
            y: rect.y,
            width: rect.w.max(1),
            height: rect.h.max(1),
            border_width: 0,
            sibling: 0,
            stack_mode: 0,
        };
        // Do not raise on every mouse-move: CWStackMode floods XWayland and the
        // outline stops tracking once the request queue backs up.
        let mask = (CWX | CWY | CWWidth | CWHeight) as c_uint;
        XConfigureWindow(display, win, mask, &mut changes);
        // The background is the stroke pixel; clearing paints it after a resize.
        XClearWindow(display, win);
    }
}
