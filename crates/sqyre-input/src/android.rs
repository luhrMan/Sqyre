//! Android input over the Sqyre accessibility service.
//!
//! Pointer actions become accessibility gestures (see [`PointerPlanner`]). Android
//! has no injectable hardware keys for third-party apps, so key down/up is
//! unsupported; typing appends to the focused text field instead.

use crate::plan::{backend, MovePlan};
use sqyre_android::{bridge, AndroidError, MouseButton, PointerError, PointerPlanner};
use sqyre_domain::Key;
use sqyre_ports::InputError;
use std::time::Instant;

/// Gestures are dispatched whole, so nothing stays held after a hard exit.
pub fn release_held_inputs() -> Result<(), InputError> {
    Ok(())
}

/// No per-thread input state to reset on Android.
pub fn prepare_for_automation() {}

/// Nothing was cleared, so there is nothing to wait for.
pub fn settle_for_automation() {}

pub struct OsAutomation {
    pointer: PointerPlanner,
}

impl OsAutomation {
    /// Fails (and opens Accessibility settings) while the service is off.
    pub fn new() -> Result<Self, InputError> {
        if !bridge::accessibility_enabled().map_err(|e| backend("open input", e))? {
            bridge::open_accessibility_settings().map_err(|e| backend("open input", e))?;
            return Err(backend("open input", AndroidError::AccessibilityOff));
        }
        Ok(Self {
            pointer: PointerPlanner::default(),
        })
    }

    /// One Scroll action: one swipe.
    pub fn scroll_action(&mut self, up: bool) -> Result<(), InputError> {
        self.scroll(up)
    }

    /// Records the target only; a touch screen has no hovering pointer.
    pub(crate) fn move_to(&mut self, x: i32, y: i32, _opts: MovePlan) {
        self.pointer.move_to(x, y);
    }

    /// Last move target; a touch screen has no hovering pointer to query.
    pub(crate) fn cursor_position(&mut self) -> Option<(i32, i32)> {
        self.pointer.position()
    }

    pub(crate) fn click(&mut self, button: MouseButton, down: bool) -> Result<(), InputError> {
        match self
            .pointer
            .click(button, down, Instant::now())
            .map_err(pointer_error)?
        {
            Some(gesture) => {
                bridge::dispatch(gesture).map_err(|e| backend("press a mouse button", e))
            }
            None => Ok(()),
        }
    }

    pub(crate) fn scroll(&mut self, up: bool) -> Result<(), InputError> {
        let screen = bridge::display_size().map_err(|e| backend("scroll", e))?;
        bridge::dispatch(self.pointer.scroll(up, screen)).map_err(|e| backend("scroll", e))
    }

    pub(crate) fn key_down(&mut self, _key: Key) -> Result<(), InputError> {
        Err(InputError::Unsupported { op: "press a key" })
    }

    pub(crate) fn key_up(&mut self, _key: Key) -> Result<(), InputError> {
        Err(InputError::Unsupported { op: "press a key" })
    }

    pub(crate) fn type_char(&mut self, ch: char) -> Result<(), InputError> {
        bridge::append_text(ch.encode_utf8(&mut [0; 4])).map_err(|e| backend("type", e))
    }

    pub(crate) fn write_clipboard(&mut self, s: &str) -> Result<(), InputError> {
        bridge::set_clipboard(s).map_err(|e| backend("write the clipboard", e))
    }
}

fn pointer_error(e: PointerError) -> InputError {
    match e {
        PointerError::Unsupported(_) => InputError::Unsupported {
            op: "press a mouse button",
        },
        PointerError::NoPosition => backend("press a mouse button", e),
    }
}
