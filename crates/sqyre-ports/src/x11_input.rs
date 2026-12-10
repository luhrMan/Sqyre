//! Linux input providers implemented in capture: XTest input and the session choice.

use crate::AutomationError;
use sqyre_domain::MouseButton;
use std::sync::Arc;

/// Keys, buttons, the pointer and text over XTest, injected into `sqyre-input`
/// so it never opens an X connection of its own: capture owns every Sqyre
/// `Display*` and registers it with the app's error hook.
pub trait X11Input: Send + Sync {
    /// Press or release the key with Linux evdev code `evdev`
    /// ([`sqyre_domain::evdev_code`]).
    fn key(&self, evdev: u32, down: bool) -> Result<(), AutomationError>;
    /// Press or release `button`.
    fn button(&self, button: MouseButton, down: bool) -> Result<(), AutomationError>;
    /// Turn the wheel one notch.
    fn wheel(&self, up: bool) -> Result<(), AutomationError>;
    /// Put the pointer at root-window pixel (`x`, `y`).
    fn move_to(&self, x: i32, y: i32) -> Result<(), AutomationError>;
    /// Where the pointer is, in root-window pixels.
    fn pointer(&self) -> Option<(i32, i32)>;
    /// Type `ch`, whatever the keyboard layout holds: a character the layout
    /// lacks is bound to a spare keycode for the one press.
    fn type_char(&self, ch: char) -> Result<(), AutomationError>;
}

/// The Linux input providers for this session, chosen once (by the capture
/// crate) for both the app and the probe.
#[derive(Clone)]
pub enum LinuxInput {
    /// Wayland: pointer and keys through the portal's EIS session; text the
    /// key vocabulary cannot spell goes over XWayland.
    Portal {
        portal: Arc<dyn crate::PortalRemoteInput>,
        xwayland: Arc<dyn X11Input>,
    },
    /// X11 (or XWayland without the portal): everything through XTest.
    X11(Arc<dyn X11Input>),
}
