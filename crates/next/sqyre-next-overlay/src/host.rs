//! Overlay host primitives over the kept crates, for the copied
//! platform hosts in `sqyre-next-overlay` (`next-overlay` commit 2).
//!
//! The one seam those hosts cannot build without: this crate is the
//! only new crate that may name a kept one (I24), and the hosts' own
//! windows are built on the kept capture crate's display, window and
//! layer-shell types until the switch-over reshapes capture.
//! The capture-omit hook this module briefly carried (`set_overlay_omit_hook`
//! over `sqyre-capture`) was deleted in `next-overlay` commit 3: the
//! overlay façade's one `SpanCounter` owns hide/show behind its
//! constructor, and nothing else in the new tree needs the kept global.
//! The reads that remain here (button polls, session facts) are the kept
//! crates' reads mapped here and nowhere else, until the switch-over
//! reshapes the kept crates onto the new ports.

#[cfg(test)]
use sqyre_next_ports::DesktopRect;

#[cfg(target_os = "linux")]
pub use sqyre_capture::linux::x11::display::{RootPointer, XDisplay};
#[cfg(target_os = "linux")]
pub use sqyre_capture::linux::x11::window::OverlayWindow;
#[cfg(target_os = "linux")]
pub use sqyre_capture::{
    attach_argb_pixels, output_desktop_rect, GrabAccum, LayerShellConn, OutputGeom,
};

/// The desktop rect the kept capture crate's layer-shell surfaces speak.
#[cfg(target_os = "linux")]
pub use sqyre_next_ports::DesktopRect as KeptDesktopRect;

/// True while the physical left mouse button is held (any focused surface).
pub fn left_button_down() -> bool {
    sqyre_hotkeys::left_button_down()
}

/// True while the physical right mouse button is held (any focused surface).
#[cfg(target_os = "linux")]
pub fn right_button_down() -> bool {
    sqyre_hotkeys::right_button_down()
}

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
pub fn has_wayland() -> bool {
    sqyre_capture::LinuxSessionInfo::detect().has_wayland
}

/// Whether a layer-shell overlay surface can be configured here.
#[cfg(target_os = "linux")]
pub fn layer_overlay_available() -> bool {
    sqyre_capture::layer_overlay_available().is_ok()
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
    fn button_polls_read_the_hook_atomics() {
        // No hook thread feeds these in tests: both read not-pressed.
        assert!(!left_button_down());
        #[cfg(target_os = "linux")]
        assert!(!right_button_down());
    }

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
            let _ = has_wayland();
            let _ = layer_overlay_available();
            let _ = cosmic_desktop_session();
        }
    }
}
