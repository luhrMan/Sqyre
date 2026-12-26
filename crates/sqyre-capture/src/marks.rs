//! Marks on the desktop: solid gold rectangles.
//!
//! Each platform draws them with one [`MarkSurface`]
//! (`crate::platform_marks::OsMarkSurface`); the overlay decides which
//! rectangles to show.

use sqyre_ports::DesktopRect;

pub use crate::platform_marks::OsMarkSurface;

/// The gold every mark and the selection cover are drawn in.
pub(crate) const STROKE_R: u8 = 255;
pub(crate) const STROKE_G: u8 = 200;
pub(crate) const STROKE_B: u8 = 0;

/// A pool of solid-color, click-through, topmost rectangles.
pub trait MarkSurface {
    /// Show exactly `rects`, growing the pool as needed and hiding the rest.
    /// Cheap when nothing is shown and `rects` is empty, so callers may clear
    /// every frame.
    fn set_rects(&mut self, rects: &[DesktopRect]);

    /// The backend's name, for logs.
    fn backend(&self) -> &'static str;
}
