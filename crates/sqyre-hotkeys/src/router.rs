//! OS-neutral routing of global hook input.
//!
//! Each backend turns its native events into [`HookEvent`]s; routing them to the
//! bridges and callbacks happens here, once for every platform.

use sqyre_domain::{Key, MouseButton};

/// One input event from a global hook, already in Sqyre's vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HookEvent {
    Key {
        key: Key,
        pressed: bool,
    },
    /// `at` is the pointer in desktop pixels when the backend reports it.
    Button {
        button: MouseButton,
        pressed: bool,
        at: Option<(i32, i32)>,
    },
    /// Pointer position in desktop pixels.
    Move {
        x: i32,
        y: i32,
    },
    /// Accumulated relative motion (Wayland evdev counts): not desktop pixels,
    /// and it keeps growing after the compositor clamps at a screen edge.
    RelativeMove {
        x: i32,
        y: i32,
    },
}
