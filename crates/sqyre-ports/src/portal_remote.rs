//! Wayland portal Remote Desktop (EIS) pointer/keyboard, implemented in capture.

use crate::AutomationError;

/// Injected into `sqyre-input` so it never calls capture internals directly.
pub trait PortalRemoteInput: Send + Sync {
    fn ready(&self) -> bool;
    /// Start or reuse the combined portal session until EIS is connected.
    fn ensure(&self) -> Result<(), AutomationError>;
    fn last_pos(&self) -> Option<(i32, i32)>;
    /// Live compositor cursor, when the backend can see it.
    fn cursor_pos(&self) -> Option<(i32, i32)> {
        None
    }
    fn move_pointer(&self, x: i32, y: i32) -> Result<(), AutomationError>;
    fn click(&self, button: sqyre_domain::MouseButton, down: bool) -> Result<(), AutomationError>;
    /// Press or release the key with Linux evdev code `evdev`
    /// ([`sqyre_domain::evdev_code`]).
    fn key(&self, evdev: u32, down: bool) -> Result<(), AutomationError>;
    fn scroll(&self, up: bool) -> Result<(), AutomationError>;
    fn note(&self, _msg: &str) {}
}
