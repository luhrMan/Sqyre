//! Process-wide held key/button tracking and injectable release.
//!
//! Hold state is OS-neutral so abort/failsafe paths can be tested without a
//! display, portal, or `/dev/input`.

use crate::plan::backend;
use sqyre_domain::{Key, MouseButton};
use sqyre_ports::InputError;
use std::collections::HashSet;

/// Keys and buttons that could not be released.
pub(crate) type Leftover = (HashSet<Key>, HashSet<MouseButton>);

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

/// Sink used by [`release_held_into`] — production wraps the OS input;
/// tests use a recording fake.
pub trait HeldReleaseSink {
    fn key_up(&mut self, key: Key) -> Result<(), InputError>;
    fn button_up(&mut self, button: MouseButton) -> Result<(), InputError>;
}

/// Release via `sink`. Returns the keys and buttons that are still down, for
/// the caller to [`HeldInputs::reinsert`] for a later retry, and why the
/// first of them is; without a `sink` that is all of them.
pub fn release_held_into(
    mut keys: HashSet<Key>,
    mut buttons: HashSet<MouseButton>,
    sink: Option<&mut dyn HeldReleaseSink>,
) -> (Leftover, Result<(), InputError>) {
    let Some(sink) = sink else {
        let error = backend(
            "let go of held inputs",
            std::io::Error::from(std::io::ErrorKind::NotConnected),
        );
        return ((keys, buttons), Err(error));
    };
    let mut first = Ok(());
    let mut released = |result: Result<(), InputError>| {
        let ok = result.is_ok();
        if first.is_ok() {
            first = result;
        }
        ok
    };
    keys.retain(|key| !released(sink.key_up(*key)));
    buttons.retain(|button| !released(sink.button_up(*button)));
    ((keys, buttons), first)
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
        fn key_up(&mut self, key: Key) -> Result<(), InputError> {
            self.keys.push(key);
            Ok(())
        }

        fn button_up(&mut self, button: MouseButton) -> Result<(), InputError> {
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
        let ((left_k, left_b), released) = release_held_into(keys, buttons, Some(&mut sink));
        assert!(released.is_ok());
        assert!(left_k.is_empty());
        assert!(left_b.is_empty());
        assert_eq!(sink.keys, [Key::Ctrl]);
        assert_eq!(sink.buttons, [MouseButton::Middle]);
    }

    /// Lets go of buttons, never of keys.
    struct KeysStick;

    impl HeldReleaseSink for KeysStick {
        fn key_up(&mut self, _key: Key) -> Result<(), InputError> {
            Err(InputError::Unsupported { op: "press a key" })
        }

        fn button_up(&mut self, _button: MouseButton) -> Result<(), InputError> {
            Ok(())
        }
    }

    #[test]
    fn what_the_system_refuses_to_release_stays_held_and_is_an_error() {
        let keys = HashSet::from([Key::Ctrl]);
        let buttons = HashSet::from([MouseButton::Left]);
        let (left, released) = release_held_into(keys.clone(), buttons, Some(&mut KeysStick));
        assert_eq!(left, (keys, HashSet::new()));
        assert!(matches!(
            released,
            Err(InputError::Unsupported { op: "press a key" })
        ));
    }

    #[test]
    fn release_reinserts_when_sink_unavailable() {
        let mut held = HeldInputs::default();
        held.note_key_down(Key::Esc);
        held.note_button_down(MouseButton::Right);
        let (keys, buttons) = held.take();
        let ((left_k, left_b), released) = release_held_into(keys, buttons, None);
        assert!(released.is_err());
        held.reinsert(left_k, left_b);
        let (keys, buttons) = held.take();
        assert!(keys.contains(&Key::Esc));
        assert!(buttons.contains(&MouseButton::Right));
    }
}
