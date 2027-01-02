//! Accessibility-overlay windows over the `sqyre-android`
//! bridge, for `sqyre-overlay`'s Android button host.
//!
//! The Kotlin service owns the windows; this is the one seam the
//! host reaches them through. The host copies the policy
//! (which buttons show, when the grab is omitted for a capture);
//! these calls only draw, move, and remove windows, report the
//! display size, show the shell, and wait for a fresh frame.

use sqyre_ports::BackendCause;
use std::sync::Arc;
use std::time::Duration;

/// Why an overlay window call failed. The accessibility-off case is
/// its own variant: the host logs it once and waits, as today.
#[derive(Debug, thiserror::Error)]
pub enum OverlayWindowError {
    #[error("the accessibility service is off")]
    AccessibilityOff,
    #[error("overlay window operation failed: {op}")]
    Backend {
        op: &'static str,
        #[source]
        source: BackendCause,
    },
}

fn map(op: &'static str, e: sqyre_android::AndroidError) -> OverlayWindowError {
    match e {
        sqyre_android::AndroidError::AccessibilityOff => OverlayWindowError::AccessibilityOff,
        other => OverlayWindowError::Backend {
            op,
            source: Arc::new(other),
        },
    }
}

/// Tap/move/context handlers the shell delivers from the overlay
/// windows (input stays on the shell's threads, after locks release).
pub use sqyre_android::overlay_input::{
    OverlayClickHandler, OverlayContextHandler, OverlayMoveHandler,
};

/// The overlay window surface: stateless calls over the kept bridge's
/// process-wide windows.
#[derive(Debug, Default, Clone, Copy)]
pub struct OverlayWindows;

impl OverlayWindows {
    pub fn new() -> Self {
        Self
    }

    /// Create or repaint one button window at `(x, y, w, h)`.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert(
        &self,
        id: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        rgba: &[u8],
        touch: sqyre_android::OverlayTouch,
        label: &str,
    ) -> Result<(), OverlayWindowError> {
        sqyre_android::bridge::upsert_overlay(id, x, y, w, h, rgba, touch, label)
            .map_err(|e| map("upsert overlay button", e))
    }

    /// Remove one button window.
    pub fn remove(&self, id: &str) -> Result<(), OverlayWindowError> {
        sqyre_android::bridge::remove_overlay(id).map_err(|e| map("remove overlay button", e))
    }

    /// Remove every button window.
    pub fn clear(&self) -> Result<(), OverlayWindowError> {
        sqyre_android::bridge::clear_overlays().map_err(|e| map("clear overlay buttons", e))
    }

    /// Real display size in pixels; `(0, 0)` when the shell cannot tell.
    pub fn display_size(&self) -> (i32, i32) {
        sqyre_android::bridge::display_size().unwrap_or((0, 0))
    }

    /// Physical pixels to a point; 1 when the shell cannot tell.
    pub fn density(&self) -> f32 {
        let density = sqyre_android::bridge::display_density();
        density.ok().flatten().unwrap_or(1.0)
    }

    /// Whether the accessibility service, which the windows belong to, is on.
    /// One the shell cannot tell of is taken as on.
    pub fn service_on(&self) -> bool {
        sqyre_android::bridge::accessibility_enabled().unwrap_or(true)
    }

    /// Bring Sqyre's shell forward (a context pick needs a frame to drain).
    pub fn show_shell(&self) -> Result<(), OverlayWindowError> {
        sqyre_android::bridge::show_shell().map_err(|e| map("show shell", e))
    }

    /// Whether the screen-recording projection is running.
    pub fn projection_running(&self) -> bool {
        sqyre_android::frames().projection() == sqyre_android::Projection::Running
    }

    /// Wait (bounded) for a frame taken after the buttons were removed.
    pub fn fresh_frame(&self, wait: Duration) -> bool {
        sqyre_android::frames().fresh(wait).is_ok()
    }

    /// Install the window-input handlers (tap, drag, long-press menu).
    pub fn set_input_handlers(
        &self,
        click: OverlayClickHandler,
        moved: OverlayMoveHandler,
        context: OverlayContextHandler,
    ) {
        sqyre_android::overlay_input::set_overlay_click_handler(click);
        sqyre_android::overlay_input::set_overlay_move_handler(moved);
        sqyre_android::overlay_input::set_overlay_context_handler(context);
    }

    /// Clear the window-input handlers.
    pub fn clear_input_handlers(&self) {
        sqyre_android::overlay_input::clear_overlay_input_handlers();
    }
}
