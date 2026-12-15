//! Mouse, keys and the clipboard, over `sqyre-input`.

use crate::map;
use parking_lot::Mutex;
use sqyre_input::OsAutomation;
use sqyre_next_domain::{Key, MouseButton, ScrollDirection};
use sqyre_next_ports::{HeldInputs, Input, InputError, Motion, Stroke};
use sqyre_ports::{AutomationBackend, MoveOptions};

/// The OS input backend. The kept crate's automation takes `&mut self`, so
/// one run's input goes through one lock.
pub struct OsInput {
    automation: Mutex<OsAutomation>,
}

impl OsInput {
    /// The OS backend; on Android it fails while the Accessibility service
    /// is off.
    pub fn new() -> Result<Self, InputError> {
        Ok(Self {
            automation: Mutex::new(
                os::automation().map_err(|e| map::input_error("open input", e))?,
            ),
        })
    }
}

impl Input for OsInput {
    fn move_to(&self, x: i32, y: i32, motion: Motion) -> Result<(), InputError> {
        self.automation.lock().move_to(x, y, move_options(motion));
        Ok(())
    }

    fn cursor(&self) -> Option<(i32, i32)> {
        self.automation.lock().cursor_position()
    }

    fn button(&self, button: MouseButton, stroke: Stroke) -> Result<(), InputError> {
        self.automation
            .lock()
            .click(map::button::to_old(button), down(stroke))
            .map_err(|e| map::input_error("press a mouse button", e))
    }

    fn scroll(&self, direction: ScrollDirection) -> Result<(), InputError> {
        // One Scroll action (`playback-input.md`): the kept backend turns
        // its three notches (the portal's one-notch-per-call scroll is
        // looped inside `scroll_action`, unlike the old tree's `scroll`).
        self.automation
            .lock()
            .scroll_action(map::scroll_up(direction))
            .map_err(|e| map::input_error("scroll", e))
    }

    fn key(&self, key: Key, stroke: Stroke) -> Result<(), InputError> {
        let key = map::key::to_old(key);
        let mut automation = self.automation.lock();
        match stroke {
            Stroke::Down => automation.key_down(key),
            Stroke::Up => automation.key_up(key),
        }
        .map_err(|e| map::input_error("press a key", e))
    }

    fn type_char(&self, ch: char) -> Result<(), InputError> {
        self.automation
            .lock()
            .type_char(ch)
            .map_err(|e| map::input_error("type", e))
    }

    fn write_clipboard(&self, text: &str) -> Result<(), InputError> {
        self.automation
            .lock()
            .write_clipboard(text)
            .map_err(|e| map::input_error("write the clipboard", e))
    }
}

/// Lets go of every key and button the kept crate saw this process hold.
#[derive(Debug, Default, Clone, Copy)]
pub struct OsHeldInputs;

impl HeldInputs for OsHeldInputs {
    fn release_all(&self) -> Result<(), InputError> {
        // Best effort by design: what cannot be released yet stays held in
        // the kept crate for its next call.
        sqyre_input::release_held_inputs();
        Ok(())
    }
}

fn down(stroke: Stroke) -> bool {
    match stroke {
        Stroke::Down => true,
        Stroke::Up => false,
    }
}

fn move_options(motion: Motion) -> MoveOptions {
    match motion {
        Motion::Jump => MoveOptions {
            smooth: false,
            low: 0.0,
            high: 0.0,
            delay_ms: 0,
        },
        Motion::Smooth {
            low,
            high,
            step_delay_ms,
        } => MoveOptions {
            smooth: true,
            low,
            high,
            delay_ms: i32::try_from(step_delay_ms).unwrap_or(i32::MAX),
        },
    }
}

#[cfg(target_os = "linux")]
mod os {
    use sqyre_input::OsAutomation;
    use sqyre_ports::AutomationError;

    pub(super) fn automation() -> Result<OsAutomation, AutomationError> {
        Ok(OsAutomation::new(sqyre_capture::linux_input()))
    }
}

#[cfg(target_os = "windows")]
mod os {
    use sqyre_input::OsAutomation;
    use sqyre_ports::AutomationError;

    pub(super) fn automation() -> Result<OsAutomation, AutomationError> {
        Ok(OsAutomation::new())
    }
}

#[cfg(target_os = "android")]
mod os {
    use sqyre_input::OsAutomation;
    use sqyre_ports::AutomationError;

    pub(super) fn automation() -> Result<OsAutomation, AutomationError> {
        OsAutomation::new()
    }
}

#[cfg(test)]
mod tests;
