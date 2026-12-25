//! What the user presses and points at on the desktop, put where it was
//! asked for: the steps that takes across the areas (`recording-input.md`).

use sqyre_ui::Path;

use crate::macros::key_record::{KeyField, KeyForm};
use crate::surfaces::Surface;
use crate::SqyreApp;

impl SqyreApp {
    /// Open the key recorder for the field at `path` (its last segment is
    /// the Record button's `record`), when there is one.
    pub(crate) fn open_key_record(&mut self, path: &Path) {
        let default = self.settings.open_default();
        if let Some(field) = self.macros.key_field(default, path) {
            self.begin_key_record(field);
        }
    }

    /// Begin waiting on a chord for `field`.
    pub(crate) fn begin_key_record(&mut self, field: KeyField) {
        // The Hotkey popup's recorder is opened from inside it.
        let from = match field.form {
            KeyForm::Settings => Some(Surface::TreePopup),
            KeyForm::Action => None,
        };
        self.opening(Surface::KeyRecorder, from);
        self.macros.record_key(&self.core, field);
    }

    /// Save the open key record into the field it is for.
    pub(crate) fn save_key_record(&mut self) {
        if let Some(edit) = self.macros.save_key_record(&self.core) {
            self.edit_form_action(|action| edit.write(action));
        }
    }
}
