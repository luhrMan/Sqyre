//! Linux session / desktop environment detection for backend selection and probes.

use sqyre_domain::LogType;
use sqyre_ports::diag::event_log;

use crate::linux::wayland::layer_shell_surface_works;
use crate::LinuxSessionKind;

/// Which capture backend Sqyre should prefer on this session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxCaptureBackend {
    /// Native X11 (`DISPLAY` without Wayland-only constraint).
    X11Native,
    /// Hybrid: Wayland session with XWayland (`DISPLAY` + `WAYLAND_DISPLAY`).
    XWayland,
    /// Pure Wayland — needs portal ScreenCast + PipeWire (not implemented yet).
    WaylandPortal,
    /// No usable backend (pure Wayland, no XWayland).
    Unavailable,
}

impl LinuxCaptureBackend {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::X11Native => "x11",
            Self::XWayland => "xwayland",
            Self::WaylandPortal => "portal+pipewire",
            Self::Unavailable => "unavailable",
        }
    }
}

/// Snapshot of the current Linux graphical session.
#[derive(Debug, Clone)]
pub struct LinuxSessionInfo {
    pub session_kind: LinuxSessionKind,
    pub desktop: Option<String>,
    pub compositor: Option<String>,
    pub display: Option<String>,
    pub wayland_display: Option<String>,
    pub has_x11: bool,
}

impl LinuxSessionInfo {
    /// Detect session from environment (safe in CI / headless).
    pub fn detect() -> Self {
        let session_raw = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
        let display = std::env::var("DISPLAY").ok().filter(|s| !s.is_empty());
        let wayland_display = std::env::var("WAYLAND_DISPLAY")
            .ok()
            .filter(|s| !s.is_empty());
        let has_x11 = display.is_some();
        let session_kind = session_kind(&session_raw, has_x11, wayland_display.is_some());

        let desktop = detect_desktop_name();
        let compositor = detect_compositor_hint(&desktop);

        Self {
            session_kind,
            desktop,
            compositor,
            display,
            wayland_display,
            has_x11,
        }
    }

    /// Whether this is a Wayland session: the one answer that capture, input,
    /// hotkeys, marks and overlays all go by.
    pub fn is_wayland(&self) -> bool {
        self.session_kind == LinuxSessionKind::Wayland
    }

    /// Whether overlays, marks and grabs are layer-shell surfaces here; they
    /// are X11 windows otherwise.
    pub fn uses_layer_shell(&self) -> bool {
        self.is_wayland() && layer_shell_surface_works().is_ok()
    }

    /// Preferred capture backend for this session.
    pub fn capture_backend(&self) -> LinuxCaptureBackend {
        // Wayland compositors (including XWayland hybrids) cannot serve desktop pixels
        // via XGetImage on the root window — use portal ScreenCast when available.
        #[cfg(feature = "portal-capture")]
        if self.is_wayland() {
            return LinuxCaptureBackend::WaylandPortal;
        }

        match (self.has_x11, self.is_wayland()) {
            (true, false) => LinuxCaptureBackend::X11Native,
            (true, true) => LinuxCaptureBackend::XWayland,
            (false, true) => LinuxCaptureBackend::WaylandPortal,
            (false, false) => LinuxCaptureBackend::Unavailable,
        }
    }

    /// True when [`crate::shared_capturer`] may block on a portal ScreenCast dialog.
    pub fn shared_capturer_open_may_block(&self) -> bool {
        self.capture_backend() == LinuxCaptureBackend::WaylandPortal
    }

    /// Emit a stable log line for agents (`SQYRE_SESSION=…`).
    pub fn log_session(&self) {
        event_log(
            LogType::DesktopSession,
            "SQYRE_SESSION",
            &[
                ("type", self.session_kind.as_str()),
                ("desktop", self.desktop.as_deref().unwrap_or("unknown")),
                (
                    "compositor",
                    self.compositor.as_deref().unwrap_or("unknown"),
                ),
                ("backend", self.capture_backend().as_str()),
                ("display", if self.has_x11 { "yes" } else { "no" }),
                ("wayland", if self.is_wayland() { "yes" } else { "no" }),
            ],
        );
    }
}

/// The session `XDG_SESSION_TYPE` names, given whether `DISPLAY` and
/// `WAYLAND_DISPLAY` are set. An X11 session stays one with a Wayland
/// compositor running inside it, unless there is no X server to use.
fn session_kind(session_type: &str, x11: bool, wayland: bool) -> LinuxSessionKind {
    let names_x11 = session_type.eq_ignore_ascii_case("x11");
    if session_type.eq_ignore_ascii_case("wayland") || (wayland && !(names_x11 && x11)) {
        LinuxSessionKind::Wayland
    } else if names_x11 || x11 {
        LinuxSessionKind::X11
    } else {
        LinuxSessionKind::Unknown
    }
}

fn detect_desktop_name() -> Option<String> {
    for key in [
        "XDG_CURRENT_DESKTOP",
        "XDG_SESSION_DESKTOP",
        "DESKTOP_SESSION",
    ] {
        if let Ok(v) = std::env::var(key) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn detect_compositor_hint(desktop: &Option<String>) -> Option<String> {
    if let Ok(v) = std::env::var("XDG_SESSION_DESKTOP") {
        let t = v.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    desktop.as_ref().map(|d| {
        let lower = d.to_lowercase();
        if lower.contains("gnome") {
            "mutter".into()
        } else if lower.contains("kde") || lower.contains("plasma") {
            "kwin".into()
        } else if lower.contains("cosmic") {
            "cosmic-comp".into()
        } else {
            d.clone()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_type_decides_and_the_displays_only_fill_in() {
        use LinuxSessionKind::{Unknown, Wayland, X11};
        for (session_type, x11, wayland, kind) in [
            ("x11", true, false, X11),
            ("x11", true, true, X11),
            ("X11", true, true, X11),
            ("x11", false, false, X11),
            ("x11", false, true, Wayland),
            ("wayland", true, true, Wayland),
            ("wayland", true, false, Wayland),
            ("wayland", false, false, Wayland),
            ("tty", true, true, Wayland),
            ("", false, true, Wayland),
            ("", true, false, X11),
            ("", false, false, Unknown),
        ] {
            assert_eq!(
                session_kind(session_type, x11, wayland),
                kind,
                "{session_type:?}, DISPLAY {x11}, WAYLAND_DISPLAY {wayland}"
            );
        }
    }

    #[test]
    fn capture_backend_x11_native() {
        let info = LinuxSessionInfo {
            session_kind: LinuxSessionKind::X11,
            desktop: Some("GNOME".into()),
            compositor: Some("mutter".into()),
            display: Some(":0".into()),
            wayland_display: None,
            has_x11: true,
        };
        assert_eq!(info.capture_backend(), LinuxCaptureBackend::X11Native);
        assert!(!info.shared_capturer_open_may_block());
    }

    #[test]
    fn capture_backend_pure_wayland() {
        let info = LinuxSessionInfo {
            session_kind: LinuxSessionKind::Wayland,
            desktop: Some("KDE".into()),
            compositor: Some("kwin".into()),
            display: None,
            wayland_display: Some("wayland-0".into()),
            has_x11: false,
        };
        assert_eq!(info.capture_backend(), LinuxCaptureBackend::WaylandPortal);
        assert!(info.shared_capturer_open_may_block());
    }

    #[test]
    fn capture_backend_xwayland() {
        let info = LinuxSessionInfo {
            session_kind: LinuxSessionKind::Wayland,
            desktop: Some("GNOME".into()),
            compositor: Some("mutter".into()),
            display: Some(":0".into()),
            wayland_display: Some("wayland-0".into()),
            has_x11: true,
        };
        #[cfg(feature = "portal-capture")]
        assert_eq!(info.capture_backend(), LinuxCaptureBackend::WaylandPortal);
        #[cfg(not(feature = "portal-capture"))]
        {
            assert_eq!(info.capture_backend(), LinuxCaptureBackend::XWayland);
        }
    }
}
