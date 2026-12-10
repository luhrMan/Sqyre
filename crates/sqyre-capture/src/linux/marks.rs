//! The Linux [`MarkSurface`]: layer-shell surfaces where the compositor offers
//! them, else X11 windows (X11, or XWayland on a compositor without layer-shell).

use crate::linux::session::LinuxSessionInfo;
use crate::linux::wayland::layer_shell_surface_works;
use crate::linux::wayland::marks::LayerMarkSurface;
use crate::linux::x11::marks::X11MarkSurface;
use crate::marks::MarkSurface;
use crate::CaptureError;
use sqyre_ports::DesktopRect;

pub enum OsMarkSurface {
    X11(Box<X11MarkSurface>),
    Layer(Box<LayerMarkSurface>),
}

impl OsMarkSurface {
    /// The session's surface with `count` rectangles created up front.
    pub fn open(count: usize) -> Result<Self, CaptureError> {
        let session = LinuxSessionInfo::detect();
        if session.has_wayland && layer_shell_surface_works().is_ok() {
            match LayerMarkSurface::open(count) {
                Ok(layer) => return Ok(Self::Layer(Box::new(layer))),
                Err(e) => {
                    sqyre_ports::cap_log(
                        "OUTLINE",
                        "layer-fail",
                        &format!("falling back to X11: {e}"),
                    );
                }
            }
        }
        Self::open_x11(count)
    }

    /// X11 windows, whatever the session.
    pub fn open_x11(count: usize) -> Result<Self, CaptureError> {
        X11MarkSurface::open(count).map(|s| Self::X11(Box::new(s)))
    }

    /// Point markers stay X11 windows until the layer surface takes them.
    pub fn open_for_markers() -> Result<Self, CaptureError> {
        Self::open_x11(0)
    }

    pub fn input_passthrough(&self) -> bool {
        match self {
            Self::X11(s) => s.input_passthrough(),
            Self::Layer(s) => s.input_passthrough(),
        }
    }

    pub fn has_separate_pointer_conn(&self) -> bool {
        match self {
            Self::X11(s) => s.has_separate_pointer_conn(),
            Self::Layer(s) => s.has_separate_pointer_conn(),
        }
    }

    pub fn query_pointer(&self) -> Option<(i32, i32, bool)> {
        match self {
            Self::X11(s) => s.query_pointer(),
            Self::Layer(s) => s.query_pointer(),
        }
    }

    pub fn root_size(&self) -> Option<(i32, i32)> {
        match self {
            Self::X11(s) => s.root_size(),
            Self::Layer(s) => s.root_size(),
        }
    }

    pub fn virtual_rects(&self) -> Vec<DesktopRect> {
        match self {
            Self::X11(s) => s.virtual_rects(),
            Self::Layer(s) => s.virtual_rects(),
        }
    }
}

impl MarkSurface for OsMarkSurface {
    fn set_rects(&mut self, rects: &[DesktopRect]) {
        match self {
            Self::X11(s) => s.set_rects(rects),
            Self::Layer(s) => s.set_rects(rects),
        }
    }

    fn backend(&self) -> &'static str {
        match self {
            Self::X11(s) => s.backend(),
            Self::Layer(s) => s.backend(),
        }
    }
}
