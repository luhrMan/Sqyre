//! Native services the shell provides to the UI.
//!
//! UI code never imports capture / OS / platform-bridge crates. The app
//! implements [`Host`] once and [`install`]s it at startup; until then (unit
//! tests, builds without a native runtime) [`get`] returns [`NoHost`], whose
//! defaults report every service as unavailable.

use std::sync::{Arc, OnceLock};

use sqyre_ports::{CaptureError, DesktopRect, NoWindows, PreviewCapturer, WindowDirectory};

/// Platform UI for a preview with no saved screen to crop (Android offers an
/// app picker that takes a fresh screenshot).
pub trait NoSavedScreenUi: Send + Sync {
    /// Compact form inside a hover tooltip.
    fn inline(&self, ui: &mut egui::Ui, err: &str);
    /// Panel form filling a preview viewport; returns the painted rect.
    fn panel(&self, ui: &mut egui::Ui, err: &str) -> egui::Rect;
}

/// Services the native shell implements for the UI. Every method has an
/// "unavailable" default.
pub trait Host: Send + Sync {
    /// Open-window list and process icons.
    fn windows(&self) -> &dyn WindowDirectory {
        &NoWindows
    }

    /// Open (or reuse) the shared preview frame source without blocking.
    /// `Err(NotReady(..))` while a portal open is still in flight.
    fn open_previews(&self) -> Result<Arc<dyn PreviewCapturer>, CaptureError> {
        Err(CaptureError::UnsupportedPlatform)
    }

    /// Live monitor rects (virtual-desktop coordinates), empty when unknown.
    fn monitor_rects(&self) -> Vec<DesktopRect> {
        Vec::new()
    }

    /// Whether previews may draw an outline on the real desktop. Android has
    /// none (Sqyre covers the screen).
    fn desktop_outlines(&self) -> bool {
        true
    }

    /// Replacement for the "no saved screen" error in previews.
    fn no_saved_screen_ui(&self) -> Option<&dyn NoSavedScreenUi> {
        None
    }
}

/// The [`Host`] used before [`install`]: no windows, no capture, no monitors.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoHost;

impl Host for NoHost {}

static HOST: OnceLock<Arc<dyn Host>> = OnceLock::new();

/// Install the native host. Later calls are ignored (first install wins).
pub fn install(host: Arc<dyn Host>) {
    let _ = HOST.set(host);
}

/// The installed [`Host`], or [`NoHost`].
pub fn get() -> &'static dyn Host {
    static NONE: NoHost = NoHost;
    match HOST.get() {
        Some(h) => h.as_ref(),
        None => &NONE,
    }
}

/// Shorthand for `get().windows()`.
pub fn windows() -> &'static dyn WindowDirectory {
    get().windows()
}
