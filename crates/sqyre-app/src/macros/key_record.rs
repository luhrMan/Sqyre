//! The key recorder: a prompt that waits for a chord to put into the key
//! field that opened it (`recording-input.md`).

#[cfg(test)]
mod tests;

use sqyre_bridges::Chord;
use sqyre_ui::{Path, Segment};

use crate::field_path::{key_field_at, set_key_field};
use crate::forms::ACTION_FORM;
use crate::macros::meta::setting_segments;
use crate::surfaces::Surface;
use crate::SqyreApp;

/// Where a key recording goes when saved (`recording-input.md`):
/// back to the form field that started it (its walk segments
/// below that form), in the selected action's draft or the
/// macro meta draft.
#[derive(Clone)]
pub(crate) enum KeyRecordOrigin {
    Action(Vec<Segment>),
    Meta(Vec<Segment>),
}

/// An open key/hotkey record (`recording-input.md`): one prompt;
/// `chord` is the last pressed set (for single-key record, the
/// newest key only), kept while keys are released.
pub(crate) struct KeyRecord {
    pub(crate) origin: KeyRecordOrigin,
    pub(crate) single: bool,
    pub(crate) chord: Vec<sqyre_domain::Key>,
    pub(crate) prev_pressed: Vec<sqyre_domain::Key>,
}

impl SqyreApp {
    /// Open the key recorder for the field at `path` (its last
    /// segment is the Record button's `record`): the action
    /// form's fields resolve in the action it edits, the macro
    /// settings' in the meta draft (`recording-input.md`).
    /// Macro hotkeys suspend while it is open.
    pub(crate) fn open_key_record(&mut self, path: &Path) {
        let segments = path.segments();
        let Some((_, field_path)) = segments.split_last() else {
            return;
        };
        let resolved = if let Some(rest) = setting_segments(field_path) {
            self.macros
                .settings_key_field(rest)
                .map(|single| (KeyRecordOrigin::Meta(rest.to_vec()), single))
        } else if let Some(rest) = field_path.strip_prefix(ACTION_FORM) {
            self.form_action()
                .and_then(|action| key_field_at(&action.kind, rest))
                .map(|single| (KeyRecordOrigin::Action(rest.to_vec()), single))
        } else {
            None
        };
        let Some((origin, single)) = resolved else {
            return;
        };
        self.begin_key_record(origin, single);
    }

    /// Begin waiting on a chord for `origin` (see
    /// `open_key_record`): hotkeys suspend until it settles.
    pub(crate) fn begin_key_record(&mut self, origin: KeyRecordOrigin, single: bool) {
        // The Hotkey popup's recorder is opened from inside it.
        let from = match &origin {
            KeyRecordOrigin::Meta(_) => Some(Surface::TreePopup),
            KeyRecordOrigin::Action(_) => None,
        };
        self.opening(Surface::KeyRecorder, from);
        self.core.platform.bridges.chords.suspend();
        self.key_record = Some(KeyRecord {
            origin,
            single,
            chord: Vec::new(),
            prev_pressed: self.core.platform.bridges.chords.pressed_keys(),
        });
    }

    /// Cancel the open key record, if one is, and give the macro
    /// hotkeys back.
    pub(crate) fn cancel_key_record(&mut self) {
        if self.key_record.take().is_some() {
            self.core.platform.bridges.chords.resume();
        }
    }

    /// Save the open key record into its origin field
    /// (`recording-input.md`): hotkeys stay suspended until the
    /// saved chord is released (`poll_key_record`).
    pub(crate) fn save_key_record(&mut self) {
        let Some(record) = self.key_record.take() else {
            return;
        };
        if record.chord.is_empty() {
            self.core.platform.bridges.chords.resume();
            return;
        }
        match &record.origin {
            KeyRecordOrigin::Action(segments) => {
                self.edit_form_action(|action| {
                    set_key_field(&mut action.kind, segments, &record.chord)
                });
            }
            KeyRecordOrigin::Meta(segments) => {
                self.macros.set_settings_key(segments, &record.chord);
            }
        }
        self.record_release = Some(record.chord);
    }

    /// Track the open record's chord from the hook's pressed set
    /// and lift a saved record's suspend once its chord is
    /// released (`recording-input.md`). Runs every frame.
    pub(crate) fn poll_key_record(&mut self) {
        if let Some(record) = &mut self.key_record {
            let pressed = self.core.platform.bridges.chords.pressed_keys();
            if pressed != record.prev_pressed {
                if !pressed.is_empty() {
                    if record.single {
                        if let Some(newest) = pressed
                            .iter()
                            .find(|key| !record.prev_pressed.contains(key))
                        {
                            record.chord = vec![*newest];
                        }
                    } else {
                        record.chord = pressed.clone();
                    }
                }
                record.prev_pressed = pressed;
            }
        }
        if let Some(saved) = self.record_release.clone() {
            if self
                .core
                .platform
                .bridges
                .chords
                .released(&Chord::new(&saved))
            {
                self.record_release = None;
                self.core.platform.bridges.chords.resume();
            }
        }
    }
}
