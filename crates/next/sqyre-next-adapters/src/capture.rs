//! Screen capture, the capture session and the monitors, over
//! `sqyre-capture`.

use crate::map;
use parking_lot::Mutex;
use sqyre_capture::OsCapturer;
use sqyre_next_domain::MonitorSlot;
use sqyre_next_ports::{
    Capture, CaptureError, CaptureSession, CaptureStatus, CursorSource, DesktopRect, FrameToken,
    Freshness, ImageBuf, Monitor, MonitorLayout, ScreenCapturer, SessionWarning,
};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

/// The OS capturer, the capture session and the monitor layout.
///
/// Holds the kept crate's shared capturer once it opens; a capturer that
/// died is dropped and opened again on the next capture.
#[derive(Default)]
pub struct OsCapture {
    capturer: Mutex<Option<Arc<OsCapturer>>>,
}

impl OsCapture {
    pub fn new() -> Self {
        Self::default()
    }

    fn capturer(&self, area: DesktopRect) -> Result<Arc<OsCapturer>, CaptureError> {
        let mut held = self.capturer.lock();
        if let Some(c) = held.as_ref().filter(|c| !c.is_dead()) {
            return Ok(Arc::clone(c));
        }
        if held.take().is_some() {
            sqyre_capture::reset_shared_capturer();
        }
        let c = sqyre_capture::shared_capturer()
            .map_err(|e| map::capture_error("open the capturer", e, area))?;
        *held = Some(Arc::clone(&c));
        Ok(c)
    }
}

impl ScreenCapturer for OsCapture {
    fn virtual_bounds(&self) -> Result<DesktopRect, CaptureError> {
        let none = DesktopRect::default();
        self.capturer(none)?
            .virtual_bounds_ref()
            .map(map::rect)
            .map_err(|e| map::capture_error("read the desktop bounds", e, none))
    }

    fn capture(&self, rect: DesktopRect, freshness: Freshness) -> Result<Capture, CaptureError> {
        let fresh = match freshness {
            Freshness::Latest => false,
            Freshness::Fresh => true,
        };
        let (rgb, at, token) = self
            .capturer(rect)?
            .capture_search_area_rgb_ref(rect.x, rect.y, rect.right(), rect.bottom(), fresh)
            .map_err(|e| map::capture_error("capture the screen", e, rect))?;
        let image =
            ImageBuf::new(rgb.width, rgb.height, rgb.data).map_err(|e| CaptureError::Backend {
                op: "read the captured pixels",
                source: map::cause(e),
            })?;
        Ok(Capture {
            image,
            rect: map::rect(at),
            frame: FrameToken::new(token),
        })
    }
}

impl CaptureSession for OsCapture {
    fn status(&self) -> CaptureStatus {
        let ready = sqyre_capture::shared_capturer_if_ready().and_then(Result::ok);
        CaptureStatus {
            opening: sqyre_capture::shared_capturer_is_opening(),
            open_may_block: sqyre_capture::shared_capturer_open_may_block(),
            ready: ready.is_some(),
            dead: ready.is_some_and(|c| c.is_dead()),
            screen_granted: sqyre_capture::portal_screencast_granted(),
            input_ready: sqyre_capture::portal_input_ready(),
            stream_waking: sqyre_capture::pipewire_stream_waking(),
        }
    }

    fn cursor(&self, source: CursorSource) -> Option<(i32, i32)> {
        match source {
            CursorSource::Session => sqyre_capture::portal_cursor_position(),
            CursorSource::Desktop => sqyre_capture::desktop_cursor_position(),
        }
    }

    fn warning(&self) -> Option<SessionWarning> {
        session::warning()
    }

    fn request_screen_picker(&self) {
        sqyre_capture::request_portal_screencast_picker();
    }

    fn revoke_grants(&self) {
        sqyre_capture::revoke_portal_grants();
    }

    fn nudge_after_ui_hide(&self) {
        sqyre_capture::nudge_portal_capture_after_ui_hide();
    }

    fn release_frame_cache(&self) {
        sqyre_capture::release_capture_frame_cache();
    }

    fn release_idle_frame_cache(&self, idle: Duration) -> Option<Duration> {
        sqyre_capture::release_idle_capture_frame_cache(idle)
    }

    fn set_suspend_on_idle(&self, suspend: bool) {
        sqyre_capture::set_pipewire_suspend_on_idle(suspend);
    }

    fn frames_delivered(&self) -> u64 {
        sqyre_capture::portal_stream_frames()
    }
}

impl MonitorLayout for OsCapture {
    fn monitors(&self) -> Vec<Monitor> {
        monitors(sqyre_capture::monitor_slots())
    }

    fn primary_scale(&self) -> Option<f64> {
        sqyre_capture::main_monitor_scale().map(f64::from)
    }
}

/// The kept crate's 1-based slots, in its order.
fn monitors(slots: Vec<sqyre_ports::MonitorSlot>) -> Vec<Monitor> {
    slots
        .into_iter()
        .filter_map(|s| {
            Some(Monitor {
                slot: MonitorSlot::new(NonZeroU32::new(s.index)?),
                rect: map::rect(s.rect),
            })
        })
        .collect()
}

#[cfg(target_os = "linux")]
mod session {
    use sqyre_capture::{LinuxCaptureBackend, LinuxSessionInfo};
    use sqyre_next_ports::SessionWarning;
    use sqyre_ports::LinuxSessionKind;

    pub(super) fn warning() -> Option<SessionWarning> {
        warning_for(&LinuxSessionInfo::detect())
    }

    /// The kept crate's session-warning rule, as the new warning.
    pub(super) fn warning_for(info: &LinuxSessionInfo) -> Option<SessionWarning> {
        match info.capture_backend() {
            LinuxCaptureBackend::Unavailable => Some(SessionWarning::NoBackend),
            LinuxCaptureBackend::WaylandPortal if !info.has_x11 => Some(SessionWarning::PortalOnly),
            LinuxCaptureBackend::XWayland if info.session_kind == LinuxSessionKind::Wayland => {
                Some(SessionWarning::NeedsPortal)
            }
            _ => None,
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod session {
    use sqyre_next_ports::SessionWarning;

    /// Only a Linux session can lack a capture backend.
    pub(super) fn warning() -> Option<SessionWarning> {
        None
    }
}

#[cfg(test)]
mod tests;
