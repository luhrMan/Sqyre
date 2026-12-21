//! The Permissions probe (`Settings → Permissions`):
//! `sqyre-probe`'s capability report as the app's rows, and the
//! portal actions a row offers, over the kept crates — the one
//! new crate that may name them (I24). Types are mapped in
//! [`crate::map`]; this module runs the probe and the actions.
//!
//! Off Linux/Windows there is no probe to run: [`probe_permissions`]
//! is the typed `Unavailable`, and no action is offered.

/// Where one permission stands on this session (the old ports
/// spelling, mapped in [`crate::map`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermStatus {
    Granted,
    Needed,
    Checking,
    NotRequired,
    Unavailable,
    /// The state could not be read.
    Unknown,
}

impl PermStatus {
    /// Every status, in panel order (the mapping test holds this
    /// list the same length as the old enum's).
    pub const ALL: &'static [PermStatus] = &[
        PermStatus::Granted,
        PermStatus::Needed,
        PermStatus::Checking,
        PermStatus::NotRequired,
        PermStatus::Unavailable,
        PermStatus::Unknown,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Granted => "Granted",
            Self::Needed => "Needed",
            Self::Checking => "Checking…",
            Self::NotRequired => "Not required",
            Self::Unavailable => "Unavailable",
            Self::Unknown => "Unknown",
        }
    }
}

/// One Permissions row, as the probe built it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionRow {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub status: PermStatus,
    pub detail: Option<String>,
    pub setup_steps: Vec<String>,
    /// A shell command the user can copy (e.g. `sudo usermod …`).
    pub copy_command: Option<String>,
}

impl PermissionRow {
    /// A portal ScreenCast / Remote Desktop grant Settings can
    /// forget: granted, and one of the two portal rows.
    pub fn portal_revocable(&self) -> bool {
        self.status == PermStatus::Granted
            && matches!(self.id.as_str(), "screen_recording" | "automation_input")
    }

    /// Whether revoking the portal grants marks this row needed
    /// again (it was granted or still being checked).
    pub fn revoked_to_needed(&self) -> bool {
        matches!(self.id.as_str(), "screen_recording" | "automation_input")
            && matches!(self.status, PermStatus::Granted | PermStatus::Checking)
    }
}

/// Why the probe could not answer.
#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    #[error("permissions are not available here")]
    Unavailable,
    #[error("the permissions probe panicked")]
    Panicked,
}

/// Run the in-app probe and build its rows. Blocking (the caller
/// runs it off the UI thread, through Jobs).
pub fn probe_permissions() -> Result<Vec<PermissionRow>, ProbeError> {
    backend::probe()
}

/// Forget the portal ScreenCast/Remote Desktop grants. Returns
/// whether the action ran on this platform.
pub fn revoke_portal_grants() -> bool {
    backend::revoke()
}

/// Show the portal ScreenCast picker again. Returns whether the
/// action ran on this platform.
pub fn request_share_screen() -> bool {
    backend::share()
}

/// Whether a portal capture session may be open (and so the
/// grant rows offer Share/Revoke).
pub fn portal_session() -> bool {
    backend::portal_session()
}

/// The global-shortcuts row's button label, when the desktop
/// backend can act (bound shortcuts to change, or a dismissed
/// dialog to retry).
pub fn system_shortcuts_button() -> Option<&'static str> {
    backend::shortcuts_button()
}

/// Open the desktop's shortcut editor.
pub fn open_system_shortcuts() {
    backend::open_shortcuts();
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
mod backend {
    use super::{PermissionRow, ProbeError};
    use crate::map;

    pub(super) fn probe() -> Result<Vec<PermissionRow>, ProbeError> {
        let opts = sqyre_probe::ProbeOptions {
            in_app: true,
            ..sqyre_probe::ProbeOptions::default()
        };
        let items = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let report = sqyre_probe::run_probe(&opts);
            sqyre_probe::build_permission_items(&report.session, &report.capabilities)
        }))
        .map_err(|_| ProbeError::Panicked)?;
        Ok(items.iter().map(map::permission_row).collect())
    }

    pub(super) fn revoke() -> bool {
        sqyre_capture::revoke_portal_grants();
        true
    }

    pub(super) fn share() -> bool {
        sqyre_capture::request_portal_screencast_picker();
        true
    }

    pub(super) fn portal_session() -> bool {
        sqyre_capture::shared_capturer_open_may_block()
    }

    pub(super) fn shortcuts_button() -> Option<&'static str> {
        use sqyre_hotkeys::SystemShortcutsStatus;
        match sqyre_hotkeys::system_shortcuts_status() {
            SystemShortcutsStatus::Active { bound }
                if bound > 0 && sqyre_hotkeys::system_shortcuts_configurable() =>
            {
                Some("Change shortcuts")
            }
            SystemShortcutsStatus::Declined => Some("Set up shortcuts"),
            SystemShortcutsStatus::Unavailable
            | SystemShortcutsStatus::Waiting
            | SystemShortcutsStatus::Active { .. }
            | SystemShortcutsStatus::Failed(_) => None,
        }
    }

    pub(super) fn open_shortcuts() {
        sqyre_hotkeys::open_system_shortcuts();
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod backend {
    use super::{PermissionRow, ProbeError};

    pub(super) fn probe() -> Result<Vec<PermissionRow>, ProbeError> {
        Err(ProbeError::Unavailable)
    }

    pub(super) fn revoke() -> bool {
        false
    }

    pub(super) fn share() -> bool {
        false
    }

    pub(super) fn portal_session() -> bool {
        false
    }

    pub(super) fn shortcuts_button() -> Option<&'static str> {
        None
    }

    pub(super) fn open_shortcuts() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_revocable_only_for_granted_portal_rows() {
        let row = |id: &str, status: PermStatus| PermissionRow {
            id: id.into(),
            title: id.into(),
            summary: String::new(),
            status,
            detail: None,
            setup_steps: Vec::new(),
            copy_command: None,
        };
        assert!(row("screen_recording", PermStatus::Granted).portal_revocable());
        assert!(row("automation_input", PermStatus::Granted).portal_revocable());
        assert!(!row("global_hotkeys", PermStatus::Granted).portal_revocable());
        assert!(!row("screen_recording", PermStatus::Needed).portal_revocable());
        assert!(row("screen_recording", PermStatus::Checking).revoked_to_needed());
        assert!(!row("global_hotkeys", PermStatus::Granted).revoked_to_needed());
    }
}
