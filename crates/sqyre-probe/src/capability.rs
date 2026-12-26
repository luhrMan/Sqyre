//! The capability keys of a probe report.

use serde::Serialize;

macro_rules! capabilities {
    ($($variant:ident => $key:literal,)+) => {
        /// One checked capability; its [`as_str`](Self::as_str) is the report's
        /// JSON key. Declared in key order, so the report map stays sorted by key.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Capability {
            $($variant,)+
        }

        impl Capability {
            pub const ALL: &'static [Capability] = &[$(Self::$variant,)+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $key,)+
                }
            }
        }
    };
}

capabilities! {
    CaptureMultiMonitor => "capture.multi_monitor",
    CaptureOpen => "capture.open",
    CapturePointer => "capture.pointer",
    CaptureRect => "capture.rect",
    CaptureWaylandImpl => "capture.wayland_impl",
    CaptureWaylandPortal => "capture.wayland_portal",
    GrabOpen => "grab.open",
    GrabWaylandImpl => "grab.wayland_impl",
    HotkeysStart => "hotkeys.start",
    InputOpen => "input.open",
    InputWaylandImpl => "input.wayland_impl",
    OutlineOpen => "outline.open",
    OutlineWaylandImpl => "outline.wayland_impl",
    OverlayWaylandImpl => "overlay.wayland_impl",
    PermissionsEvdevAccess => "permissions.evdev_access",
    PortalGlobalShortcuts => "portal.global_shortcuts",
    PortalScreencast => "portal.screencast",
    PortalVersion => "portal.version",
    WindowsActive => "windows.active",
    WindowsList => "windows.list",
    WindowsWaylandImpl => "windows.wayland_impl",
}

impl Capability {
    /// The capability a report key names.
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|c| c.as_str() == key)
    }
}

impl Serialize for Capability {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declaration_order_is_key_order() {
        let keys: Vec<&str> = Capability::ALL.iter().map(|c| c.as_str()).collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        assert_eq!(keys, sorted);
    }

    #[test]
    fn every_key_parses_back() {
        for &c in Capability::ALL {
            assert_eq!(Capability::parse(c.as_str()), Some(c));
        }
        assert_eq!(Capability::parse("nonexistent.cap"), None);
    }
}
