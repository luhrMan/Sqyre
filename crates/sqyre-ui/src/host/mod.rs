//! Native services the shell provides to the UI.
//!
//! UI code never imports capture / OS / platform-bridge crates. The app
//! implements [`Host`] once and [`install`]s it at startup; until then (unit
//! tests, builds without a native runtime) [`get`] returns [`NoHost`], whose
//! defaults report every service as unavailable.

pub mod catalog_seed;
pub mod desktop;
pub mod file_pick;
pub mod log;
pub mod match_engine;
pub mod wake;

use std::path::Path;
use std::sync::{Arc, OnceLock};

use sqyre_ports::{
    CaptureError, DesktopRect, MonitorLayout, NoMonitors, NoWindows, PreviewCapturer,
    ScreenCapturer, WindowDirectory,
};

use crate::settings::SettingsFeatures;
use file_pick::PickPurpose;
use match_engine::MatchEngine;

/// UI feedback sounds the editor plays on create / delete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundCue {
    Add,
    Delete,
}

/// Why opening a program's folder (or Android app info) failed.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct RevealPathError(pub String);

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

    /// Live OS monitor layout.
    fn monitors(&self) -> &dyn MonitorLayout {
        &NoMonitors
    }

    /// Best-effort live monitor rects for drawing a desktop map: the layout's
    /// preferred rects, else sizes reported by an open capture session.
    /// Empty when unknown.
    fn monitor_rects(&self) -> Vec<DesktopRect> {
        self.monitors().preferred_rects()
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

    /// Whether screen capture backs this build (screen caps, match check,
    /// search-area capture, running-program import).
    fn has_capture(&self) -> bool {
        false
    }

    /// Settings rows this platform build supports.
    fn settings_features(&self) -> SettingsFeatures {
        SettingsFeatures::default()
    }

    /// Apply settings that drive OS / runtime state (diagnostics logging,
    /// capture idle suspend, autostart). Appearance is applied by the UI.
    fn apply_runtime_settings(&self, _settings: &sqyre_persist::UserSettings) {}

    /// Template matcher for the Data Editor's match check.
    fn match_engine(&self) -> Option<&dyn MatchEngine> {
        None
    }

    /// Open the shared blocking capturer for a worker thread.
    fn open_capturer(&self) -> Result<Box<dyn ScreenCapturer + Send>, CaptureError> {
        Err(CaptureError::UnsupportedPlatform)
    }

    /// Whether [`Self::pick_file`] can serve `purpose` on this platform.
    fn can_pick_file(&self, _purpose: PickPurpose) -> bool {
        false
    }

    /// Open a native file / folder picker. The result arrives later through
    /// the shell, which routes it to the panel that asked by `purpose`.
    fn pick_file(&self, _purpose: PickPurpose, _title: &str, _start: Option<&Path>) {}

    /// Play a feedback cue (`custom_file` overrides the built-in sound when non-empty).
    fn play_sound(&self, _cue: SoundCue, _volume: f32, _custom_file: &str) {}

    /// Image files under `dir` changed on disk: drop cached search templates / masks.
    fn search_images_changed(&self, _dir: &Path) {}

    /// Open a program's folder in the file manager (Android: the app info
    /// screen for a package name). `Ok` carries a short status message.
    fn reveal_path(&self, _path: &str) -> Result<&'static str, RevealPathError> {
        Err(RevealPathError(
            "Opening folders is not available here.".into(),
        ))
    }
}

/// Play `cue` through the host when the user's sound settings enable it.
pub fn play_cue(sound: &sqyre_persist::SoundSettings, cue: SoundCue) {
    let (enabled, file) = match cue {
        SoundCue::Add => (sound.play_add_sound, &sound.add_sound_file),
        SoundCue::Delete => (sound.play_delete_sound, &sound.delete_sound_file),
    };
    if enabled {
        get().play_sound(cue, sound.sound_volume, file);
    }
}

/// The [`Host`] used before [`install`]: no windows, no capture, no monitors.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct NoHost;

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
