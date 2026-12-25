//! Screen capture: the capturer a run reads pixels from, the capture session
//! the shell watches, and the monitor layout.

use crate::{BackendCause, Capture, DesktopRect, Freshness, HeldSpan, Monitor};
use sqyre_domain::Resolution;
use std::time::Duration;
use thiserror::Error;

/// Capture is not broken, only not ready to give out a frame yet: try again
/// on the next look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum NotReady {
    #[error("screen capture is waiting for permission to record the screen")]
    AwaitingPermission,
    #[error("screen capture is starting (waiting for the first frame)")]
    AwaitingFirstFrame,
    #[error("screen capture has no frame yet")]
    NoFrameYet,
    #[error("the screen capture stream ended; it is reopening")]
    StreamRestarting,
}

/// Why pixels could not be captured.
#[derive(Debug, Clone, Error)]
pub enum CaptureError {
    /// The area holds no pixel.
    #[error("the search area {area:?} is empty")]
    EmptyArea { area: DesktopRect },
    /// The area lies wholly off the desktop.
    #[error("the search area {area:?} is outside the desktop")]
    OutsideDesktop { area: DesktopRect },
    /// Not a failure: capture is starting.
    #[error(transparent)]
    NotReady(#[from] NotReady),
    /// This platform or build has no screen capture.
    #[error("screen capture is not supported here")]
    Unsupported,
    /// Android: no frame of another app has been seen since Sqyre opened.
    #[error("no screen saved yet: open the app you automate, then come back to Sqyre")]
    NoSavedScreen,
    /// The capture backend failed; `op` names the step.
    #[error("screen capture failed: {op}")]
    Backend {
        op: &'static str,
        #[source]
        source: BackendCause,
    },
}

impl CaptureError {
    /// Whether capture is only starting, so the caller should look again.
    pub fn is_retryable(&self) -> bool {
        matches!(self, Self::NotReady(_))
    }
}

/// Reads desktop pixels. A run thread holds one, so it is `Send + Sync`;
/// an implementation keeps its own state behind `&self`.
pub trait ScreenCapturer: Send + Sync {
    /// The rectangle covering every monitor.
    fn virtual_bounds(&self) -> Result<DesktopRect, CaptureError>;

    /// The pixels of `rect`, which lies inside [`Self::virtual_bounds`].
    fn capture(&self, rect: DesktopRect, freshness: Freshness) -> Result<Capture, CaptureError>;

    /// Keep the screen coming between captures until the span drops. With no
    /// span held, capture rests soon after the last one asked for a frame.
    fn hold(&self) -> HeldSpan;

    /// Choose how this thread captures until the span drops, for looks that
    /// are never closer together than `closest` (none: it never waits or
    /// repeats). A platform with one way to capture has nothing to choose.
    fn pace(&self, closest: Option<Duration>) -> HeldSpan {
        let _ = closest;
        HeldSpan::none()
    }

    /// Whether captures include Sqyre's overlay buttons. While they do not,
    /// a capture never answers with a frame from before the buttons went.
    fn set_buttons_in_detection(&self, include: bool);
}

/// The pixels of `area`, clamped to the desktop first.
///
/// An empty area, or one wholly off the desktop, is an error. When the
/// desktop's bounds cannot be read the area is captured as it is.
pub fn capture_area(
    capturer: &dyn ScreenCapturer,
    area: DesktopRect,
    freshness: Freshness,
) -> Result<Capture, CaptureError> {
    capturer.capture(clamp_area(area, capturer.virtual_bounds().ok())?, freshness)
}

/// `area` clamped to `bounds`, when the bounds are known.
pub fn clamp_area(
    area: DesktopRect,
    bounds: Option<DesktopRect>,
) -> Result<DesktopRect, CaptureError> {
    if area.is_empty() {
        return Err(CaptureError::EmptyArea { area });
    }
    let Some(bounds) = bounds else {
        return Ok(area);
    };
    let clamped = area.intersection(bounds);
    if clamped.is_empty() {
        return Err(CaptureError::OutsideDesktop { area });
    }
    Ok(clamped)
}

/// Where capture stands, as the shell shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CaptureStatus {
    /// Opening the capturer is under way.
    pub opening: bool,
    /// Opening may block (a permission prompt may show).
    pub open_may_block: bool,
    /// A capturer is open and gives frames.
    pub ready: bool,
    /// The capturer stopped and will not recover without a reopen.
    pub dead: bool,
    /// Screen recording is granted (always true where no grant is asked).
    pub screen_granted: bool,
    /// Input injection is ready.
    pub input_ready: bool,
}

/// Where the shell reads the pointer from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorSource {
    /// The capture session's own pointer (a portal stream's cursor). It is
    /// known only while the stream runs: see [`CaptureSession::hold`].
    Session,
    /// The desktop's pointer.
    Desktop,
}

/// Why capture will not work in this session, before anything is tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SessionWarning {
    #[error("this session has no screen capture Sqyre can use: it needs X11, XWayland, or a portal ScreenCast")]
    NoBackend,
    #[error("this Wayland session has no XWayland: screen capture needs the portal ScreenCast")]
    PortalOnly,
    #[error("on this desktop, screen capture through XWayland fails: build with portal capture for ScreenCast")]
    NeedsPortal,
}

/// The capture session the shell watches and steers. The shell holds one as a value.
pub trait CaptureSession: Send + Sync {
    fn status(&self) -> CaptureStatus;

    /// The pointer, in desktop pixels, when `source` can tell.
    fn cursor(&self, source: CursorSource) -> Option<(i32, i32)>;

    /// What the session already knows will fail.
    fn warning(&self) -> Option<SessionWarning>;

    /// Ask again for the screens to record (the portal's picker).
    fn request_screen_picker(&self);

    /// Forget the recording and input grants this session holds.
    fn revoke_grants(&self);

    /// Wake the stream after the main window hid, so the next frame does not
    /// show it.
    fn nudge_after_ui_hide(&self);

    /// As [`ScreenCapturer::hold`], for whoever follows the session's pointer.
    fn hold(&self) -> HeldSpan;

    /// Frames the stream has delivered so far (a frame-rate diagnostic).
    fn frames_delivered(&self) -> u64;
}

/// The monitors, in slot order, for picking a point's monitor and laying out
/// the shell.
pub trait MonitorLayout: Send + Sync {
    /// Every monitor; the first is slot 1.
    fn monitors(&self) -> Vec<Monitor>;

    /// The first monitor's scale (`dpi / 96`), when known.
    fn primary_scale(&self) -> Option<f64>;

    /// How many monitors to offer: at least one, even with capture down.
    fn count(&self) -> usize {
        self.monitors().len().max(1)
    }

    /// The first monitor's resolution, when there is a monitor.
    fn primary_resolution(&self) -> Option<Resolution> {
        self.monitors().first().and_then(|m| m.resolution())
    }
}

#[cfg(test)]
mod tests;
