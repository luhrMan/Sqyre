//! A chord: the keys a macro hotkey or a wait listens for.

use sqyre_next_domain::{join_keys, Key};
use std::collections::HashSet;
use std::fmt;

/// Keys held together, in [`Key`] order and without repeats, so two chords
/// with the same keys are equal however they were recorded.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Chord(Vec<Key>);

impl Chord {
    pub fn new(keys: &[Key]) -> Self {
        let mut keys = keys.to_vec();
        keys.sort();
        keys.dedup();
        Self(keys)
    }

    pub fn keys(&self) -> &[Key] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether every key is held. A modifier held on either side counts,
    /// so a chord saved with `ctrl` fires from right Ctrl.
    pub fn held_in(&self, pressed: &HashSet<Key>) -> bool {
        !self.0.is_empty() && self.0.iter().all(|k| k.held_in(pressed))
    }

    /// Whether no key of the chord, on either side, is still held.
    pub fn released_in(&self, pressed: &HashSet<Key>) -> bool {
        self.0.iter().all(|k| !k.held_in(pressed))
    }
}

/// `ctrl + shift + a`.
impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&join_keys(&self.0, " + "))
    }
}

#[cfg(test)]
mod tests;
