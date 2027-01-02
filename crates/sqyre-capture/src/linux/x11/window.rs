//! Builder for the override-redirect windows Sqyre lays over the desktop:
//! selection grab and covers, outline edges, point markers, overlay buttons.
//!
//! Each setter fills one `XSetWindowAttributes` field together with its
//! value-mask bit, so a field can no longer be set without being sent (or
//! sent without being set).

use crate::error::CaptureError;
use crate::linux::session::LinuxSessionInfo;
use crate::marks::premultiplied;
use sqyre_domain::Rgb;
use std::os::raw::{c_int, c_long, c_uint, c_ulong};
use x11::xlib::{
    AllocNone, CWBackPixel, CWBackingStore, CWBorderPixel, CWColormap, CWEventMask,
    CWOverrideRedirect, Colormap, Display, InputOnly, InputOutput, True, TrueColor, Visual,
    WhenMapped, Window, XAllocColor, XColor, XCreateColormap, XCreateWindow, XDefaultColormap,
    XDefaultDepth, XDefaultRootWindow, XDefaultScreen, XDefaultVisual, XFreeColormap,
    XGetSelectionOwner, XInternAtom, XMatchVisualInfo, XSetWindowAttributes, XVisualInfo,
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

/// `color` as a pixel of `visual`: allocated in the default colormap,
/// else packed from the visual's masks.
///
/// # Safety
/// `display` is live, `screen` valid on it, and `visual` null or a live `Visual`.
pub unsafe fn alloc_pixel(
    display: *mut Display,
    screen: c_int,
    visual: *mut x11::xlib::Visual,
    color: Rgb,
) -> c_ulong {
    // SAFETY: caller guarantees live `display`, valid `screen`, and `visual` null or
    // a live `Visual` (null-checked before deref); `cell` outlives `XAllocColor`.
    unsafe {
        let mut cell = XColor {
            pixel: 0,
            red: u16::from(color.r) << 8,
            green: u16::from(color.g) << 8,
            blue: u16::from(color.b) << 8,
            flags: 0,
            pad: 0,
        };
        let cmap = XDefaultColormap(display, screen);
        if XAllocColor(display, cmap, &mut cell) != 0 {
            return cell.pixel;
        }
        let (rm, gm, bm) = if visual.is_null() {
            (0x00FF_0000, 0x0000_FF00, 0x0000_00FF)
        } else {
            (
                (*visual).red_mask,
                (*visual).green_mask,
                (*visual).blue_mask,
            )
        };
        u64::from(pack_pixel(color.r, color.g, color.b, rm, gm, bm))
    }
}

/// The 32-bit visual whose alpha is blended with what is under a window;
/// `None` without a compositor, where such a window would hide it.
///
/// `_NET_WM_CM_S<n>` ownership is only an X11-compositor signal: a Wayland
/// compositor composites XWayland windows without necessarily claiming it, so
/// the selection alone false-negatives on e.g. COSMIC.
///
/// # Safety
/// `display` is a live Xlib connection.
pub unsafe fn blending_visual(display: *mut Display) -> Option<XVisualInfo> {
    // SAFETY: the caller's contract; the atom name is nul-terminated and a
    // zeroed `XVisualInfo` is a valid out-param.
    unsafe {
        let screen = XDefaultScreen(display);
        let composited = LinuxSessionInfo::detect().is_wayland() || {
            let name = std::ffi::CString::new(format!("_NET_WM_CM_S{screen}")).unwrap_or_default();
            let atom = XInternAtom(display, name.as_ptr(), True);
            atom != 0 && XGetSelectionOwner(display, atom) != 0
        };
        let mut found: XVisualInfo = std::mem::zeroed();
        let matched =
            composited && XMatchVisualInfo(display, screen, 32, TrueColor, &mut found) != 0;
        (matched && !found.visual.is_null()).then_some(found)
    }
}

/// `color` at `alpha` as a premultiplied pixel of a 32-bit `visual`.
///
/// # Safety
/// `visual` is null or a live `Visual`.
pub(crate) unsafe fn argb_pixel(visual: *mut Visual, color: Rgb, alpha: u8) -> c_ulong {
    let (rm, gm, bm) = if visual.is_null() {
        (0x00FF_0000, 0x0000_FF00, 0x0000_00FF)
    } else {
        // SAFETY: the caller's contract; null was checked.
        unsafe {
            (
                (*visual).red_mask,
                (*visual).green_mask,
                (*visual).blue_mask,
            )
        }
    };
    let [r, g, b] = premultiplied(color, alpha);
    // Common 32-bit TrueColor: alpha in the remaining high bits.
    let alpha_mask = !(rm | gm | bm) & 0xFFFF_FFFF;
    u64::from(pack_pixel(r, g, b, rm, gm, bm) | place_channel(alpha, alpha_mask))
}

/// `r`, `g`, `b` placed at a visual's channel masks.
pub(crate) fn pack_pixel(
    r: u8,
    g: u8,
    b: u8,
    red_mask: u64,
    green_mask: u64,
    blue_mask: u64,
) -> u32 {
    place_channel(r, red_mask) | place_channel(g, green_mask) | place_channel(b, blue_mask)
}

fn place_channel(value: u8, mask: u64) -> u32 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    (u32::from(value) << shift) & mask as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_pixel_truecolor_888() {
        let p = pack_pixel(0xab, 0xcd, 0xef, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF);
        assert_eq!(p, 0x00AB_CDEF);
        assert_eq!(p.to_le_bytes(), [0xEF, 0xCD, 0xAB, 0x00]);
    }

    #[test]
    fn an_argb_stroke_is_premultiplied() {
        let color = Rgb::new(255, 200, 0);
        // SAFETY: a null visual is allowed.
        let pixel = |alpha| unsafe { argb_pixel(std::ptr::null_mut(), color, alpha) };
        assert_eq!(pixel(255), 0xFFFF_C800);
        assert_eq!(pixel(90), 0x5A5A_4600);
    }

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
