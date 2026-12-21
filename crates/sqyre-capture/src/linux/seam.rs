//! Linux input providers injected into `sqyre-input`, so it never opens an
//! X connection of its own: capture owns every Sqyre `Display*` and the
//! portal EIS session.

use sqyre_next_domain::MouseButton;
use sqyre_next_ports::InputError;
use std::sync::Arc;

/// A kept automation failure, as the input port's error.
pub(crate) fn input_error(op: &'static str, e: sqyre_ports::AutomationError) -> InputError {
    match e {
        sqyre_ports::AutomationError::Unsupported(_) => InputError::Unsupported { op },
        other => InputError::Backend {
            op,
            source: Arc::new(other),
        },
    }
}

/// Keys, buttons, the pointer and text over XTest.
pub trait X11Input: Send + Sync {
    /// Press or release the key with Linux evdev code `evdev`
    /// ([`sqyre_next_domain::evdev_code`]).
    fn key(&self, evdev: u32, down: bool) -> Result<(), InputError>;
    /// Press or release `button`.
    fn button(&self, button: MouseButton, down: bool) -> Result<(), InputError>;
    /// Turn the wheel one notch.
    fn wheel(&self, up: bool) -> Result<(), InputError>;
    /// Put the pointer at root-window pixel (`x`, `y`).
    fn move_to(&self, x: i32, y: i32) -> Result<(), InputError>;
    /// Where the pointer is, in root-window pixels.
    fn pointer(&self) -> Option<(i32, i32)>;
    /// Type `ch`, whatever the keyboard layout holds: a character the layout
    /// lacks is bound to a spare keycode for the one press.
    fn type_char(&self, ch: char) -> Result<(), InputError>;
}

/// Wayland portal Remote Desktop (EIS) pointer and keyboard.
pub trait PortalRemoteInput: Send + Sync {
    fn ready(&self) -> bool;
    /// Start or reuse the combined portal session until EIS is connected.
    fn ensure(&self) -> Result<(), InputError>;
    fn last_pos(&self) -> Option<(i32, i32)>;
    /// Live compositor cursor, when the backend can see it.
    fn cursor_pos(&self) -> Option<(i32, i32)> {
        None
    }
    fn move_pointer(&self, x: i32, y: i32) -> Result<(), InputError>;
    fn click(&self, button: MouseButton, down: bool) -> Result<(), InputError>;
    /// Press or release the key with Linux evdev code `evdev`
    /// ([`sqyre_next_domain::evdev_code`]).
    fn key(&self, evdev: u32, down: bool) -> Result<(), InputError>;
    fn scroll(&self, up: bool) -> Result<(), InputError>;
    fn note(&self, _msg: &str) {}
}

/// The Linux input providers for this session, chosen once for both the
/// app and the probe.
#[derive(Clone)]
pub enum LinuxInput {
    /// Wayland: pointer and keys through the portal's EIS session; text the
    /// key vocabulary cannot spell goes over XWayland.
    Portal {
        portal: Arc<dyn PortalRemoteInput>,
        xwayland: Arc<dyn X11Input>,
    },
    /// X11 (or XWayland without the portal): everything through XTest.
    X11(Arc<dyn X11Input>),
}
