//! Overlay host primitives over the platform crates, for the
//! platform hosts in `sqyre-overlay`.
//!
//! The overlay is one of the two crates that may name capture
//! and android. The hosts' own windows are built on
//! capture's display, window and layer-shell types.
//! The overlay façade's one `SpanCounter` owns hide/show behind its
//! constructor. The reads that remain here (session facts) are the platform crates' reads mapped here and nowhere else.

#[cfg(test)]
use sqyre_ports::DesktopRect;

#[cfg(target_os = "linux")]
pub use sqyre_capture::linux::x11::display::{RootPointer, XDisplay};
#[cfg(target_os = "linux")]
pub use sqyre_capture::linux::x11::window::{alloc_pixel, blending_visual, OverlayWindow};
#[cfg(target_os = "linux")]
pub use sqyre_capture::{
    attach_argb_pixels, output_desktop_rect, GrabAccum, LayerShellConn, OutputGeom,
};

/// The desktop rect the kept capture crate's layer-shell surfaces speak.
#[cfg(target_os = "linux")]
pub use sqyre_ports::DesktopRect as KeptDesktopRect;

/// The compositor pointer from ScreenCast cursor metadata, when known.
#[cfg(test)]
pub fn portal_cursor_position() -> Option<(i32, i32)> {
    sqyre_capture::portal_cursor_position()
}

/// The absolute desktop cursor in physical pixels, when known.
#[cfg(test)]
pub fn desktop_cursor_position() -> Option<(i32, i32)> {
    sqyre_capture::desktop_cursor_position()
}

/// Frames the portal capture stream has delivered so far (the
/// host FPS sampler's portal rate).
pub fn portal_stream_frames() -> u64 {
    sqyre_capture::portal_stream_frames()
}

/// Every monitor rectangle the kept capture status knows, mapped to
/// ports rects.
#[cfg(test)]
pub fn preferred_monitor_rects() -> Vec<DesktopRect> {
    sqyre_capture::preferred_monitor_rects()
}

/// Whether this Linux session is Wayland (from environment facts).
#[cfg(target_os = "linux")]
pub fn is_wayland() -> bool {
    sqyre_capture::LinuxSessionInfo::detect().is_wayland()
}

/// Whether overlay buttons are layer-shell surfaces here.
#[cfg(target_os = "linux")]
pub fn uses_layer_shell() -> bool {
    sqyre_capture::LinuxSessionInfo::detect().uses_layer_shell()
}

/// Whether any session desktop env var names COSMIC.
#[cfg(target_os = "linux")]
pub fn cosmic_desktop_session() -> bool {
    sqyre_capture::cosmic_desktop_session()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_rects_map_without_panicking() {
        // Headless there may be none; the mapping itself must hold.
        let _rects = preferred_monitor_rects();
    }

    #[test]
    fn session_reads_do_not_panic() {
        let _ = portal_cursor_position();
        let _ = desktop_cursor_position();
        let _ = portal_stream_frames();
        #[cfg(target_os = "linux")]
        {
            let _ = is_wayland();
            let _ = uses_layer_shell();
            let _ = cosmic_desktop_session();
        }
    }
}
