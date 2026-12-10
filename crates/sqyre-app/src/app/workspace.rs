//! Persistent working copy: database, macros, catalog, and selection.

use sqyre_domain::Macro;
use sqyre_persist::{Database, ProgramCatalog};
use sqyre_ui::macro_page::meta::MacroMetaUi;

pub(crate) struct Workspace {
    pub(crate) db: Database,
    /// Mutable source of truth for macro trees; synced into `db` only at save time.
    pub(crate) macros: Vec<Macro>,
    pub(crate) catalog: ProgramCatalog,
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
        (!self.macros.is_empty()).then(|| self.selected_macro.min(self.macros.len() - 1))
    }

    /// Whether a macro other than the one at `except`, or a broken entry,
    /// holds `name`.
    pub(crate) fn macro_name_taken(&self, name: &str, except: Option<usize>) -> bool {
        self.db.broken.contains_key(name)
            || self
                .macros
                .iter()
                .enumerate()
                .any(|(i, m)| Some(i) != except && m.name == name)
    }

    /// Sync working macros + catalog into `db` and write `db.yaml`.
    pub(crate) fn persist_database(&mut self) -> Result<(), sqyre_persist::PersistError> {
        match self.db.save_working_copy(&self.macros, &self.catalog) {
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
