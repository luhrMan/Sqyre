//! [`crate::linux::PortalRemoteInput`] over the existing portal EIS helpers.

use super::{
    portal_input_click, portal_input_key, portal_input_last_pos, portal_input_move,
    portal_input_ready, portal_input_scroll,
};
use crate::linux::seam::input_error;
use crate::linux::PortalRemoteInput;
use sqyre_domain::MouseButton;
use sqyre_ports::InputError;

/// Process-wide EIS backend used by `OsAutomation` on Wayland.
pub struct PortalEisInput;

fn old_button(button: MouseButton) -> sqyre_domain::MouseButton {
    match button {
        MouseButton::Left => sqyre_domain::MouseButton::Left,
        MouseButton::Right => sqyre_domain::MouseButton::Right,
        MouseButton::Middle => sqyre_domain::MouseButton::Middle,
        MouseButton::Mouse4 => sqyre_domain::MouseButton::Mouse4,
        MouseButton::Mouse5 => sqyre_domain::MouseButton::Mouse5,
    }
}

impl PortalRemoteInput for PortalEisInput {
    fn ready(&self) -> bool {
        portal_input_ready()
    }

    fn ensure(&self) -> Result<(), InputError> {
        if self.ready() {
            return Ok(());
        }
        // Opens the combined portal session when it is not up yet. The EIS thread
        // starts inside that open; this wait covers the gap before a device resumes.
        let _ = crate::shared_capturer();
        super::portal_session::portal_input_wait().map_err(|e| input_error("open portal input", e))
    }

    fn last_pos(&self) -> Option<(i32, i32)> {
        portal_input_last_pos()
    }

    fn cursor_pos(&self) -> Option<(i32, i32)> {
        super::awake_cursor_position()
    }

    fn move_pointer(&self, x: i32, y: i32) -> Result<(), InputError> {
        portal_input_move(x, y).map_err(|e| input_error("move the pointer", e))
    }

    fn click(&self, button: MouseButton, down: bool) -> Result<(), InputError> {
        portal_input_click(old_button(button), down)
            .map_err(|e| input_error("press a mouse button", e))
    }

    fn key(&self, evdev: u32, down: bool) -> Result<(), InputError> {
        portal_input_key(evdev, down).map_err(|e| input_error("press a key", e))
    }

    fn scroll(&self, up: bool) -> Result<(), InputError> {
        portal_input_scroll(up).map_err(|e| input_error("scroll", e))
    }

    fn note(&self, tag: sqyre_domain::LogTag, msg: &str) {
        sqyre_ports::diag::note(tag, msg);
    }
}
