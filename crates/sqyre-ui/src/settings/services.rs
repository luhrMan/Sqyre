//! Shell-owned services the Settings page drives: self-update, OS permission
//! checks, and what this platform build supports.

/// What the self-updater is doing (display only).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum UpdatePhase {
    #[default]
    Idle,
    /// Local/unstamped or unsupported install — checks are skipped.
    Unavailable {
        reason: String,
    },
    Checking,
    UpToDate,
    Available {
        version: String,
    },
    Downloading {
        version: String,
    },
    Ready {
        version: String,
    },
    Failed {
        message: String,
    },
}

impl UpdatePhase {
    /// A check or download is running.
    pub(crate) fn is_working(&self) -> bool {
        matches!(self, Self::Checking | Self::Downloading { .. })
    }
}

/// Background release check / download / install.
pub trait Updater {
    /// Running build's version stamp.
    fn version(&self) -> &str;
    fn phase(&self) -> UpdatePhase;
    /// A worker is in flight (buttons disable).
    fn is_busy(&self) -> bool;
    fn start_check(&mut self, include_prerelease: bool);
    fn start_download(&mut self);
}

/// Updater for builds without self-update (tests, editor-only builds).
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct NoUpdater;

#[cfg(test)]
impl Updater for NoUpdater {
    fn version(&self) -> &str {
        "0.0.0-dev"
    }

    fn phase(&self) -> UpdatePhase {
        UpdatePhase::Unavailable {
            reason: "Updates are not available in this build.".into(),
        }
    }

    fn is_busy(&self) -> bool {
        false
    }

    fn start_check(&mut self, _include_prerelease: bool) {}

    fn start_download(&mut self) {}
}

/// The Settings → Permissions section (OS permission probes live in the shell).
pub trait PermissionsSection {
    fn paint(&mut self, ui: &mut egui::Ui, ctx: &egui::Context);
    /// At least one permission needs the user's action (nav badge).
    fn has_missing(&self) -> bool;
}

/// Settings rows this platform build can honor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SettingsFeatures {
    /// Image-work thread pool size (native runtime).
    pub worker_threads: bool,
    /// Diagnostics / memory logging toggles (native runtime).
    pub diagnostics: bool,
    /// Launch on login (XDG autostart, Linux).
    pub autostart: bool,
    /// Sleep PipeWire capture when idle (Linux, native runtime).
    pub idle_capture_suspend: bool,
    /// Restore the cursor when a macro ends.
    pub restore_cursor: bool,
    /// Running inside the Flatpak sandbox (private data dir, no self-update).
    pub flatpak: bool,
}

impl SettingsFeatures {
    /// Every row (tests and docs harnesses).
    pub fn all() -> Self {
        Self {
            worker_threads: true,
            diagnostics: true,
            autostart: true,
            idle_capture_suspend: true,
            restore_cursor: true,
            flatpak: false,
        }
    }
}

/// Services for one Settings body paint.
pub struct SettingsServices<'a> {
    pub updater: &'a mut dyn Updater,
    pub macro_hotkeys: &'a sqyre_hotkeys::MacroHotkeyBridge,
    pub permissions: Option<&'a mut dyn PermissionsSection>,
}
