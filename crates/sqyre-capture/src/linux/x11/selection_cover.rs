//! Fullscreen mouse-owning selection cover (X11 override-redirect).
//!
//! Used on GNOME/Wayland while Point / Color / SearchArea recording is armed so
//! pointer events land on our window instead of an XWayland game.
//!
//! An ARGB (or low-opacity) window that blocks clicks and paints an opaque gold
//! rubber-band itself: separate edge windows would sit above the cover and can
//! steal ButtonRelease on XWayland.

use crate::linux::x11::display::XDisplay;
use crate::linux::x11::grab::apply_x_event;
use crate::linux::x11::window::{alloc_stroke_pixel, pack_pixel, OverlayWindow};
use crate::marks::{STROKE_B, STROKE_G, STROKE_R};
use crate::selection_grab::GrabPoll;
use crate::CaptureError;
use sqyre_ports::outline_geometry::{edge_placements, outline_should_clear};
use sqyre_ports::DesktopRect;
use std::ffi::CString;
use std::os::raw::{c_uint, c_ulong};
use std::ptr;
use x11::xlib::{
    ButtonPressMask, ButtonReleaseMask, CurrentTime, Display, Expose, ExposureMask, False,
    KeyPressMask, PointerMotionMask, PropModeReplace, RevertToParent, TrueColor, Window,
    XChangeProperty, XClearArea, XClearWindow, XCreateFontCursor, XCreateGC, XDefaultDepth,
    XDefaultScreen, XDefaultVisual, XDefineCursor, XDestroyWindow, XEvent, XFillRectangle, XFlush,
    XFreeColormap, XFreeCursor, XFreeGC, XInternAtom, XMapRaised, XMatchVisualInfo, XNextEvent,
    XPending, XSelectInput, XSetForeground, XSetInputFocus, XUnmapWindow, XVisualInfo, XA_CARDINAL,
};

/// X11 cursorfont crosshair (`X11/cursorfont.h`).
const XC_CROSSHAIR: c_uint = 34;

/// Fullscreen selection cover that owns pointer/Esc while recording is armed.
pub struct SelectionCover {
    /// Closed after `Drop` frees the X resources created on it.
    display: XDisplay,
    window: Window,
    gc: x11::xlib::GC,
    cursor: u64,
    colormap: c_ulong,
    bounds: DesktopRect,
    last_pos: (i32, i32),
    gold_pixel: c_ulong,
    last_rect: Option<DesktopRect>,
    needs_paint: bool,
    cached_rects: Vec<DesktopRect>,
}

// SAFETY: the GC pointer is created on `display` and owned exclusively by this
// struct; it is only touched from `&mut self` / `Drop`, never from two threads.
unsafe impl Send for SelectionCover {}

impl SelectionCover {
    /// Map a click-blocking cover over the virtual desktop.
    ///
    /// Prefers a 32-bit ARGB window so the gold rubber-band is opaque while the
    /// rest stays transparent. Falls back to a low-opacity InputOutput cover.
    pub fn open() -> Result<Self, CaptureError> {
        sqyre_ports::diag::mark_site("snapshot:input_cover");
        let bounds = input_cover_bounds()?;
        let display = XDisplay::open()?;
        // SAFETY: `display` is live; failure paths free what they created and
        // dropping `display` closes it.
        unsafe { map_input_overlay(display, bounds) }
    }

    /// Xinerama outputs cached when the cover opened.
    pub fn virtual_rects(&self) -> Vec<DesktopRect> {
        if self.cached_rects.is_empty() {
            vec![self.bounds]
        } else {
            self.cached_rects.clone()
        }
    }

    /// Paint or clear the gold rubber-band in window-local coordinates.
    pub fn set_rect(&mut self, left: i32, top: i32, right: i32, bottom: i32) {
        let rect = DesktopRect::from_corners(left, top, right, bottom);
        if outline_should_clear(rect) {
            self.clear_rect();
            return;
        }
        if self.last_rect == Some(rect) && !self.needs_paint {
            return;
        }
        self.paint(Some(rect));
        self.last_rect = Some(rect);
        self.needs_paint = false;
    }

    /// Show no selection stroke.
    pub fn clear_rect(&mut self) {
        if self.last_rect.is_none() && !self.needs_paint {
            return;
        }
        self.paint(None);
        self.last_rect = None;
        self.needs_paint = false;
    }

    /// Drain motion / click / Esc from this cover (UI thread).
    pub fn poll(&mut self) -> GrabPoll {
        let mut out = GrabPoll {
            x: self.last_pos.0,
            y: self.last_pos.1,
            ..GrabPoll::default()
        };
        // SAFETY: live display; events are stack-local.
        unsafe {
            while XPending(self.display.as_ptr()) != 0 {
                let mut event: XEvent = std::mem::zeroed();
                XNextEvent(self.display.as_ptr(), &mut event);
                apply_x_event(self.display.as_ptr(), &event, &mut out, &mut self.last_pos);
                if event.get_type() == Expose {
                    self.needs_paint = true;
                }
            }
        }
        // Expose: refill from the background (cheap) then redraw gold.
        if self.needs_paint {
            self.repaint_from_background();
            self.needs_paint = false;
        }
        out.x = self.last_pos.0;
        out.y = self.last_pos.1;
        out
    }

    /// Fills `rect`'s edges with gold.
    ///
    /// # Safety
    /// The display, window and GC are live.
    unsafe fn fill_gold_edges(&self, rect: DesktopRect) {
        // SAFETY: the caller's contract.
        unsafe {
            XSetForeground(self.display.as_ptr(), self.gc, self.gold_pixel);
            for (x, y, ew, eh) in window_local_edges(self.bounds, rect) {
                XFillRectangle(self.display.as_ptr(), self.window, self.gc, x, y, ew, eh);
            }
        }
    }

    /// Redraw via `XClearWindow` (translucent black) + gold edges.
    fn repaint_from_background(&mut self) {
        if self.window == 0 || self.gc.is_null() {
            return;
        }
        // SAFETY: live display/window/GC.
        unsafe {
            XClearWindow(self.display.as_ptr(), self.window);
            if let Some(rect) = self.last_rect {
                self.fill_gold_edges(rect);
            }
            XFlush(self.display.as_ptr());
        }
    }

    /// Clear the prior edges back to the see-through background, then draw
    /// `rect`'s gold ones.
    fn paint(&mut self, rect: Option<DesktopRect>) {
        if self.window == 0 || self.gc.is_null() {
            return;
        }
        let t0 = std::time::Instant::now();
        // SAFETY: display/window/GC are live.
        unsafe {
            if let Some(prev) = self.last_rect {
                for (x, y, ew, eh) in window_local_edges(self.bounds, prev) {
                    XClearArea(self.display.as_ptr(), self.window, x, y, ew, eh, False);
                }
            }
            if let Some(rect) = rect {
                self.fill_gold_edges(rect);
            }
            XFlush(self.display.as_ptr());
        }
        let ms = t0.elapsed().as_millis();
        if ms >= 32 {
            sqyre_ports::diag::note(&format!(
                "snapshot paint slow ms={ms} edges={}",
                rect.is_some()
            ));
        }
    }
}

impl Drop for SelectionCover {
    fn drop(&mut self) {
        sqyre_ports::diag::mark_site("snapshot:drop:start");
        let t0 = std::time::Instant::now();
        let display = self.display.as_ptr();
        // SAFETY: destroy only resources we created on `display`, which stays
        // open until the field drops (closing it unmaps the cover mid-session).
        unsafe {
            if self.window != 0 {
                XUnmapWindow(display, self.window);
                XDestroyWindow(display, self.window);
            }
            if !self.gc.is_null() {
                XFreeGC(display, self.gc);
            }
            if self.colormap != 0 {
                XFreeColormap(display, self.colormap);
            }
            if self.cursor != 0 {
                XFreeCursor(display, self.cursor);
            }
        }
        sqyre_ports::diag::cap_log(
            "SNAPSHOT",
            "drop",
            &format!("ms={}", t0.elapsed().as_millis()),
        );
        sqyre_ports::diag::mark_site("snapshot:drop:done");
    }
}

/// Full virtual-desktop bounds for the selection cover.
///
/// Prefer [`crate::preferred_monitor_rects`] (X11-enriched) over portal
/// `virtual_bounds`: a partial ScreenCast share must not shrink the cover to one
/// output — that blocks search-area / point picks on unshared monitors.
fn input_cover_bounds() -> Result<DesktopRect, CaptureError> {
    let preferred = crate::preferred_monitor_rects();
    let preferred_u = DesktopRect::union_all(preferred.iter().copied());
    let portal_b = crate::shared_capturer_nonblocking()
        .ok()
        .and_then(|c| c.virtual_bounds_ref().ok())
        .filter(|b| b.w > 0 && b.h > 0);
    if let Some(b) = preferred_u {
        return Ok(b);
    }
    if let Some(b) = portal_b {
        return Ok(b);
    }
    Err(CaptureError::Message(
        "no monitor rects for selection cover".into(),
    ))
}

/// Low opacity used only when a 32-bit ARGB visual is unavailable.
const INPUT_COVER_OPACITY_FALLBACK: f32 = 0.02;

unsafe fn map_input_overlay(
    x_display: XDisplay,
    bounds: DesktopRect,
) -> Result<SelectionCover, CaptureError> {
    let display = x_display.as_ptr();
    // SAFETY: `display` is live (owned by `x_display`); zeroed `vinfo` is valid
    // POD, and every created resource is freed on failure paths.
    unsafe {
        let screen = XDefaultScreen(display);
        let width = bounds.w.max(1) as c_uint;
        let height = bounds.h.max(1) as c_uint;

        let mut vinfo: XVisualInfo = std::mem::zeroed();
        let argb = XMatchVisualInfo(display, screen, 32, TrueColor, &mut vinfo) != 0;

        let events =
            ButtonPressMask | ButtonReleaseMask | PointerMotionMask | KeyPressMask | ExposureMask;
        let (created, visual, depth, gold_pixel) = if argb {
            let created =
                OverlayWindow::argb(bounds.x, bounds.y, width, height, vinfo.visual, vinfo.depth)
                    .backing_store()
                    .events(events)
                    .create(display, "ARGB selection cover")?;
            let gold = alloc_argb_stroke_pixel(vinfo.visual);
            (created, vinfo.visual, vinfo.depth, gold)
        } else {
            let created = OverlayWindow::default_visual(bounds.x, bounds.y, width, height)
                .background(0)
                .border(0)
                .backing_store()
                .events(events)
                .create(display, "selection cover")?;
            set_window_opacity(display, created.window, INPUT_COVER_OPACITY_FALLBACK);
            let visual = XDefaultVisual(display, screen);
            let gold = alloc_stroke_pixel(display, screen, visual);
            (created, visual, XDefaultDepth(display, screen), gold)
        };
        let (window, colormap) = (created.window, created.colormap);

        let gc = XCreateGC(display, window, 0, ptr::null_mut());
        if gc.is_null() {
            XDestroyWindow(display, window);
            if colormap != 0 {
                XFreeColormap(display, colormap);
            }
            return Err(CaptureError::Message(
                "XCreateGC failed for selection cover".into(),
            ));
        }

        XSelectInput(
            display,
            window,
            ButtonPressMask | ButtonReleaseMask | PointerMotionMask | KeyPressMask | ExposureMask,
        );
        let screen_w = x11::xlib::XDisplayWidth(display, screen);
        let screen_h = x11::xlib::XDisplayHeight(display, screen);
        let cached_rects = crate::linux::x11::capture::xinerama_monitor_rects_on(
            display,
            DesktopRect {
                x: 0,
                y: 0,
                w: screen_w,
                h: screen_h,
            },
        );
        let cursor = XCreateFontCursor(display, XC_CROSSHAIR);
        XDefineCursor(display, window, cursor);
        XMapRaised(display, window);
        XClearWindow(display, window);
        let _ = XSetInputFocus(display, window, RevertToParent, CurrentTime);
        XFlush(display);

        let mode = if argb { "argb" } else { "opacity" };
        sqyre_ports::diag::event_log(
            "SQYRE_SNAPSHOT",
            &[
                ("op", "input_cover"),
                ("mode", mode),
                (
                    "size",
                    &format!("{}x{}+{}+{}", width, height, bounds.x, bounds.y),
                ),
                ("depth", &depth.to_string()),
            ],
        );
        sqyre_ports::diag::mark_site("snapshot:ready");

        let _ = visual; // used above for gold / create
        Ok(SelectionCover {
            display: x_display,
            window,
            gc,
            cursor,
            colormap,
            bounds,
            last_pos: (bounds.x, bounds.y),
            gold_pixel,
            last_rect: None,
            needs_paint: false,
            cached_rects,
        })
    }
}

unsafe fn set_window_opacity(display: *mut Display, window: Window, opacity: f32) {
    // SAFETY: caller guarantees live `display` and `window` created on it; `name`
    // and `value` outlive the `XInternAtom`/`XChangeProperty` calls reading them.
    unsafe {
        let name = CString::new("_NET_WM_WINDOW_OPACITY").expect("atom name");
        let atom = XInternAtom(display, name.as_ptr(), False);
        if atom == 0 {
            return;
        }
        // Format-32 property data is read by Xlib as C `long`s, not `u32`s.
        let value = (((opacity.clamp(0.0, 1.0) as f64) * (u32::MAX as f64)) as u32) as c_ulong;
        XChangeProperty(
            display,
            window,
            atom,
            XA_CARDINAL,
            32,
            PropModeReplace,
            (&raw const value).cast::<u8>(),
            1,
        );
    }
}

unsafe fn alloc_argb_stroke_pixel(visual: *mut x11::xlib::Visual) -> c_ulong {
    // SAFETY: caller guarantees `visual` is null or points to a live Xlib `Visual`;
    // it is null-checked before the mask fields are read.
    unsafe {
        let (rm, gm, bm) = if visual.is_null() {
            (0x00FF_0000, 0x0000_FF00, 0x0000_00FF)
        } else {
            (
                (*visual).red_mask,
                (*visual).green_mask,
                (*visual).blue_mask,
            )
        };
        let rgb = pack_pixel(STROKE_R, STROKE_G, STROKE_B, rm, gm, bm);
        // Common 32-bit TrueColor: alpha in the remaining high bits.
        let used = rm | gm | bm;
        let alpha_mask = (!used) & 0xFFFF_FFFF;
        u64::from(rgb | alpha_mask as u32)
    }
}

fn window_local_edges(bounds: DesktopRect, rect: DesktopRect) -> Vec<(i32, i32, c_uint, c_uint)> {
    edge_placements(rect)
        .into_iter()
        .filter_map(|r| {
            clip_to_window(r.x - bounds.x, r.y - bounds.y, r.w, r.h, bounds.w, bounds.h)
        })
        .collect()
}

fn clip_to_window(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    max_w: i32,
    max_h: i32,
) -> Option<(i32, i32, c_uint, c_uint)> {
    let right = x.saturating_add(w).min(max_w);
    let bottom = y.saturating_add(h).min(max_h);
    let left = x.max(0);
    let top = y.max(0);
    if right <= left || bottom <= top {
        return None;
    }
    Some((
        left,
        top,
        (right - left) as c_uint,
        (bottom - top) as c_uint,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_to_window_keeps_visible_gold_bars() {
        let clipped = clip_to_window(-2, 10, 8, 2, 100, 50);
        assert_eq!(clipped, Some((0, 10, 6, 2)));
        assert!(clip_to_window(120, 0, 10, 2, 100, 50).is_none());
    }

    #[test]
    fn window_local_edges_offset_by_bounds() {
        let bounds = DesktopRect {
            x: 1920,
            y: 0,
            w: 2560,
            h: 1440,
        };
        let rect = DesktopRect::from_corners(2000, 100, 2200, 300);
        let edges = window_local_edges(bounds, rect);
        assert_eq!(edges[0], (80, 100, 200, 2));
        assert_eq!(edges[2], (80, 102, 2, 196));
    }
}
