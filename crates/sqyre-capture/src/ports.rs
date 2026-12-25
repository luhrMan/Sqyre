//! The capture, session, monitor and window ports, on this crate.

use crate::OsCapturer;
use parking_lot::Mutex;
use sqyre_domain::MonitorSlot;
use sqyre_ports::{
    BackendCause, Capture, CaptureError, CaptureSession, CaptureStatus, CursorSource, DesktopRect,
    FocusError, FrameToken, Freshness, HeldSpan, ImageBuf, Monitor, MonitorLayout, NotReady,
    OverlayDetection, ScreenCapturer, SessionWarning, SpanCounter, WindowBinding, WindowFocuser,
    WindowInfo,
};
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn cause(e: impl std::error::Error + Send + Sync + 'static) -> BackendCause {
    Arc::new(e)
}

/// A capture failure of `area` (the area asked for, when there was one).
fn capture_error(op: &'static str, e: crate::CaptureError, area: DesktopRect) -> CaptureError {
    use crate::CaptureError as Kept;
    use crate::NotReady as KeptNotReady;
    match e {
        Kept::EmptyRect | Kept::EmptySearchArea { .. } => CaptureError::EmptyArea { area },
        Kept::OutsideVirtualDesktop => CaptureError::OutsideDesktop { area },
        Kept::UnsupportedPlatform => CaptureError::Unsupported,
        Kept::NoSavedScreen => CaptureError::NoSavedScreen,
        Kept::NotReady(n) => CaptureError::NotReady(match n {
            KeptNotReady::AwaitingPortalPermission | KeptNotReady::AwaitingProjection => {
                NotReady::AwaitingPermission
            }
            KeptNotReady::AwaitingFirstFrame => NotReady::AwaitingFirstFrame,
            KeptNotReady::NoFrameYet => NotReady::NoFrameYet,
            KeptNotReady::StreamRestarting => NotReady::StreamRestarting,
        }),
        other => CaptureError::Backend {
            op,
            source: cause(other),
        },
    }
}

fn list_error(op: &'static str, e: crate::CaptureError) -> FocusError {
    match e {
        crate::CaptureError::UnsupportedPlatform => FocusError::Unsupported,
        other => FocusError::Backend {
            op,
            source: cause(other),
        },
    }
}

fn focus_error(window: &WindowInfo, e: crate::AutomationError) -> FocusError {
    match e {
        crate::AutomationError::WindowNotFound { .. } => FocusError::NotFound {
            binding: WindowBinding {
                process_path: window.process_key().to_string(),
                window_title: window.title.clone(),
            },
        },
        crate::AutomationError::Unsupported(_) => FocusError::Unsupported,
        other => FocusError::Backend {
            op: "activate a window",
            source: cause(other),
        },
    }
}

/// The OS capturer, the capture session and the monitor layout.
///
/// Holds the shared capturer once it opens; a capturer that died is dropped
/// and opened again on the next capture.
pub struct OsCapture {
    capturer: Mutex<Option<Arc<OsCapturer>>>,
    /// Who needs the screen without a pause.
    holds: Arc<SpanCounter>,
    /// Whether captures include Sqyre's overlay buttons.
    buttons_in_detection: AtomicBool,
}

impl Default for OsCapture {
    fn default() -> Self {
        Self {
            capturer: Mutex::default(),
            holds: SpanCounter::new(
                || crate::set_capture_held(true),
                || crate::set_capture_held(false),
            ),
            buttons_in_detection: AtomicBool::new(true),
        }
    }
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
            crate::reset_shared_capturer();
        }
        let c =
            crate::shared_capturer().map_err(|e| capture_error("open the capturer", e, area))?;
        *held = Some(Arc::clone(&c));
        Ok(c)
    }
}

impl ScreenCapturer for OsCapture {
    fn hold(&self) -> HeldSpan {
        self.holds.enter()
    }

    #[cfg(target_os = "android")]
    fn pace(&self, closest: Option<std::time::Duration>) -> HeldSpan {
        crate::android::pace(closest)
    }

    fn virtual_bounds(&self) -> Result<DesktopRect, CaptureError> {
        let none = DesktopRect::default();
        self.capturer(none)?
            .virtual_bounds_ref()
            .map_err(|e| capture_error("read the desktop bounds", e, none))
    }

    fn capture(&self, rect: DesktopRect, freshness: Freshness) -> Result<Capture, CaptureError> {
        let buttons = self.buttons_in_detection.load(Ordering::SeqCst);
        // A frame from before the buttons went would still show them.
        let fresh = !buttons || freshness == Freshness::Fresh;
        let (rgb, at, token) = self
            .capturer(rect)?
            .capture_search_area_rgb_ref(
                rect.x,
                rect.y,
                rect.right(),
                rect.bottom(),
                fresh,
                buttons,
            )
            .map_err(|e| capture_error("capture the screen", e, rect))?;
        let image =
            ImageBuf::new(rgb.width, rgb.height, rgb.data).map_err(|e| CaptureError::Backend {
                op: "read the captured pixels",
                source: cause(e),
            })?;
        Ok(Capture {
            image,
            rect: at,
            frame: FrameToken::new(token),
        })
    }

    fn set_buttons_in_detection(&self, include: bool) {
        self.buttons_in_detection.store(include, Ordering::SeqCst);
    }
}

impl CaptureSession for OsCapture {
    fn status(&self) -> CaptureStatus {
        let ready = crate::shared_capturer_if_ready().and_then(Result::ok);
        CaptureStatus {
            opening: crate::shared_capturer_is_opening(),
            open_may_block: crate::shared_capturer_open_may_block(),
            ready: ready.is_some(),
            dead: ready.is_some_and(|c| c.is_dead()),
            screen_granted: crate::portal_screencast_granted(),
            input_ready: crate::portal_input_ready(),
        }
    }

    fn cursor(&self, source: CursorSource) -> Option<(i32, i32)> {
        match source {
            CursorSource::Session => crate::portal_cursor_position(),
            CursorSource::Desktop => crate::desktop_cursor_position(),
        }
    }

    fn warning(&self) -> Option<SessionWarning> {
        session::warning()
    }

    fn request_screen_picker(&self) {
        crate::request_portal_screencast_picker();
    }

    fn revoke_grants(&self) {
        crate::revoke_portal_grants();
    }

    fn nudge_after_ui_hide(&self) {
        crate::nudge_portal_capture_after_ui_hide();
    }

    fn hold(&self) -> HeldSpan {
        self.holds.enter()
    }

    fn frames_delivered(&self) -> u64 {
        crate::portal_stream_frames()
    }
}

impl MonitorLayout for OsCapture {
    fn monitors(&self) -> Vec<Monitor> {
        crate::monitor_slots()
    }

    fn primary_scale(&self) -> Option<f64> {
        crate::main_monitor_scale().map(f64::from)
    }
}

/// The OS window list and focus.
///
/// Which window a binding means is the ports' one rule on every OS; this
/// only lists and activates.
#[derive(Debug, Default, Clone, Copy)]
pub struct OsWindows;

impl WindowFocuser for OsWindows {
    fn list(&self) -> Result<Vec<WindowInfo>, FocusError> {
        crate::list_open_windows().map_err(|e| list_error("list windows", e))
    }

    fn active(&self) -> Result<Option<WindowInfo>, FocusError> {
        crate::get_active_window().map_err(|e| list_error("read the active window", e))
    }

    fn activate(&self, window: &WindowInfo) -> Result<(), FocusError> {
        crate::WindowFocuser::focus(&crate::OsWindowFocuser, window.process_key(), &window.title)
            .map_err(|e| focus_error(window, e))
    }
}

/// The 1-based slots, in monitor order.
pub(crate) fn monitors_from_rects(rects: Vec<DesktopRect>) -> Vec<Monitor> {
    rects
        .into_iter()
        .enumerate()
        .filter_map(|(i, rect)| {
            Some(Monitor {
                slot: MonitorSlot::new(NonZeroU32::new((i + 1) as u32)?),
                rect,
            })
        })
        .collect()
}

#[cfg(target_os = "linux")]
mod session {
    use crate::{LinuxCaptureBackend, LinuxSessionInfo, LinuxSessionKind};
    use sqyre_ports::SessionWarning;

    pub(super) fn warning() -> Option<SessionWarning> {
        warning_for(&LinuxSessionInfo::detect())
    }

    /// The session-warning rule, as the new warning.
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
    use sqyre_ports::SessionWarning;

    /// Only a Linux session can lack a capture backend.
    pub(super) fn warning() -> Option<SessionWarning> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_errors_keep_their_kind_and_the_rest_their_source() {
        let area = DesktopRect::new(1, 2, 3, 4);
        let got = |e| capture_error("capture", e, area);
        assert!(matches!(
            got(crate::CaptureError::EmptyRect),
            CaptureError::EmptyArea { area: a } if a == area
        ));
        assert!(matches!(
            got(crate::CaptureError::OutsideVirtualDesktop),
            CaptureError::OutsideDesktop { area: a } if a == area
        ));
        assert!(matches!(
            got(crate::CaptureError::UnsupportedPlatform),
            CaptureError::Unsupported
        ));
        let e = got(crate::CaptureError::NotReady(
            crate::NotReady::AwaitingPortalPermission,
        ));
        assert!(matches!(
            e,
            CaptureError::NotReady(NotReady::AwaitingPermission)
        ));
        let e = got(crate::CaptureError::Portal("session closed".into()));
        assert!(matches!(e, CaptureError::Backend { op: "capture", .. }));
    }

    #[test]
    fn monitors_keep_slots_and_rects() {
        let got = monitors_from_rects(vec![
            DesktopRect::new(0, 0, 1920, 1080),
            DesktopRect::new(1920, 0, 1920, 1080),
        ]);
        let want: Vec<(u32, DesktopRect)> = vec![
            (1, DesktopRect::new(0, 0, 1920, 1080)),
            (2, DesktopRect::new(1920, 0, 1920, 1080)),
        ];
        let got: Vec<(u32, DesktopRect)> = got.iter().map(|m| (m.slot.get(), m.rect)).collect();
        assert_eq!(got, want);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn session_warning_follows_the_kept_rule() {
        use crate::LinuxSessionInfo;
        let info = |backend_x11: bool, wayland: bool, kind| LinuxSessionInfo {
            session_kind: kind,
            desktop: None,
            compositor: None,
            display: backend_x11.then(|| ":0".into()),
            wayland_display: wayland.then(|| "wayland-0".into()),
            has_x11: backend_x11,
            has_wayland: wayland,
        };
        assert_eq!(
            session::warning_for(&info(false, true, crate::LinuxSessionKind::Wayland)),
            Some(SessionWarning::PortalOnly)
        );
    }
}
