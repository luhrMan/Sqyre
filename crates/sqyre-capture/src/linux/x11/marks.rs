//! The X11 [`MarkSurface`]: override-redirect windows with the stroke color as
//! background, positioned with `ConfigureWindow`.
//!
//! Windows are parked (1×1, off screen) instead of unmapped, so showing them
//! again only configures: `XMapRaised` over a fullscreen XWayland game is what
//! delayed the outline by seconds.

use std::os::raw::{c_int, c_uint, c_ulong};
use std::ptr;
use x11::xfixes::{
    XFixesCreateRegion, XFixesDestroyRegion, XFixesQueryExtension, XFixesQueryVersion,
    XFixesSetWindowShapeRegion,
};
use x11::xlib::{
    CWHeight, CWWidth, Display, Window, XAllocColor, XClearWindow, XColor, XConfigureWindow,
    XDefaultColormap, XDestroyWindow, XDisplayHeight, XDisplayWidth, XEvent, XFlush, XMapWindow,
    XNextEvent, XPending, XRaiseWindow, XWindowChanges, CWX, CWY,
};

use crate::linux::x11::display::XDisplay;
use crate::linux::x11::window::OverlayWindow;
use crate::marks::MarkSurface;
use crate::outline_geometry::{STROKE_B, STROKE_G, STROKE_R};
use crate::CaptureError;
use sqyre_ports::{event_log, DesktopRect};

/// `ShapeInput` from `X11/extensions/shapeconst.h` — empty region = click-through.
const SHAPE_INPUT: c_int = 2;

/// Where a hidden window waits: one pixel, off screen.
const PARK: DesktopRect = DesktopRect {
    x: -20,
    y: -20,
    w: 1,
    h: 1,
};

pub struct X11MarkSurface {
    /// Closed (off-thread) after `Drop` destroys the windows.
    display: XDisplay,
    /// Quiet connection used only for `XQueryPointer`. `ConfigureWindow` on
    /// `display` must not share this round-trip (that froze the rubber-band).
    ptr_display: Option<XDisplay>,
    pixel: c_ulong,
    windows: Vec<Window>,
    /// Where each window is, `None` while parked.
    placed: Vec<Option<DesktopRect>>,
    shown: usize,
    /// Empty `ShapeInput` on every window (the cursor is never inside one).
    input_passthrough: bool,
    root: (i32, i32),
    monitor_rects: Vec<DesktopRect>,
}

impl X11MarkSurface {
    /// Connect and create `count` parked windows up front.
    pub fn open(count: usize) -> Result<Self, CaptureError> {
        let display = XDisplay::open()?.closing_off_thread();
        let ptr_display = XDisplay::open().ok().map(XDisplay::closing_off_thread);
        let raw = display.as_ptr();
        let screen = display.default_screen();
        // SAFETY: `raw` is live for as long as `display`; `screen` is its default.
        let (pixel, root) = unsafe {
            (
                alloc_stroke_pixel(raw, screen)?,
                (XDisplayWidth(raw, screen), XDisplayHeight(raw, screen)),
            )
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
        let mut surface = Self {
            display,
            ptr_display,
            pixel,
            windows: Vec::new(),
            placed: Vec::new(),
            shown: 0,
            input_passthrough: true,
            root,
            monitor_rects,
        };
        surface.grow(count)?;
        // SAFETY: the live connection from above.
        unsafe {
            XFlush(raw);
            drain_x_events(raw);
        }
        event_log(
            "SQYRE_OUTLINE",
            &[
                ("backend", "x11"),
                (
                    "input",
                    if surface.input_passthrough {
                        "passthrough"
                    } else {
                        "opaque"
                    },
                ),
                (
                    "ptr_conn",
                    if surface.ptr_display.is_some() {
                        "separate"
                    } else {
                        "shared"
                    },
                ),
                ("root", &format!("{}x{}", root.0, root.1)),
                ("x11_outputs", &surface.monitor_rects.len().to_string()),
            ],
        );
        Ok(surface)
    }

    /// Create, shape and map parked windows until there are `count`.
    fn grow(&mut self, count: usize) -> Result<(), CaptureError> {
        let raw = self.display.as_ptr();
        while self.windows.len() < count {
            // SAFETY: `raw` is live and `self.pixel` belongs to it; the new
            // window is created on it.
            unsafe {
                let win = OverlayWindow::default_visual(PARK.x, PARK.y, 1, 1)
                    .background(self.pixel)
                    .border(self.pixel)
                    .create(raw, "mark")?
                    .window;
                self.input_passthrough &= shape_input_empty(raw, win);
                XMapWindow(raw, win);
                self.windows.push(win);
                self.placed.push(None);
            }
        }
        Ok(())
    }

    /// True when every window has an empty input shape.
    pub fn input_passthrough(&self) -> bool {
        self.input_passthrough
    }

    /// True when pointer samples use a connection that never configures windows.
    pub fn has_separate_pointer_conn(&self) -> bool {
        self.ptr_display.is_some()
    }

    /// Root pointer and Button1, on the quiet connection when there is one.
    pub fn query_pointer(&self) -> Option<(i32, i32, bool)> {
        self.ptr_display
            .as_ref()
            .unwrap_or(&self.display)
            .pointer_state()
            .map(|p| (p.x, p.y, p.button1))
    }

    /// X11 root size (for diag).
    pub fn root_size(&self) -> Option<(i32, i32)> {
        Some(self.root)
    }

    /// Xinerama outputs, cached at open.
    pub fn virtual_rects(&self) -> Vec<DesktopRect> {
        self.monitor_rects.clone()
    }
}

impl MarkSurface for X11MarkSurface {
    fn set_rects(&mut self, rects: &[DesktopRect]) {
        if rects.is_empty() && self.shown == 0 {
            // Already parked: no round-trip, which would hitch overlay buttons
            // every frame under a fullscreen XWayland game.
            return;
        }
        let _ = self.grow(rects.len());
        let raw = self.display.as_ptr();
        let from_hidden = self.shown == 0;
        let count = rects.len().min(self.windows.len());
        // SAFETY: `raw` is live and every window in `self.windows` was created on it.
        unsafe {
            for (i, rect) in rects.iter().take(count).enumerate() {
                if self.placed[i] != Some(*rect) {
                    configure(raw, self.windows[i], *rect);
                    self.placed[i] = Some(*rect);
                }
            }
            for i in count..self.shown {
                configure(raw, self.windows[i], PARK);
                self.placed[i] = None;
            }
            if from_hidden {
                // Parked windows sit at the bottom of the stack. Raise once when
                // showing, not on every rubber-band move.
                for &win in &self.windows[..count] {
                    XRaiseWindow(raw, win);
                }
            }
            XFlush(raw);
            drain_x_events(raw);
        }
        self.shown = count;
    }

    fn backend(&self) -> &'static str {
        "x11"
    }
}

impl Drop for X11MarkSurface {
    fn drop(&mut self) {
        sqyre_ports::mark_site("marks:drop:start");
        // Destroy windows without XFlush (avoids multi-second stalls under a busy
        // fullscreen XWayland client). The connections then close on a helper
        // thread: leaking their client slots every open/drop cycle hits "Maximum
        // number of clients reached" and then the run's XTest input cannot connect.
        // SAFETY: the windows were created on `self.display`, still open here.
        unsafe {
            for &win in &self.windows {
                XDestroyWindow(self.display.as_ptr(), win);
            }
        }
        sqyre_ports::mark_site("marks:drop:done");
    }
}

/// # Safety
/// `display` is a live, non-null Xlib connection and `screen` is valid on it.
unsafe fn alloc_stroke_pixel(
    display: *mut Display,
    screen: c_int,
) -> Result<c_ulong, CaptureError> {
    // SAFETY: caller guarantees live `display` and a valid `screen`; `color` is a
    // stack local that outlives the `XAllocColor` call writing into it.
    unsafe {
        let mut color = XColor {
            pixel: 0,
            red: u16::from(STROKE_R) << 8,
            green: u16::from(STROKE_G) << 8,
            blue: u16::from(STROKE_B) << 8,
            flags: 0,
            pad: 0,
        };
        let cmap = XDefaultColormap(display, screen);
        if XAllocColor(display, cmap, &mut color) == 0 {
            return Err(CaptureError::X11 {
                op: "XAllocColor",
                detail: "marks".into(),
            });
        }
        Ok(color.pixel)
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

#[cfg(test)]
mod tests {
    use super::X11MarkSurface;

    #[test]
    fn open_or_skip() {
        let _ = X11MarkSurface::open(4);
    }
}
