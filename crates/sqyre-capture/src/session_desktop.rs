//! Linux session facts: the session protocol, and COSMIC detection.

/// High-level Linux session protocol (from env vars; no live compositor query).
/// Plain data, so OS-neutral reports (the probe) can carry it on any host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxSessionKind {
    X11,
    Wayland,
    Unknown,
}

impl LinuxSessionKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X11 => "x11",
            Self::Wayland => "wayland",
            Self::Unknown => "unknown",
        }
    }
}

/// A `XDG_*_DESKTOP`-style value names a COSMIC session.
pub fn desktop_name_is_cosmic(value: &str) -> bool {
    value.to_ascii_lowercase().contains("cosmic")
}

/// Any session desktop env var names COSMIC.
pub fn cosmic_desktop_session() -> bool {
    [
        "XDG_CURRENT_DESKTOP",
        "XDG_SESSION_DESKTOP",
        "DESKTOP_SESSION",
    ]
    .into_iter()
    .any(|key| crate::env::var(key).is_some_and(|value| desktop_name_is_cosmic(&value)))
}

/// Human-readable application name (window titles, tray tooltip).
pub const APP_NAME: &str = "Sqyre";
/// Per-user data directory name under the home directory.
pub const APP_DIR_NAME: &str = ".sqyre";
