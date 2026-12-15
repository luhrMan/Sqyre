//! Overlay host primitives over the kept crates, for the copied
//! platform hosts in `sqyre-next-overlay` (`next-overlay` commit 2).
//!
//! The one seam those hosts cannot build without: this crate is the
//! only new crate that may name a kept one (I24), and the hosts' own
//! windows are built on the kept capture crate's display, window and
//! layer-shell types until the switch-over reshapes capture. The
//! capture-omit hook is the named kept global here (`set_overlay_omit_hook`
//! over `sqyre-capture`): commit 3 of `next-overlay` re-owns it behind
//! the constructor's `OverlayDetection`/`SpanCounter` and deletes
//! this surface if nothing else needs it, locks and removal together.
//! Cursor and monitor reads likewise move behind the constructor's
//! ports values in commit 3; until then they are the kept crates'
//! reads, mapped here and nowhere else.

use crate::map;
use sqyre_next_ports::DesktopRect;
use std::sync::Arc;

#[cfg(target_os = "linux")]
pub use sqyre_capture::linux::x11::display::{RootPointer, XDisplay};
#[cfg(target_os = "linux")]
pub use sqyre_capture::linux::x11::window::OverlayWindow;
#[cfg(target_os = "linux")]
pub use sqyre_capture::{
    attach_argb_pixels, output_desktop_rect, GrabAccum, LayerShellConn, OutputGeom,
};

/// The kept capture crate's desktop rect, the type its layer-shell
/// surface calls speak until the switch-over reshapes capture onto
/// the new ports rect. Named `Kept_` so it can never be confused
/// with [`DesktopRect`] at a call site in the copied hosts.
#[cfg(target_os = "linux")]
pub use sqyre_ports::DesktopRect as KeptDesktopRect;

/// Hand a hide/show hook to the kept capture crate's omit gate:
/// `hook(true)` omits the buttons from detection captures,
/// `hook(false)` shows them again. Replaces any previous hook.
pub fn set_overlay_omit_hook(hook: Option<Arc<dyn Fn(bool) + Send + Sync>>) {
    sqyre_capture::set_overlay_omit_hook(hook);
}

/// Whether the buttons are currently left out of detection captures.
pub fn overlay_capture_omitted() -> bool {
    sqyre_capture::overlay_capture_omitted()
}

/// True while the physical left mouse button is held (any focused surface).
pub fn left_button_down() -> bool {
    sqyre_hotkeys::left_button_down()
}

/// True while the physical right mouse button is held (any focused surface).
pub fn right_button_down() -> bool {
    sqyre_hotkeys::right_button_down()
}

/// The compositor pointer from ScreenCast cursor metadata, when known.
pub fn portal_cursor_position() -> Option<(i32, i32)> {
    sqyre_capture::portal_cursor_position()
}

/// The absolute desktop cursor in physical pixels, when known.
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
pub fn preferred_monitor_rects() -> Vec<DesktopRect> {
    sqyre_ports::preferred_monitor_rects()
        .into_iter()
        .map(map::rect)
        .collect()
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
    sqyre_ports::cosmic_desktop_session()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omit_state_starts_shown_and_clears() {
        assert!(
            !overlay_capture_omitted(),
            "nothing omitted this process yet"
        );
        set_overlay_omit_hook(None);
        assert!(!overlay_capture_omitted());
    }

    #[test]
    fn button_polls_read_the_hook_atomics() {
        // No hook thread feeds these in tests: both read not-pressed.
        assert!(!left_button_down());
        assert!(!right_button_down());
    }

    #[test]
    fn monitor_rects_map_without_panicking() {
        // Headless there may be none; the mapping itself must hold.
        let _rects = preferred_monitor_rects();
    }
}
