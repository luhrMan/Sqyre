//! The [`Input`] and [`HeldInputs`] ports, over this crate's OS backend.

use crate::plan::MovePlan;
use parking_lot::Mutex;
use sqyre_domain::{Key, MouseButton, ScrollDirection};
use sqyre_ports::{HeldInputs, Input, InputError, Motion, Stroke};

/// The OS input backend. The automation takes `&mut self`, so one run's
/// input goes through one lock.
pub struct OsInput {
    automation: Mutex<crate::OsAutomation>,
}

impl OsInput {
    /// The OS backend; on Android it fails while the Accessibility service
    /// is off.
    pub fn new() -> Result<Self, InputError> {
        Ok(Self {
            automation: Mutex::new(open()?),
        })
    }
}

impl Input for OsInput {
    fn move_to(&self, x: i32, y: i32, motion: Motion) -> Result<(), InputError> {
        self.automation.lock().move_to(x, y, MovePlan::of(motion));
        Ok(())
    }

    fn cursor(&self) -> Option<(i32, i32)> {
        self.automation.lock().cursor_position()
    }

    fn button(&self, button: MouseButton, stroke: Stroke) -> Result<(), InputError> {
        self.automation.lock().click(button, down(stroke))
    }

    fn scroll(&self, direction: ScrollDirection) -> Result<(), InputError> {
        // One Scroll action (`playback-input.md`): the backend turns its
        // three notches (the portal's one-notch-per-call scroll is looped
        // inside `scroll_action`).
        self.automation.lock().scroll_action(up(direction))
    }

    fn key(&self, key: Key, stroke: Stroke) -> Result<(), InputError> {
        let mut automation = self.automation.lock();
        match stroke {
            Stroke::Down => automation.key_down(key),
            Stroke::Up => automation.key_up(key),
        }
    }

    fn type_char(&self, ch: char) -> Result<(), InputError> {
        self.automation.lock().type_char(ch)
    }

    fn write_clipboard(&self, text: &str) -> Result<(), InputError> {
        self.automation.lock().write_clipboard(text)
    }
}

/// Lets go of every key and button this process saw held.
#[derive(Debug, Default, Clone, Copy)]
pub struct OsHeldInputs;

impl HeldInputs for OsHeldInputs {
    fn clear_for_run(&self) {
        crate::prepare_for_automation();
    }

    fn settle_for_run(&self) {
        crate::settle_for_automation();
    }

    fn release_all(&self) -> Result<(), InputError> {
        // Best effort by design: what cannot be released yet stays held
        // for the next call.
        crate::release_held_inputs();
        Ok(())
    }
}

fn down(stroke: Stroke) -> bool {
    match stroke {
        Stroke::Down => true,
        Stroke::Up => false,
    }
}

fn up(direction: ScrollDirection) -> bool {
    match direction {
        ScrollDirection::Up => true,
        ScrollDirection::Down => false,
    }
}

#[cfg(target_os = "linux")]
fn open() -> Result<crate::OsAutomation, InputError> {
    Ok(crate::OsAutomation::new(sqyre_capture::linux_input()))
}

#[cfg(target_os = "windows")]
fn open() -> Result<crate::OsAutomation, InputError> {
    Ok(crate::OsAutomation::new())
}

#[cfg(target_os = "android")]
fn open() -> Result<crate::OsAutomation, InputError> {
    crate::OsAutomation::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jump_moves_at_once_and_a_smooth_move_keeps_its_speed() {
        let jump = MovePlan::of(Motion::Jump);
        assert!(!jump.smooth);
        let smooth = MovePlan::of(Motion::Smooth {
            low: 0.5,
            high: 2.0,
            step_delay_ms: 7,
        });
        assert!(smooth.smooth);
        assert_eq!((smooth.low, smooth.high, smooth.delay_ms), (0.5, 2.0, 7));
        let slow = MovePlan::of(Motion::Smooth {
            low: 1.0,
            high: 1.0,
            step_delay_ms: u32::MAX,
        });
        assert_eq!(slow.delay_ms, i32::MAX);
    }

    #[test]
    fn a_stroke_is_down_or_up() {
        assert!(down(Stroke::Down));
        assert!(!down(Stroke::Up));
    }
}
