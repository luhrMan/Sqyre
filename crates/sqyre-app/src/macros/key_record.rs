//! The key recorder: a prompt that waits for a chord to put into the key
//! field that opened it (`recording-input.md`).

#[cfg(test)]
mod tests;

use sqyre_bridges::{Chord, MacroChords};
use sqyre_domain::Key;
use sqyre_ui::Segment;

use crate::view::overlays::KeyRecordView;

/// A key field to record for: its walk segments below its form.
pub(crate) struct KeyField {
    pub(crate) form: KeyForm,
    pub(crate) segments: Vec<Segment>,
    /// It takes one key, not a chord.
    pub(crate) single: bool,
}

/// The form with the field that a recording goes back to
/// (`recording-input.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyForm {
    /// The selected action's, or an action default's.
    Action,
    /// The macro's settings, in a popup of the tree's toolbar.
    Settings,
}

/// The key recorder: one prompt. Macro hotkeys are suspended once for it,
/// while a recording is open or a saved chord is held.
#[derive(Default)]
pub(super) struct KeyRecorder {
    open: Option<Recording>,
    /// The chord last saved, until it is released.
    held: Option<Chord>,
}

struct Recording {
    field: KeyField,
    /// The last pressed set (for a single key, the newest key only),
    /// kept while keys are released.
    chord: Vec<Key>,
    prev_pressed: Vec<Key>,
}

impl KeyRecorder {
    /// Wait on a chord for `field`, in place of any waited on.
    pub(super) fn open(&mut self, chords: &MacroChords, field: KeyField) {
        if !self.suspends() {
            chords.suspend();
        }
        self.open = Some(Recording {
            field,
            chord: Vec::new(),
            prev_pressed: chords.pressed_keys(),
        });
    }

    pub(super) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    fn suspends(&self) -> bool {
        self.open.is_some() || self.held.is_some()
    }

    /// Give the macro hotkeys back, unless something still suspends them.
    fn settle(&self, chords: &MacroChords) {
        if !self.suspends() {
            chords.resume();
        }
    }

    /// Cancel the recording, if one is open.
    pub(super) fn cancel(&mut self, chords: &MacroChords) {
        if self.open.take().is_some() {
            self.settle(chords);
        }
    }

    /// Close the prompt; the field and the keys to save into it, when any
    /// were pressed. Hotkeys stay suspended until those are released
    /// (`poll`).
    pub(super) fn save(&mut self, chords: &MacroChords) -> Option<(KeyField, Vec<Key>)> {
        let recording = self.open.take()?;
        if recording.chord.is_empty() {
            self.settle(chords);
            return None;
        }
        self.held = Some(Chord::new(&recording.chord));
        Some((recording.field, recording.chord))
    }

    /// Track the chord from the hook's pressed set and lift a saved
    /// recording's suspend once its chord is released
    /// (`recording-input.md`). Runs every frame.
    pub(super) fn poll(&mut self, chords: &MacroChords) {
        if let Some(recording) = &mut self.open {
            recording.follow(chords.pressed_keys());
        }
        if self.held.take_if(|held| chords.released(held)).is_some() {
            self.settle(chords);
        }
    }

    pub(super) fn view(&self) -> Option<KeyRecordView> {
        self.open.as_ref().map(|recording| KeyRecordView {
            chord_text: if recording.chord.is_empty() {
                String::new()
            } else {
                Chord::new(&recording.chord).to_string()
            },
            can_save: !recording.chord.is_empty(),
        })
    }
}

impl Recording {
    fn follow(&mut self, pressed: Vec<Key>) {
        if pressed == self.prev_pressed {
            return;
        }
        if self.field.single {
            let newest = pressed.iter().find(|key| !self.prev_pressed.contains(key));
            if let Some(newest) = newest {
                self.chord = vec![*newest];
            }
        } else if !pressed.is_empty() {
            self.chord.clone_from(&pressed);
        }
        self.prev_pressed = pressed;
    }
}
