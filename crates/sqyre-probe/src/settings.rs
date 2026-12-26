//! The Permissions probe (`Settings → Permissions`): the capability
//! report as the app's rows, and the portal actions a row offers.

use crate::PermissionItem;

/// One Permissions row, as the probe built it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionRow {
    pub id: String,
    pub section: crate::PermissionSection,
    pub title: String,
    pub summary: String,
    pub status: crate::PermStatus,
    pub detail: Option<String>,
    pub setup_steps: Vec<String>,
    /// A shell command the user can copy (e.g. `sudo usermod …`).
    pub copy_command: Option<String>,
    /// The system prompt or settings page the row's button opens.
    pub fix: Option<PermissionFix>,
}

/// A system prompt or settings page where the user grants a permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionFix {
    AllowRecording,
    AccessibilitySettings,
    NotificationSettings,
}

impl PermissionFix {
    /// Every fix.
    pub const ALL: &'static [PermissionFix] = &[
        PermissionFix::AllowRecording,
        PermissionFix::AccessibilitySettings,
        PermissionFix::NotificationSettings,
    ];

    /// The row button's label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::AllowRecording => "Allow screen recording",
            Self::AccessibilitySettings => "Open accessibility settings",
            Self::NotificationSettings => "Open notification settings",
        }
    }

    /// The row button's name in a UI path.
    pub const fn field(self) -> &'static str {
        match self {
            Self::AllowRecording => "perm-fix-recording",
            Self::AccessibilitySettings => "perm-fix-accessibility",
            Self::NotificationSettings => "perm-fix-notifications",
        }
    }
}

/// Changes when a permission may have changed outside the page, so the
/// rows are read again. Constant where nothing reports such changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PermissionsEpoch {
    shown: u64,
    projection: Option<sqyre_android::Projection>,
}

impl PermissionRow {
    /// A portal ScreenCast / Remote Desktop grant Settings can
    /// forget: granted, and one of the two portal rows.
    pub fn portal_revocable(&self) -> bool {
        self.status == crate::PermStatus::Granted
            && matches!(self.id.as_str(), "screen_recording" | "automation_input")
    }

    /// Whether revoking the portal grants marks this row needed
    /// again (it was granted or still being checked).
    pub fn revoked_to_needed(&self) -> bool {
        matches!(self.id.as_str(), "screen_recording" | "automation_input")
            && matches!(
                self.status,
                crate::PermStatus::Granted | crate::PermStatus::Checking
            )
    }
}

impl From<&PermissionItem> for PermissionRow {
    fn from(item: &PermissionItem) -> Self {
        Self {
            id: item.id.to_string(),
            section: item.section,
            title: item.title.to_string(),
            summary: item.summary.to_string(),
            status: item.status,
            detail: item.detail.clone(),
            setup_steps: item.setup_steps.clone(),
            copy_command: item.copy_command.clone(),
            fix: None,
        }
    }
}

/// Why the probe could not answer.
#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    #[error("this system has no such settings page")]
    NoFixPage,
    #[error("the permissions probe panicked")]
    Panicked,
    #[error(transparent)]
    Android(#[from] sqyre_android::AndroidError),
}

/// Run the in-app probe and build its rows. Blocking (the caller
/// runs it off the UI thread, through Jobs).
pub fn probe_permissions() -> Result<Vec<PermissionRow>, ProbeError> {
    backend::probe()
}

/// The current [`PermissionsEpoch`]. Cheap enough to read every frame.
pub fn permissions_epoch() -> PermissionsEpoch {
    backend::epoch()
}

/// Open the prompt or settings page behind a row's button.
pub fn open_fix(fix: PermissionFix) -> Result<(), ProbeError> {
    backend::open_fix(fix)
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
    use super::{PermissionFix, PermissionRow, PermissionsEpoch, ProbeError};

    pub(super) fn probe() -> Result<Vec<PermissionRow>, ProbeError> {
        let opts = crate::ProbeOptions {
            in_app: true,
            ..crate::ProbeOptions::default()
        };
        let items = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let report = crate::run_probe(&opts);
            crate::build_permission_items(&report.session, &report.capabilities)
        }))
        .map_err(|_| ProbeError::Panicked)?;
        Ok(items.iter().map(PermissionRow::from).collect())
    }

    pub(super) fn epoch() -> PermissionsEpoch {
        PermissionsEpoch::default()
    }

    /// Desktop rows carry steps and portal buttons, never a fix page.
    pub(super) fn open_fix(_fix: PermissionFix) -> Result<(), ProbeError> {
        Err(ProbeError::NoFixPage)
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
            SystemShortcutsStatus::Idle | SystemShortcutsStatus::Declined => {
                Some("Set up shortcuts")
            }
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

#[cfg(target_os = "android")]
mod backend {
    use super::{PermissionFix, PermissionRow, PermissionsEpoch, ProbeError};
    use sqyre_android::{bridge, frames};

    pub(super) fn probe() -> Result<Vec<PermissionRow>, ProbeError> {
        Ok(crate::android_rows::rows(
            frames().projection(),
            bridge::accessibility_enabled(),
            bridge::notifications_enabled(),
        ))
    }

    pub(super) fn epoch() -> PermissionsEpoch {
        PermissionsEpoch {
            shown: frames().shell_shown_count(),
            projection: Some(frames().projection()),
        }
    }

    pub(super) fn open_fix(fix: PermissionFix) -> Result<(), ProbeError> {
        match fix {
            // Rearming starts a fresh check, which would clear a failed
            // request's error: only once the prompt was asked for.
            PermissionFix::AllowRecording => {
                bridge::request_projection().inspect(|()| frames().rearm())
            }
            PermissionFix::AccessibilitySettings => bridge::open_accessibility_settings(),
            PermissionFix::NotificationSettings => bridge::open_notification_settings(),
        }
        .map_err(ProbeError::from)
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
    use crate::PermStatus;

    #[test]
    fn portal_revocable_only_for_granted_portal_rows() {
        let row = |id: &str, status: PermStatus| PermissionRow {
            id: id.into(),
            section: crate::PermissionSection::Screen,
            title: id.into(),
            summary: String::new(),
            status,
            detail: None,
            setup_steps: Vec::new(),
            copy_command: None,
            fix: None,
        };
        assert!(row("screen_recording", PermStatus::Granted).portal_revocable());
        assert!(row("automation_input", PermStatus::Granted).portal_revocable());
        assert!(!row("global_hotkeys", PermStatus::Granted).portal_revocable());
        assert!(!row("screen_recording", PermStatus::Needed).portal_revocable());
        assert!(row("screen_recording", PermStatus::Checking).revoked_to_needed());
        assert!(!row("global_hotkeys", PermStatus::Granted).revoked_to_needed());
    }
}
