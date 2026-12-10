//! Permission hints derived from probe results.

use crate::{CapStatus, Capability, CapabilityResult, SessionReport};
use std::collections::BTreeMap;

pub fn probe_permissions(
    _session: &SessionReport,
    caps: &mut BTreeMap<Capability, CapabilityResult>,
) {
    #[cfg(target_os = "linux")]
    {
        let can_open = user_can_open_evdev();
        caps.insert(
            Capability::PermissionsEvdevAccess,
            if can_open {
                CapabilityResult {
                    status: CapStatus::Ok,
                    ..CapabilityResult::default()
                }
            } else {
                CapabilityResult {
                    status: CapStatus::Fail,
                    error: Some("cannot open /dev/input event devices".into()),
                    ..CapabilityResult::default()
                }
            },
        );
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = _session;
        caps.insert(
            Capability::PermissionsEvdevAccess,
            CapabilityResult {
                status: CapStatus::Skip,
                reason: Some("Linux-only".into()),
                ..CapabilityResult::default()
            },
        );
    }
}

pub fn collect_hints(
    session: &SessionReport,
    caps: &BTreeMap<Capability, CapabilityResult>,
) -> Vec<String> {
    let mut hints = Vec::new();

    #[cfg(target_os = "linux")]
    {
        if session.kind.is_wayland() && session.display.is_none() {
            hints.push(
                "Enable XWayland or wait for Sqyre Wayland portal capture (ScreenCast + PipeWire)."
                    .into(),
            );
            hints.push(screen_recording_hint(session.desktop.as_deref()));
        }

        if session.kind.is_wayland()
            && session.display.is_some()
            && session.capture_backend.as_deref() == Some("xwayland")
        {
            hints.push(
                "GNOME/KDE Wayland + XWayland: rebuild sqyre-probe with portal-capture \
                 (make probe) — XGetImage root capture returns BadMatch."
                    .into(),
            );
            hints.push(screen_recording_hint(session.desktop.as_deref()));
        }

        if matches!(
            caps.get(&Capability::PermissionsEvdevAccess)
                .map(|c| &c.status),
            Some(CapStatus::Fail)
        ) {
            hints.push(
                "Cannot read /dev/input on Wayland — grant seat access or: sudo usermod -aG input $USER (re-login)."
                    .into(),
            );
        }

        if matches!(
            caps.get(&Capability::PortalScreencast).map(|c| &c.status),
            Some(CapStatus::Fail)
        ) {
            hints.push(screen_recording_hint(session.desktop.as_deref()));
        }

        if matches!(
            caps.get(&Capability::HotkeysStart).map(|c| &c.status),
            Some(CapStatus::Fail)
        ) && session.kind.is_wayland()
        {
            hints.push(
                "Grant Global Shortcuts via xdg-desktop-portal (Settings → Keyboard → Shortcuts, DE-specific)."
                    .into(),
            );
        }

        if matches!(
            caps.get(&Capability::WindowsList).map(|c| &c.status),
            Some(CapStatus::Fail)
        ) && session.kind.is_wayland()
        {
            if std::env::var_os("FLATPAK_ID").is_some() {
                hints.push(
                    "Flatpak: GNOME Wayland window list needs host AT-SPI \
                     (--filesystem=xdg-run/at-spi). Rebuild/reinstall the Sqyre Flatpak."
                        .into(),
                );
            } else {
                hints.push(
                    "GNOME Wayland: enable Accessibility (Settings → Accessibility) so AT-SPI \
                     can list windows (Mutter has no foreign-toplevel)."
                        .into(),
                );
            }
        }
    }

    if matches!(
        caps.get(&Capability::CaptureOpen).map(|c| &c.status),
        Some(CapStatus::Fail)
    ) && session.display.is_none()
    {
        hints.push(
            "No DISPLAY — start an X11 or XWayland session, or use a host with a graphical login."
                .into(),
        );
    }

    hints.sort();
    hints.dedup();
    hints
}

#[cfg(target_os = "linux")]
pub(crate) fn screen_recording_hint(desktop: Option<&str>) -> String {
    let d = desktop.unwrap_or("your desktop").to_lowercase();
    if d.contains("gnome") {
        "Grant Screen Recording: Settings → Privacy → Screen Recording → enable Sqyre.".into()
    } else if d.contains("kde") || d.contains("plasma") {
        "Grant Screen Recording: System Settings → Privacy & Security → Screen Recording.".into()
    } else if d.contains("cosmic") {
        "Grant Screen Recording in COSMIC Settings → Privacy → Screen Capture.".into()
    } else {
        "Grant screen recording / screencast permission when the portal dialog appears.".into()
    }
}

/// Whether `/dev/input` event nodes are readable (seat ACL and/or `input` group).
#[cfg(target_os = "linux")]
pub fn user_can_open_evdev() -> bool {
    sqyre_hotkeys::linux_can_open_evdev()
}

#[cfg(not(target_os = "linux"))]
pub fn user_can_open_evdev() -> bool {
    true
}

/// Fedora Atomic / Bazzite and other ostree-based desktops keep group membership in `/etc/group`.
#[cfg(target_os = "linux")]
pub fn is_immutable_linux() -> bool {
    if std::path::Path::new("/run/ostree-booted").exists() {
        return true;
    }
    let Ok(os_release) = std::fs::read_to_string("/etc/os-release") else {
        return false;
    };
    os_release.lines().any(|line| {
        line.starts_with("VARIANT_ID=")
            && (line.contains("silverblue")
                || line.contains("kinoite")
                || line.contains("bazzite")
                || line.contains("aurora")
                || line.contains("bluefin")
                || line.contains("mainframe"))
    })
}

#[cfg(not(target_os = "linux"))]
pub fn is_immutable_linux() -> bool {
    false
}

/// Setup steps for adding a user to a group on immutable Fedora systems.
#[cfg(target_os = "linux")]
pub fn atomic_group_setup_steps(group: &str) -> Vec<String> {
    let mut steps = vec![
        "On Bazzite and other Fedora Atomic systems, copy the group into /etc/group first \
             (plain usermod alone may not survive reboot):".into(),
        format!("grep '^{group}:' /usr/lib/group | sudo tee -a /etc/group"),
        format!("sudo usermod -aG {group} $USER"),
        format!(
            "Verify /etc/group contains `{group}:x:<gid>:$USER` before rebooting, then log out fully."
        ),
    ];
    if group == "input" {
        steps.insert(2, "Or on Bazzite: ujust add-user-to-input-group add".into());
    }
    steps
}

#[cfg(not(target_os = "linux"))]
pub fn atomic_group_setup_steps(_group: &str) -> Vec<String> {
    Vec::new()
}

#[cfg(target_os = "linux")]
pub fn atomic_group_tooltip(group: &str) -> String {
    atomic_group_setup_steps(group).join("\n")
}

#[cfg(not(target_os = "linux"))]
pub fn atomic_group_tooltip(_group: &str) -> String {
    String::new()
}
