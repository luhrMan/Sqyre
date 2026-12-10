//! Linux input providers implemented in capture: XTest keys and the session choice.

use crate::AutomationError;

/// Injected into `sqyre-input` so it never opens an X connection of its own:
/// capture owns every Sqyre `Display*` and registers it with the app's error hook.
pub trait X11KeyInput: Send + Sync {
    /// Press or release the key with Linux evdev code `evdev`
    /// ([`sqyre_domain::evdev_code`]).
    fn key(&self, evdev: u32, down: bool) -> Result<(), AutomationError>;
}

/// The Linux input providers for this session, chosen once (by the capture
/// crate) for both the app and the probe.
#[derive(Clone)]
pub enum LinuxInput {
    /// Wayland: pointer and keys through the portal's EIS session.
    Portal(std::sync::Arc<dyn crate::PortalRemoteInput>),
    /// X11 (or XWayland without the portal): keys through XTest.
    X11(std::sync::Arc<dyn X11KeyInput>),
}
