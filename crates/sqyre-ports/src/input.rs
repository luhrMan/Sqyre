//! Playback input: the keys, buttons, wheel, pointer and text a run sends.

use crate::BackendCause;
use sqyre_domain::{Key, MouseButton, ScrollDirection};
use thiserror::Error;

/// A key's or button's half of a press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stroke {
    Down,
    Up,
}

/// How the pointer travels to its target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Motion {
    /// Straight there.
    Jump,
    /// Along a curve, its speed between `low` and `high`, pausing
    /// `step_delay_ms` between steps.
    Smooth {
        low: f64,
        high: f64,
        step_delay_ms: u32,
    },
}

/// Why input could not be sent.
#[derive(Debug, Clone, Error)]
pub enum InputError {
    /// This platform or build cannot send this input; `op` names it.
    #[error("{op}: not supported here")]
    Unsupported { op: &'static str },
    /// The input backend failed; `op` names the step.
    #[error("input failed: {op}")]
    Backend {
        op: &'static str,
        #[source]
        source: BackendCause,
    },
}

/// Sends input through the OS. A run thread holds one.
pub trait Input: Send + Sync {
    /// Move the pointer to `(x, y)` in desktop pixels.
    fn move_to(&self, x: i32, y: i32, motion: Motion) -> Result<(), InputError>;

    /// The pointer, in desktop pixels, when the backend can tell.
    fn cursor(&self) -> Option<(i32, i32)>;

    fn button(&self, button: MouseButton, stroke: Stroke) -> Result<(), InputError>;

    /// One Scroll action: three notches of the wheel (one swipe on
    /// Android). The backend owns the notch count; a run calls this once
    /// per Scroll action (`playback-input.md`).
    fn scroll(&self, direction: ScrollDirection) -> Result<(), InputError>;

    fn key(&self, key: Key, stroke: Stroke) -> Result<(), InputError>;

    /// Type one character, on any keyboard layout.
    fn type_char(&self, ch: char) -> Result<(), InputError>;

    /// Put `text` on the clipboard.
    fn write_clipboard(&self, text: &str) -> Result<(), InputError>;
}

/// Keys and buttons a run left down, released when it ends however it ends.
pub trait HeldInputs: Send + Sync {
    /// Let go of the pointer and of mouse buttons still down, so a run's
    /// first click is its own. Call on the UI thread as a run starts:
    /// Windows gives a pointer grab back only to the thread that holds it.
    fn clear_for_run(&self);

    /// Wait, briefly and bounded, until [`Self::clear_for_run`] has taken
    /// effect. Call on the run's thread, before its first action.
    fn settle_for_run(&self);

    fn release_all(&self) -> Result<(), InputError>;
}
