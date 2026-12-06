//! Read-only screen source for UI previews (coordinate tooltips, editor previews).

use image::RgbaImage;

use crate::{CaptureError, DesktopRect};

/// Shared, thread-safe frame source the UI crops previews from.
///
/// Implemented by the native shell over the process-wide capturer. Unlike
/// [`crate::ScreenCapturer`] it takes `&self` so one session serves the UI
/// thread and preview worker threads.
pub trait PreviewCapturer: Send + Sync {
    /// Virtual-desktop bounds previews are clamped to.
    fn virtual_bounds(&self) -> Result<DesktopRect, CaptureError>;
    /// Crop `rect` from the latest frame; `fresh` waits for a newer compositor
    /// frame on caching backends.
    fn capture_rect(&self, rect: DesktopRect, fresh: bool) -> Result<RgbaImage, CaptureError>;
    /// The backing session ended (portal stream closed); reopen it.
    fn is_dead(&self) -> bool;
    /// Bumps when every frame previews read is replaced wholesale (Android's
    /// saved backdrop), so cached previews must be dropped. Constant elsewhere.
    fn frame_generation(&self) -> u64 {
        0
    }
}
