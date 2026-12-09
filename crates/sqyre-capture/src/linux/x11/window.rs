//! Builder for the override-redirect windows Sqyre lays over the desktop:
//! selection grab and covers, outline edges, point markers, overlay buttons.
//!
//! Each setter fills one `XSetWindowAttributes` field together with its
//! value-mask bit, so a field can no longer be set without being sent (or
//! sent without being set).

use crate::error::CaptureError;
use std::os::raw::{c_int, c_long, c_uint, c_ulong};
use x11::xlib::{
    AllocNone, CWBackPixel, CWBackingStore, CWBorderPixel, CWColormap, CWEventMask,
    CWOverrideRedirect, Colormap, Display, InputOnly, InputOutput, True, Visual, WhenMapped,
    Window, XCreateColormap, XCreateWindow, XDefaultDepth, XDefaultRootWindow, XDefaultScreen,
    XDefaultVisual, XFreeColormap, XSetWindowAttributes,
};

/// Which kind of window, and with what visual.
#[derive(Clone, Copy)]
enum Class {
    /// Receives input, never drawn.
    InputOnly,
    /// Drawn with the screen's default visual and depth.
    DefaultVisual,
    /// Drawn with a 32-bit ARGB visual, on its own colormap.
    Argb { visual: *mut Visual, depth: c_int },
}

/// An override-redirect child of the root window, ready to [`create`](Self::create).
pub struct OverlayWindow {
    x: c_int,
    y: c_int,
    width: c_uint,
    height: c_uint,
    class: Class,
    attrs: XSetWindowAttributes,
    mask: c_ulong,
}

/// A created window and, for ARGB windows, the colormap the caller now owns
/// (free it with `XFreeColormap` after destroying the window; `0` otherwise).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreatedWindow {
    pub window: Window,
    pub colormap: Colormap,
}

impl OverlayWindow {
    fn new(x: c_int, y: c_int, width: c_uint, height: c_uint, class: Class) -> Self {
        // SAFETY: `XSetWindowAttributes` is plain C data; all-zero is valid.
        let mut attrs: XSetWindowAttributes = unsafe { std::mem::zeroed() };
        attrs.override_redirect = True;
        Self {
            x,
            y,
            width: width.max(1),
            height: height.max(1),
            class,
            attrs,
            mask: CWOverrideRedirect,
        }
    }

    /// An input-only window (never drawn).
    pub fn input_only(x: c_int, y: c_int, width: c_uint, height: c_uint) -> Self {
        Self::new(x, y, width, height, Class::InputOnly)
    }

    /// A drawn window on the default screen's visual and depth.
    pub fn default_visual(x: c_int, y: c_int, width: c_uint, height: c_uint) -> Self {
        Self::new(x, y, width, height, Class::DefaultVisual)
    }

    /// A drawn window on a 32-bit ARGB `visual`, with a transparent background
    /// and no border. [`create`](Self::create) makes its colormap.
    pub fn argb(
        x: c_int,
        y: c_int,
        width: c_uint,
        height: c_uint,
        visual: *mut Visual,
        depth: c_int,
    ) -> Self {
        Self::new(x, y, width, height, Class::Argb { visual, depth })
            .background(0)
            .border(0)
    }

    pub fn background(mut self, pixel: c_ulong) -> Self {
        self.attrs.background_pixel = pixel;
        self.mask |= CWBackPixel;
        self
    }

    pub fn border(mut self, pixel: c_ulong) -> Self {
        self.attrs.border_pixel = pixel;
        self.mask |= CWBorderPixel;
        self
    }

    /// Keep contents while mapped, so Expose does not flash the background.
    pub fn backing_store(mut self) -> Self {
        self.attrs.backing_store = WhenMapped;
        self.mask |= CWBackingStore;
        self
    }

    pub fn events(mut self, mask: c_long) -> Self {
        self.attrs.event_mask = mask;
        self.mask |= CWEventMask;
        self
    }

    /// Create the window on `display`'s default root. `what` names it in the
    /// error when the server refuses.
    ///
    /// # Safety
    /// `display` is a live Xlib connection; for [`Self::argb`], `visual` and
    /// `depth` came from that connection.
    pub unsafe fn create(
        mut self,
        display: *mut Display,
        what: &'static str,
    ) -> Result<CreatedWindow, CaptureError> {
        // SAFETY: caller guarantees a live `display` (and an ARGB visual from it);
        // `self.attrs` sets every field named in `self.mask` and outlives the call.
        unsafe {
            let screen = XDefaultScreen(display);
            let root = XDefaultRootWindow(display);
            let (depth, class, visual, colormap) = match self.class {
                Class::InputOnly => (0, InputOnly, std::ptr::null_mut(), 0),
                Class::DefaultVisual => (
                    XDefaultDepth(display, screen),
                    InputOutput,
                    XDefaultVisual(display, screen),
                    0,
                ),
                Class::Argb { visual, depth } => {
                    let colormap = XCreateColormap(display, root, visual, AllocNone);
                    self.attrs.colormap = colormap;
                    self.mask |= CWColormap;
                    (depth, InputOutput, visual, colormap)
                }
            };
            let window = XCreateWindow(
                display,
                root,
                self.x,
                self.y,
                self.width,
                self.height,
                0,
                depth,
                class as c_uint,
                visual,
                self.mask,
                &mut self.attrs,
            );
            if window == 0 {
                if colormap != 0 {
                    XFreeColormap(display, colormap);
                }
                return Err(CaptureError::X11 {
                    op: "XCreateWindow",
                    detail: what.into(),
                });
            }
            Ok(CreatedWindow { window, colormap })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setter_sends_its_field() {
        let w = OverlayWindow::default_visual(1, 2, 0, 5)
            .background(7)
            .border(8)
            .backing_store()
            .events(3);
        assert_eq!((w.width, w.height), (1, 5), "zero sizes become 1");
        assert_eq!(
            w.mask,
            CWOverrideRedirect | CWBackPixel | CWBorderPixel | CWBackingStore | CWEventMask
        );
        assert_eq!(w.attrs.override_redirect, True);
        assert_eq!((w.attrs.background_pixel, w.attrs.border_pixel), (7, 8));
        assert_eq!(w.attrs.backing_store, WhenMapped);
        assert_eq!(w.attrs.event_mask, 3);
    }

    #[test]
    fn argb_is_transparent_and_borderless() {
        let w = OverlayWindow::argb(0, 0, 1, 1, std::ptr::null_mut(), 32);
        assert_eq!(w.mask, CWOverrideRedirect | CWBackPixel | CWBorderPixel);
        assert_eq!((w.attrs.background_pixel, w.attrs.border_pixel), (0, 0));
    }

    #[test]
    fn input_only_sends_only_override_redirect() {
        let w = OverlayWindow::input_only(0, 0, 4, 4);
        assert_eq!(w.mask, CWOverrideRedirect);
    }
}
