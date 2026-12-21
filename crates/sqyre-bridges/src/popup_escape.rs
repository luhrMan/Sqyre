//! Esc for a Sqyre popup that may not hold keyboard focus (the hotkey
//! chooser is an override-redirect window that never sees keys under
//! XWayland while a Wayland app is focused).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug, Default)]
struct Flags {
    claimed: AtomicBool,
    pressed: AtomicBool,
}

/// While a popup claims Esc, the hook latches the press here instead of
/// stopping a run.
#[derive(Debug, Clone, Default)]
pub struct PopupEscape(Arc<Flags>);

impl PopupEscape {
    pub fn new() -> Self {
        Self::default()
    }

    /// Route Esc to the open popup (`true`) or back to the run (`false`).
    /// A change drops a latched press.
    pub fn claim(&self, claimed: bool) {
        if self.0.claimed.swap(claimed, Ordering::SeqCst) != claimed {
            self.0.pressed.store(false, Ordering::SeqCst);
        }
    }

    /// The popup takes a latched Esc, once.
    pub fn take(&self) -> bool {
        self.0.pressed.swap(false, Ordering::SeqCst)
    }

    /// The hook: `true` when a popup took this Esc.
    pub fn on_escape(&self) -> bool {
        let claimed = self.0.claimed.load(Ordering::SeqCst);
        if claimed {
            self.0.pressed.store(true, Ordering::SeqCst);
        }
        claimed
    }
}

#[cfg(test)]
mod tests;
