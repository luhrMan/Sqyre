//! Desktop marks and the selection grab over the capture crate,
//! for `sqyre-overlay`'s marks/recording hosts.
//!
//! The platform windows stay capture's: this module is the one seam
//! the overlay hosts reach them through. The overlay copies the
//! *policy* (which rectangles to show, when the grab owns input);
//! these types only draw rectangles and own the pointer grab.

#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_domain::Rgb;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_ports::outline_geometry::MarkFill;
use sqyre_ports::{CaptureError, DesktopRect};

fn backend_error(op: &'static str, e: sqyre_capture::CaptureError) -> CaptureError {
    CaptureError::Backend {
        op,
        source: std::sync::Arc::new(e),
    }
}

/// One drained grab sample: pointer motion and button edges since the
/// previous poll (the kept grab's `GrabPoll`, field for field).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct GrabSample {
    /// Absolute virtual-desktop pointer position.
    pub x: i32,
    pub y: i32,
    /// True when the pointer moved (or was sampled) since the last poll.
    pub moved: bool,
    /// Left presses observed since the last poll.
    pub left_clicks: u32,
    /// Left releases observed since the last poll.
    pub left_releases: u32,
    /// True when Escape was pressed.
    pub escape: bool,
}

impl From<sqyre_capture::GrabPoll> for GrabSample {
    fn from(p: sqyre_capture::GrabPoll) -> Self {
        Self {
            x: p.x,
            y: p.y,
            moved: p.moved,
            left_clicks: p.left_clicks,
            left_releases: p.left_releases,
            escape: p.escape,
        }
    }
}

/// The fullscreen mouse-owning selection grab, over capture's.
pub struct SelectionGrab {
    inner: sqyre_capture::SelectionGrab,
}

impl SelectionGrab {
    /// Open the grab windows (not yet armed).
    pub fn open() -> Result<Self, CaptureError> {
        sqyre_capture::SelectionGrab::open()
            .map(|inner| Self { inner })
            .map_err(|e| backend_error("open selection grab", e))
    }

    /// Take the pointer (and Esc) for the selection.
    pub fn arm(&mut self) -> Result<(), CaptureError> {
        self.inner
            .arm()
            .map_err(|e| backend_error("arm selection grab", e))
    }

    /// Whether the grab currently owns input.
    pub fn is_armed(&mut self) -> bool {
        self.inner.is_armed()
    }

    /// Give the pointer back.
    pub fn disarm(&mut self) {
        self.inner.disarm();
    }

    /// Drain pointer motion and button edges since the last poll.
    pub fn poll(&mut self) -> GrabSample {
        self.inner.poll().into()
    }
}

/// A pool of one-colour, click-through, topmost rectangles (one surface per
/// session on capture), over its `OsMarkSurface`.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub struct MarkPool {
    inner: sqyre_capture::OsMarkSurface,
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
impl MarkPool {
    /// Open the session surface with `count` rectangles created up front.
    pub fn open(count: usize, fill: MarkFill, color: Rgb) -> Result<Self, CaptureError> {
        sqyre_capture::OsMarkSurface::open(count, fill, color)
            .map(|inner| Self { inner })
            .map_err(|e| backend_error("open marks surface", e))
    }

    /// Show exactly `rects`, growing the pool as needed.
    pub fn set_rects(&mut self, rects: &[DesktopRect]) {
        self.inner.set_rects(rects);
    }

    /// The backend's name, for logs.
    pub fn backend(&self) -> &'static str {
        self.inner.backend()
    }

    /// Monitor rectangles the surface knows (the rubber-band clamp's
    /// desktop bounds), when it can tell.
    #[cfg(target_os = "linux")]
    pub fn virtual_rects(&self) -> Vec<DesktopRect> {
        self.inner.virtual_rects()
    }
}

/// The Wayland input cover: a translucent surface owning pointer events
/// while a selection is picked, over capture's `SelectionCover` (Linux only,
/// as there).
#[cfg(target_os = "linux")]
pub struct InputCover {
    inner: sqyre_capture::SelectionCover,
}

/// Why the input cover did not open: a retryable miss (try again next
/// frame) or a hard failure, as the kept cover judges it.
#[cfg(target_os = "linux")]
#[derive(Debug)]
pub enum CoverOpenError {
    /// Worth retrying on a later frame.
    Retryable,
    /// The cover is unavailable.
    Failed(CaptureError),
}

#[cfg(target_os = "linux")]
impl std::fmt::Display for CoverOpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Retryable => write!(f, "input cover not ready yet"),
            Self::Failed(e) => write!(f, "{e}"),
        }
    }
}

#[cfg(target_os = "linux")]
impl std::error::Error for CoverOpenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Retryable => None,
            Self::Failed(e) => Some(e),
        }
    }
}

#[cfg(target_os = "linux")]
impl InputCover {
    /// Open the translucent input cover, with its rubber-band in `color`.
    pub fn open_input_cover(color: Rgb) -> Result<Self, CoverOpenError> {
        sqyre_capture::SelectionCover::open(color)
            .map(|inner| Self { inner })
            .map_err(|e| {
                if e.is_retryable() {
                    CoverOpenError::Retryable
                } else {
                    CoverOpenError::Failed(backend_error("open input cover", e))
                }
            })
    }

    /// Show the rubber-band for absolute desktop corners.
    pub fn set_rect(&mut self, left: i32, top: i32, right: i32, bottom: i32) {
        self.inner.set_rect(left, top, right, bottom);
    }

    /// Hide the rubber-band.
    pub fn clear_rect(&mut self) {
        self.inner.clear_rect();
    }

    /// Drain pointer motion and button edges since the last poll.
    pub fn poll(&mut self) -> GrabSample {
        self.inner.poll().into()
    }

    /// The cover bounds, when it can tell.
    pub fn virtual_rects(&self) -> Vec<DesktopRect> {
        self.inner.virtual_rects()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grab_sample_maps_field_for_field() {
        let kept = sqyre_capture::GrabPoll {
            x: 3,
            y: -4,
            moved: true,
            left_clicks: 2,
            left_releases: 1,
            escape: true,
        };
        assert_eq!(
            GrabSample::from(kept),
            GrabSample {
                x: 3,
                y: -4,
                moved: true,
                left_clicks: 2,
                left_releases: 1,
                escape: true,
            }
        );
        assert_eq!(
            GrabSample::default(),
            GrabSample::from(sqyre_capture::GrabPoll::default())
        );
    }
}
