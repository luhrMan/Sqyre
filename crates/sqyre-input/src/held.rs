//! Process-wide held key/button tracking and injectable release.
//!
//! Hold state is OS-neutral so abort/failsafe paths can be tested without a
//! display, portal, or `/dev/input`.

use sqyre_domain::{Key, MouseButton};
use std::collections::HashSet;

/// Keys/buttons this process still has down (after a successful `key_down` /
/// click-down).
#[derive(Debug, Default, Clone)]
pub struct HeldInputs {
    keys: HashSet<Key>,
    buttons: HashSet<MouseButton>,
}

impl HeldInputs {
    pub fn note_key_down(&mut self, key: Key) {
        self.keys.insert(key);
    }

    pub fn note_key_up(&mut self, key: Key) {
        self.keys.remove(&key);
    }

    pub fn note_button_down(&mut self, button: MouseButton) {
        self.buttons.insert(button);
    }

    pub fn note_button_up(&mut self, button: MouseButton) {
        self.buttons.remove(&button);
    }

    pub fn take(&mut self) -> (HashSet<Key>, HashSet<MouseButton>) {
        (
            std::mem::take(&mut self.keys),
            std::mem::take(&mut self.buttons),
        )
    }

    /// Put keys/buttons back after a failed release so a later attempt can retry.
    pub fn reinsert(&mut self, keys: HashSet<Key>, buttons: HashSet<MouseButton>) {
        self.keys.extend(keys);
        self.buttons.extend(buttons);
    }
}

#[derive(Debug, thiserror::Error)]
pub enum HeldReleaseError {
    #[error(transparent)]
    Automation(#[from] sqyre_ports::AutomationError),
    #[error("{0}")]
    Message(String),
}

/// Sink used by [`release_held_into`] — production wraps portal / rustautogui;
/// tests use a recording fake.
pub trait HeldReleaseSink {
    fn key_up(&mut self, key: Key) -> Result<(), HeldReleaseError>;
    fn button_up(&mut self, button: MouseButton) -> Result<(), HeldReleaseError>;
}

/// Release via `sink`. When `sink` is `None`, returns the inputs unchanged so
/// the caller can [`HeldInputs::reinsert`] them for a later retry.
pub fn release_held_into(
    keys: HashSet<Key>,
    buttons: HashSet<MouseButton>,
    sink: Option<&mut dyn HeldReleaseSink>,
) -> (HashSet<Key>, HashSet<MouseButton>) {
    let Some(sink) = sink else {
        return (keys, buttons);
    };
    for &key in &keys {
        let _ = sink.key_up(key);
    }
    for &button in &buttons {
        let _ = sink.button_up(button);
    }
    (HashSet::new(), HashSet::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct RecordingSink {
        keys: Vec<Key>,
        buttons: Vec<MouseButton>,
    }

    impl HeldReleaseSink for RecordingSink {
        fn key_up(&mut self, key: Key) -> Result<(), HeldReleaseError> {
            self.keys.push(key);
            Ok(())
        }

        fn button_up(&mut self, button: MouseButton) -> Result<(), HeldReleaseError> {
            self.buttons.push(button);
            Ok(())
        }
    }

    #[test]
    fn hold_tracking_take_clears() {
        let mut held = HeldInputs::default();
        held.note_key_down(Key::Ctrl);
        held.note_key_down(Key::A);
        held.note_button_down(MouseButton::Left);
        held.note_key_up(Key::A);
        let (keys, buttons) = held.take();
        assert_eq!(keys, HashSet::from([Key::Ctrl]));
        assert_eq!(buttons, HashSet::from([MouseButton::Left]));
        let (keys2, buttons2) = held.take();
        assert!(keys2.is_empty());
        assert!(buttons2.is_empty());
    }

    #[test]
    fn release_via_sink_clears_keys_and_buttons() {
        let mut held = HeldInputs::default();
        held.note_key_down(Key::Ctrl);
        held.note_button_down(MouseButton::Middle);
        let (keys, buttons) = held.take();
        let mut sink = RecordingSink::default();
        let (left_k, left_b) = release_held_into(keys, buttons, Some(&mut sink));
        assert!(left_k.is_empty());
        assert!(left_b.is_empty());
        assert_eq!(sink.keys, [Key::Ctrl]);
        assert_eq!(sink.buttons, [MouseButton::Middle]);
    }

    #[test]
    fn release_reinserts_when_sink_unavailable() {
        let mut held = HeldInputs::default();
        held.note_key_down(Key::Esc);
        held.note_button_down(MouseButton::Right);
        let (keys, buttons) = held.take();
        let (left_k, left_b) = release_held_into(keys, buttons, None);
        held.reinsert(left_k, left_b);
        let (keys, buttons) = held.take();
        assert!(keys.contains(&Key::Esc));
        assert!(buttons.contains(&MouseButton::Right));
    }
}
