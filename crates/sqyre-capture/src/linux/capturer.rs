//! Linux capture backend dispatch (X11 / XWayland vs portal + PipeWire).

use crate::error::CaptureError;
use crate::linux::session::{LinuxCaptureBackend, LinuxSessionInfo};
use crate::linux::x11::capture::X11Capturer;
use crate::RgbCapture;
use image::RgbaImage;
use sqyre_next_ports::DesktopRect;
use std::time::Duration;

#[cfg(feature = "portal-capture")]
use crate::linux::wayland::PortalCapturer;

enum Inner {
    X11(X11Capturer),
    #[cfg(feature = "portal-capture")]
    Portal(PortalCapturer),
}

/// OS-neutral Linux capturer — X11 when available, else portal ScreenCast + PipeWire.
pub struct OsCapturer(Inner);

impl OsCapturer {
    /// Open the preferred capture backend for the current session.
    pub fn open() -> Result<Self, CaptureError> {
        let info = LinuxSessionInfo::detect();
        match info.capture_backend() {
            LinuxCaptureBackend::WaylandPortal => open_wayland_portal(),
            LinuxCaptureBackend::X11Native | LinuxCaptureBackend::XWayland => {
                X11Capturer::open().map(|c| Self(Inner::X11(c)))
            }
            LinuxCaptureBackend::Unavailable => Err(CaptureError::OpenDisplay),
        }
    }

    /// Absolute pointer position (X11 only today).
    pub fn pointer_position(&self) -> Result<(i32, i32), CaptureError> {
        match &self.0 {
            Inner::X11(c) => c.pointer_position(),
            #[cfg(feature = "portal-capture")]
            Inner::Portal(_) => Err(CaptureError::Message(
                "pointer position unavailable with portal capture".into(),
            )),
        }
    }

    pub fn capture_rect_ref(&self, rect: DesktopRect) -> Result<RgbaImage, CaptureError> {
        match &self.0 {
            Inner::X11(c) => c.capture_rect_ref(rect),
            #[cfg(feature = "portal-capture")]
            Inner::Portal(c) => c.capture_rect_ref(rect),
        }
    }

    /// Capture after waiting for a new portal frame when applicable (manual refresh).
    pub fn capture_rect_fresh_ref(&self, rect: DesktopRect) -> Result<RgbaImage, CaptureError> {
        match &self.0 {
            Inner::X11(c) => c.capture_rect_ref(rect),
            #[cfg(feature = "portal-capture")]
            Inner::Portal(c) => c.capture_rect_fresh_ref(rect),
        }
    }

    pub fn capture_rect_rgb_ref(&self, rect: DesktopRect) -> Result<RgbCapture, CaptureError> {
        match &self.0 {
            Inner::X11(c) => c.capture_rect_rgb_ref(rect),
            #[cfg(feature = "portal-capture")]
            Inner::Portal(c) => c.capture_rect_rgb_ref(rect),
        }
    }

    /// Latest cache after a short no-kick wait for a newer portal frame.
    ///
    /// Overlay visibility polls must not pulse the compositor kick (it steals
    /// game focus). X11 is already a live grab.
    pub fn capture_rect_rgb_quiet_ref(
        &self,
        rect: DesktopRect,
    ) -> Result<(RgbCapture, bool), CaptureError> {
        match &self.0 {
            Inner::X11(c) => c.capture_rect_rgb_ref(rect).map(|rgb| (rgb, true)),
            #[cfg(feature = "portal-capture")]
            Inner::Portal(c) => c.capture_rect_rgb_quiet_ref(rect),
        }
    }

    /// Wait for a newer portal frame (wait/repeat retries and manual refresh).
    pub fn capture_rect_rgb_fresh_ref(
        &self,
        rect: DesktopRect,
    ) -> Result<RgbCapture, CaptureError> {
        match &self.0 {
            Inner::X11(c) => c.capture_rect_rgb_ref(rect),
            #[cfg(feature = "portal-capture")]
            Inner::Portal(c) => c.capture_rect_rgb_fresh_ref(rect),
        }
    }

    /// Search-area capture; the token is unique per call — neither backend reads
    /// its frame identity inside the pixel copy's lock yet, so retries always
    /// re-match (no stale reuse).
    pub fn capture_search_area_rgb_ref(
        &self,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        fresh: bool,
    ) -> Result<(RgbCapture, DesktopRect, u64), CaptureError> {
        let _omit = crate::detection_omit_guard();
        let fresh = fresh || crate::detection_omit_needs_fresh_frame();
        let vb = self.virtual_bounds_ref().ok();
        let rect = crate::clamp_search_rect(left, top, right, bottom, vb)?;
        let img = if fresh {
            self.capture_rect_rgb_fresh_ref(rect)?
        } else {
            self.capture_rect_rgb_ref(rect)?
        };
        Ok((img, rect, crate::unique_frame_token()))
    }

    pub fn virtual_bounds_ref(&self) -> Result<DesktopRect, CaptureError> {
        match &self.0 {
            Inner::X11(c) => c.virtual_bounds_ref(),
            #[cfg(feature = "portal-capture")]
            Inner::Portal(c) => c.virtual_bounds_ref(),
        }
    }

    pub fn monitor_rects_ref(&self) -> Result<Vec<DesktopRect>, CaptureError> {
        match &self.0 {
            Inner::X11(c) => c.monitor_rects_ref(),
            #[cfg(feature = "portal-capture")]
            Inner::Portal(c) => c.monitor_rects_ref(),
        }
    }

    pub fn monitor_sizes_ref(&self) -> Result<Vec<(i32, i32)>, CaptureError> {
        match &self.0 {
            Inner::X11(c) => c.monitor_sizes_ref(),
            #[cfg(feature = "portal-capture")]
            Inner::Portal(c) => c.monitor_sizes_ref(),
        }
    }

    /// Drop portal CPU frame mirror (no-op for X11). See [`PortalCapturer::release_cpu_frame_cache`].
    pub fn release_cpu_frame_cache(&self) {
        match &self.0 {
            Inner::X11(_) => {}
            #[cfg(feature = "portal-capture")]
            Inner::Portal(c) => c.release_cpu_frame_cache(),
        }
    }

    /// See [`PortalCapturer::release_cpu_frame_cache_if_idle`]; `None` on X11.
    #[cfg_attr(
        not(feature = "portal-capture"),
        expect(unused_variables, reason = "only the portal mirror is idle-released")
    )]
    pub fn release_cpu_frame_cache_if_idle(&self, idle: Duration) -> Option<Duration> {
        match &self.0 {
            Inner::X11(_) => None,
            #[cfg(feature = "portal-capture")]
            Inner::Portal(c) => c.release_cpu_frame_cache_if_idle(idle),
        }
    }

    /// Bytes in the portal CPU frame cache (0 on X11 / when released).
    pub fn cpu_frame_cache_bytes(&self) -> usize {
        match &self.0 {
            Inner::X11(_) => 0,
            #[cfg(feature = "portal-capture")]
            Inner::Portal(c) => c.cpu_frame_cache_bytes(),
        }
    }

    /// Portal PipeWire stream ended and this capturer can never frame again
    /// (X11 has no such state). `shared_capturer` reopens when true.
    pub fn is_dead(&self) -> bool {
        match &self.0 {
            Inner::X11(_) => false,
            #[cfg(feature = "portal-capture")]
            Inner::Portal(c) => c.is_dead(),
        }
    }

    #[cfg(feature = "portal-capture")]
    pub(crate) fn apply_pipewire_suspend_on_idle(&self, suspend: bool) {
        if let Inner::Portal(c) = &self.0 {
            c.apply_pipewire_suspend_on_idle(suspend);
        }
    }
}

fn open_wayland_portal() -> Result<OsCapturer, CaptureError> {
    #[cfg(feature = "portal-capture")]
    {
        PortalCapturer::open().map(|c| OsCapturer(Inner::Portal(c)))
    }
    #[cfg(not(feature = "portal-capture"))]
    {
        Err(CaptureError::Message(
            "pure Wayland capture requires rebuilding Sqyre with the portal-capture feature \
             (needs libpipewire ≥ 1.0 development packages)"
                .into(),
        ))
    }
}

crate::define_shared_run_capturer!();
