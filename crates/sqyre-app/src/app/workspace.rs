//! Persistent working copy: database, macros, catalog, and selection.

use sqyre_persist::{ChangeReport, Database, EntityOp, Library};
use sqyre_ui::macro_page::meta::MacroMetaUi;

pub(crate) struct Workspace {
    pub(crate) db: Database,
    /// The working macros and catalog; synced into `db` only at save time.
    pub(crate) library: Library,
    pub(crate) selected_macro: usize,
    pub(crate) load_error: Option<String>,
    /// Non-fatal platform/session advisory (e.g. Wayland without X11).
    pub(crate) platform_warning: Option<String>,
    /// Last failed macro/db save; shown in the macro list until a save succeeds.
    pub(crate) save_error: Option<String>,
    pub(crate) macro_meta: MacroMetaUi,
    /// When set, macros matching any of these tags (empty string = untagged) have hotkeys enabled.
    /// Empty = hotkeys off. Persisted in [`sqyre_persist::RuntimePrefs::hotkey_tag_filters`].
    pub(crate) hotkey_tag_filters: Vec<String>,
}

impl Workspace {
    /// Clamped index of the selected macro, or `None` when the list is empty.
    pub(crate) fn selected_macro_index(&self) -> Option<usize> {
        let n = self.library.macros().len();
        (n > 0).then(|| self.selected_macro.min(n - 1))
    }

    /// Apply `ops` to the library through [`Library::commit`], saving to
    /// `db.yaml`. A failed save is kept in `save_error`; a refused op is
    /// not a save failure.
    pub(crate) fn commit(
        &mut self,
        ops: &[EntityOp],
    ) -> Result<ChangeReport, sqyre_persist::PersistError> {
        let db = &mut self.db;
        let save_error = &mut self.save_error;
        self.library.commit(ops, &mut [], |lib| {
            let saved = db.save_working_copy(lib);
            *save_error = saved.as_ref().err().map(ToString::to_string);
            saved
        })
    }

    /// Sync working macros + catalog into `db` and write `db.yaml`.
    pub(crate) fn persist_database(&mut self) -> Result<(), sqyre_persist::PersistError> {
        match self.db.save_working_copy(&self.library) {
            Ok(()) => {
                self.save_error = None;
                Ok(())
            }
            Err(msg) => {
                self.save_error = Some(msg.to_string());
                Err(msg)
            }
        }
    }
}
