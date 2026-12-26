//! User-facing permission rows for in-app settings (derived from probe results).

use crate::{CapStatus, Capability, CapabilityResult, SessionReport};
use std::collections::BTreeMap;

/// Where one permission stands on this session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermStatus {
    Granted,
    Needed,
    /// Nothing to do now: a run that needs it asks.
    AskedWhenNeeded,
    Checking,
    NotRequired,
    Unavailable,
    /// The state could not be read.
    Unknown,
}

impl PermStatus {
    /// Every status, in panel order.
    pub const ALL: &'static [PermStatus] = &[
        PermStatus::Granted,
        PermStatus::Needed,
        PermStatus::AskedWhenNeeded,
        PermStatus::Checking,
        PermStatus::NotRequired,
        PermStatus::Unavailable,
        PermStatus::Unknown,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Granted => "Granted",
            Self::Needed => "Needed",
            Self::AskedWhenNeeded => "Asked when needed",
            Self::Checking => "Checking…",
            Self::NotRequired => "Not required",
            Self::Unavailable => "Unavailable",
            Self::Unknown => "Unknown",
        }
    }
}

/// What a permission lets Sqyre do: the group its row shows under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionSection {
    Screen,
    Control,
    Hotkeys,
    RunControls,
}

impl PermissionSection {
    /// Every section, in page order.
    pub const ALL: &'static [PermissionSection] = &[
        PermissionSection::Screen,
        PermissionSection::Control,
        PermissionSection::Hotkeys,
        PermissionSection::RunControls,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Screen => "See the screen",
            Self::Control => "Control the device",
            Self::Hotkeys => "Hotkeys and recording",
            Self::RunControls => "Run controls",
        }
    }
}

/// One row in the User Settings → Permissions panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionItem {
    pub id: &'static str,
    pub section: PermissionSection,
    pub title: &'static str,
    pub summary: &'static str,
    pub status: PermStatus,
    pub detail: Option<String>,
    pub setup_steps: Vec<String>,
    /// Shell command the user can copy (e.g. `sudo usermod …`).
    pub copy_command: Option<String>,
    /// Hover text for the permission row (setup detail beyond inline bullets).
    pub tooltip: Option<String>,
}

impl PermissionItem {
    /// Portal ScreenCast / Remote Desktop grants that Settings can forget.
    pub fn portal_grant_revocable(&self) -> bool {
        self.status == PermStatus::Granted
            && matches!(self.id, "screen_recording" | "automation_input")
    }
}

/// Build all permission rows for the current probe report.
pub fn build_permission_items(
    session: &SessionReport,
    caps: &BTreeMap<Capability, CapabilityResult>,
) -> Vec<PermissionItem> {
    vec![
        screen_recording_item(session, caps),
        input_device_group_item(session, caps),
        global_shortcuts_item(session, caps),
        automation_input_item(session, caps),
        global_hotkeys_item(session, caps),
    ]
}

fn cap_ok(caps: &BTreeMap<Capability, CapabilityResult>, key: Capability) -> bool {
    matches!(caps.get(&key).map(|c| &c.status), Some(CapStatus::Ok))
}

fn live_capture_granted() -> bool {
    sqyre_capture::portal_screencast_granted()
}

fn cap_fail_detail(
    caps: &BTreeMap<Capability, CapabilityResult>,
    key: Capability,
) -> Option<String> {
    caps.get(&key)
        .and_then(|c| c.error.clone().or_else(|| c.reason.clone()))
}

fn screen_recording_item(
    session: &SessionReport,
    caps: &BTreeMap<Capability, CapabilityResult>,
) -> PermissionItem {
    let mut setup_steps = Vec::new();
    let (status, detail) = if !session.kind.is_wayland() {
        if cap_ok(caps, Capability::CaptureOpen) {
            (PermStatus::Granted, None)
        } else {
            (
                PermStatus::Needed,
                cap_fail_detail(caps, Capability::CaptureOpen),
            )
        }
    } else if live_capture_granted()
        || cap_ok(caps, Capability::CaptureOpen)
        || cap_ok(caps, Capability::PortalScreencast)
    {
        (PermStatus::Granted, None)
    } else if sqyre_capture::shared_capturer_is_opening() {
        (
            PermStatus::Checking,
            Some("Waiting for the screen sharing dialog.".into()),
        )
    } else {
        setup_steps.push(screen_recording_hint(session.desktop.as_deref()));
        setup_steps.push(
            "When Sqyre asks, choose the screen or window to share in the portal picker.".into(),
        );
        (
            PermStatus::Needed,
            cap_fail_detail(caps, Capability::PortalScreencast)
                .or_else(|| cap_fail_detail(caps, Capability::CaptureOpen)),
        )
    };

    PermissionItem {
        id: "screen_recording",
        section: PermissionSection::Screen,
        title: "Screen recording",
        summary: "Capture the desktop for image search, OCR, and previews.",
        status,
        detail,
        setup_steps,
        copy_command: None,
        tooltip: None,
    }
}

fn input_device_group_item(
    session: &SessionReport,
    caps: &BTreeMap<Capability, CapabilityResult>,
) -> PermissionItem {
    let mut setup_steps = Vec::new();
    let copy_command;
    let mut tooltip = None;

    let (status, detail) = if !session.kind.is_wayland() {
        copy_command = None;
        (
            PermStatus::NotRequired,
            Some("X11 sessions use display hooks; no /dev/input access is required.".into()),
        )
    } else if cap_ok(caps, Capability::PermissionsEvdevAccess) {
        copy_command = None;
        (PermStatus::Granted, None)
    } else {
        setup_steps.push("If /dev/input is not readable, add your user to the input group, then log out and back in.".into());
        setup_steps
            .push("On some distros the group is named plugdev — add both if they exist.".into());
        if crate::permissions::is_immutable_linux() {
            setup_steps.extend(crate::permissions::atomic_group_setup_steps("input"));
            tooltip = Some(crate::permissions::atomic_group_tooltip("input"));
        }
        copy_command = Some("sudo usermod -aG input $USER".into());
        (
            PermStatus::Needed,
            cap_fail_detail(caps, Capability::PermissionsEvdevAccess),
        )
    };

    PermissionItem {
        id: "input_device_group",
        section: PermissionSection::Hotkeys,
        title: "Input device access",
        summary: "Record global mouse clicks and keys on Wayland (evdev).",
        status,
        detail,
        setup_steps,
        copy_command,
        tooltip,
    }
}

fn global_shortcuts_item(
    session: &SessionReport,
    caps: &BTreeMap<Capability, CapabilityResult>,
) -> PermissionItem {
    let mut setup_steps = Vec::new();
    let (status, detail) = if !session.kind.is_wayland() {
        (
            PermStatus::NotRequired,
            Some("X11 sessions register global hotkeys without a portal.".into()),
        )
    } else if cap_ok(caps, Capability::PortalGlobalShortcuts) {
        (PermStatus::Granted, None)
    } else {
        setup_steps.push(
            "Grant Global Shortcuts when the portal dialog appears, or enable them in your desktop settings.".into(),
        );
        setup_steps.push(
            "GNOME: Settings → Keyboard → Keyboard Shortcuts. KDE: System Settings → Shortcuts."
                .into(),
        );
        (
            PermStatus::Needed,
            cap_fail_detail(caps, Capability::PortalGlobalShortcuts),
        )
    };

    PermissionItem {
        id: "global_shortcuts",
        section: PermissionSection::Hotkeys,
        title: "Global shortcuts",
        summary: "Run macros from system-wide hotkey chords on Wayland.",
        status,
        detail,
        setup_steps,
        copy_command: None,
        tooltip: None,
    }
}

fn automation_input_item(
    session: &SessionReport,
    caps: &BTreeMap<Capability, CapabilityResult>,
) -> PermissionItem {
    let mut setup_steps = Vec::new();
    let (status, detail) = if cap_ok(caps, Capability::InputOpen) {
        (PermStatus::Granted, None)
    } else if session.kind.is_wayland() {
        setup_steps.push(
            "In the screen share dialog, enable Allow Remote Interaction (pointer and keyboard), then Share."
                .into(),
        );
        setup_steps.push(
            "GNOME: the toggle is on the same picker as the monitor list. Re-share if capture was granted without it.".into(),
        );
        (
            PermStatus::Needed,
            cap_fail_detail(caps, Capability::InputOpen),
        )
    } else {
        (
            PermStatus::Needed,
            cap_fail_detail(caps, Capability::InputOpen),
        )
    };

    PermissionItem {
        id: "automation_input",
        section: PermissionSection::Control,
        title: "Desktop automation",
        summary: "Move the mouse and type keys while running macros.",
        status,
        detail,
        setup_steps,
        copy_command: None,
        tooltip: None,
    }
}

fn global_hotkeys_item(
    session: &SessionReport,
    caps: &BTreeMap<Capability, CapabilityResult>,
) -> PermissionItem {
    let mut setup_steps = Vec::new();
    let copy_command;

    let (status, detail) = if cap_ok(caps, Capability::HotkeysStart) {
        copy_command = None;
        (PermStatus::Granted, None)
    } else {
        if session.kind.is_wayland() {
            setup_steps
                .push("Recording and Esc-stop hotkeys need input device access on Wayland.".into());
            copy_command = Some("sudo usermod -aG input $USER".into());
        } else {
            copy_command = None;
        }
        (
            PermStatus::Needed,
            cap_fail_detail(caps, Capability::HotkeysStart),
        )
    };

    PermissionItem {
        id: "global_hotkeys",
        section: PermissionSection::Hotkeys,
        title: "Global hotkeys",
        summary: "Esc to stop macros, record actions, and the failsafe chord.",
        status,
        detail,
        setup_steps,
        copy_command,
        tooltip: None,
    }
}

#[cfg(target_os = "linux")]
fn screen_recording_hint(desktop: Option<&str>) -> String {
    crate::permissions::screen_recording_hint(desktop)
}

#[cfg(not(target_os = "linux"))]
fn screen_recording_hint(_desktop: Option<&str>) -> String {
    "Grant screen recording when the portal dialog appears.".into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CapStatus;

    fn session_wayland() -> SessionReport {
        SessionReport {
            kind: crate::SessionKind::Linux(sqyre_capture::LinuxSessionKind::Wayland),
            desktop: Some("GNOME".into()),
            compositor: Some("mutter".into()),
            portal_version: None,
            display: Some(":0".into()),
            wayland_display: Some("wayland-0".into()),
            capture_backend: Some("portal+pipewire".into()),
        }
    }

    fn ok_cap() -> CapabilityResult {
        CapabilityResult {
            status: CapStatus::Ok,
            ..CapabilityResult::default()
        }
    }

    fn fail_cap(msg: &str) -> CapabilityResult {
        CapabilityResult {
            status: CapStatus::Fail,
            error: Some(msg.into()),
            ..CapabilityResult::default()
        }
    }

    #[test]
    fn evdev_access_needed_on_wayland_when_missing() {
        let mut caps = BTreeMap::new();
        caps.insert(
            Capability::PermissionsEvdevAccess,
            fail_cap("cannot open /dev/input"),
        );
        caps.insert(Capability::CaptureOpen, ok_cap());
        caps.insert(Capability::HotkeysStart, ok_cap());
        caps.insert(Capability::InputOpen, ok_cap());
        caps.insert(Capability::PortalGlobalShortcuts, ok_cap());
        caps.insert(Capability::PortalScreencast, ok_cap());

        let items = build_permission_items(&session_wayland(), &caps);
        let input = items
            .iter()
            .find(|i| i.id == "input_device_group")
            .expect("input row");
        assert_eq!(input.status, PermStatus::Needed);
        assert_eq!(
            input.copy_command.as_deref(),
            Some("sudo usermod -aG input $USER")
        );
        #[cfg(target_os = "linux")]
        if crate::permissions::is_immutable_linux() {
            assert!(
                input
                    .setup_steps
                    .iter()
                    .any(|s| s.contains("/usr/lib/group")),
                "expected atomic setup steps on immutable Linux"
            );
            assert!(input.tooltip.is_some());
        }
    }

    #[test]
    fn desktop_rows_sit_in_the_section_for_what_they_allow() {
        let items = build_permission_items(&session_wayland(), &BTreeMap::new());
        let of = |section| {
            items
                .iter()
                .filter(|item| item.section == section)
                .map(|item| item.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(of(PermissionSection::Screen), ["screen_recording"]);
        assert_eq!(of(PermissionSection::Control), ["automation_input"]);
        assert_eq!(
            of(PermissionSection::Hotkeys),
            ["input_device_group", "global_shortcuts", "global_hotkeys"]
        );
        assert!(of(PermissionSection::RunControls).is_empty());
    }

    fn pending_cap() -> CapabilityResult {
        CapabilityResult {
            status: CapStatus::Pending,
            reason: Some("waiting for portal ScreenCast permission".into()),
            ..CapabilityResult::default()
        }
    }

    #[test]
    fn screen_recording_pending_without_open_is_needed() {
        let mut caps = BTreeMap::new();
        caps.insert(Capability::CaptureOpen, pending_cap());
        caps.insert(Capability::PortalScreencast, pending_cap());
        let items = build_permission_items(&session_wayland(), &caps);
        let row = items
            .iter()
            .find(|i| i.id == "screen_recording")
            .expect("screen recording row");
        assert_eq!(row.status, PermStatus::Needed);
        assert!(!row.setup_steps.is_empty());
        assert!(!row.portal_grant_revocable());
    }

    #[test]
    fn portal_grants_are_revocable_when_granted() {
        let mut caps = BTreeMap::new();
        caps.insert(Capability::CaptureOpen, ok_cap());
        caps.insert(Capability::PortalScreencast, ok_cap());
        caps.insert(Capability::InputOpen, ok_cap());
        caps.insert(Capability::HotkeysStart, ok_cap());
        let items = build_permission_items(&session_wayland(), &caps);
        let screen = items
            .iter()
            .find(|i| i.id == "screen_recording")
            .expect("screen recording row");
        assert!(screen.portal_grant_revocable());
        let automation = items
            .iter()
            .find(|i| i.id == "automation_input")
            .expect("automation row");
        assert!(automation.portal_grant_revocable());
        let hotkeys = items
            .iter()
            .find(|i| i.id == "global_hotkeys")
            .expect("hotkeys row");
        assert!(!hotkeys.portal_grant_revocable());
    }

    #[test]
    fn automation_needed_on_wayland_without_eis() {
        let mut caps = BTreeMap::new();
        caps.insert(Capability::CaptureOpen, ok_cap());
        caps.insert(Capability::PortalScreencast, ok_cap());
        caps.insert(
            Capability::InputOpen,
            fail_cap("enable Allow Remote Interaction in the screen share dialog"),
        );
        let items = build_permission_items(&session_wayland(), &caps);
        let row = items
            .iter()
            .find(|i| i.id == "automation_input")
            .expect("automation row");
        assert_eq!(row.status, PermStatus::Needed);
        assert!(row
            .setup_steps
            .iter()
            .any(|s| s.contains("Allow Remote Interaction")));
    }

    #[test]
    fn screen_recording_granted_when_capture_open_ok() {
        let mut caps = BTreeMap::new();
        caps.insert(Capability::CaptureOpen, ok_cap());
        caps.insert(Capability::PortalScreencast, pending_cap());
        let items = build_permission_items(&session_wayland(), &caps);
        let row = items
            .iter()
            .find(|i| i.id == "screen_recording")
            .expect("screen recording row");
        assert_eq!(row.status, PermStatus::Granted);
        assert!(row.portal_grant_revocable());
    }

    #[test]
    fn atomic_group_setup_steps_include_group_name() {
        #[cfg(target_os = "linux")]
        {
            let steps = crate::permissions::atomic_group_setup_steps("input");
            assert!(steps.iter().any(|s| s.contains("^input:")));
            assert!(steps
                .iter()
                .any(|s| s.contains("ujust add-user-to-input-group")));
        }
    }
}
