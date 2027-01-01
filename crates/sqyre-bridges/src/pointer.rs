//! Small shared latches the hook writes: mouse buttons down, the panic key.

use parking_lot::Mutex;
use sqyre_domain::{Key, MouseButton};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Which mouse buttons are down, as the hook last saw them (the overlay
/// reads it to tell a drag from a hover).
#[derive(Debug, Clone, Default)]
pub struct PointerButtons(Arc<[AtomicBool; 5]>);

impl PointerButtons {
    pub fn new() -> Self {
        Self::default()
    }

    fn slot(&self, button: MouseButton) -> &AtomicBool {
        let i = match button {
            MouseButton::Left => 0,
            MouseButton::Right => 1,
            MouseButton::Middle => 2,
            MouseButton::Mouse4 => 3,
            MouseButton::Mouse5 => 4,
        };
        &self.0[i]
    }

    pub fn set(&self, button: MouseButton, down: bool) {
        self.slot(button).store(down, Ordering::SeqCst);
    }

    /// Forget every held button: the hook that would see them lifted is gone.
    pub fn release_all(&self) {
        for slot in self.0.iter() {
            slot.store(false, Ordering::SeqCst);
        }
    }

    pub fn is_down(&self, button: MouseButton) -> bool {
        self.slot(button).load(Ordering::SeqCst)
    }
}

/// The panic key setting, shared with the hook: one key that stops a run,
/// or none.
#[derive(Debug, Clone, Default)]
pub struct PanicKey(Arc<Mutex<Option<Key>>>);

impl PanicKey {
    pub fn new(key: Option<Key>) -> Self {
        Self(Arc::new(Mutex::new(key)))
    }

    pub fn set(&self, key: Option<Key>) {
        *self.0.lock() = key;
    }

    pub fn get(&self) -> Option<Key> {
        *self.0.lock()
    }
}

#[cfg(test)]
mod tests;
