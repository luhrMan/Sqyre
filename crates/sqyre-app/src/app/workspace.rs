//! Persistent working copy: the library handle and the macro selection.

use sqyre_persist::{ChangeReport, EntityOp, LibraryHandle, LiveHolders};
use sqyre_ui::macro_page::meta::MacroMetaUi;

pub(crate) struct Workspace {
    /// The working macros and catalog; a writable handle saves `db.yaml` on
    /// each commit and keeps the last save failure.
    pub(crate) library: LibraryHandle,
    pub(crate) selected_macro: usize,
    /// Non-fatal platform/session advisory (e.g. Wayland without X11).
    pub(crate) platform_warning: Option<String>,
    pub(crate) macro_meta: MacroMetaUi,
}

impl Workspace {
    /// Clamped index of the selected macro, or `None` when the list is empty.
    pub(crate) fn selected_macro_index(&self) -> Option<usize> {
        let n = self.library.macros().len();
        (n > 0).then(|| self.selected_macro.min(n - 1))
    }

    /// Apply `ops` through the library's writer, saving `db.yaml`; `live`
    /// follows the renames and deletes.
    pub(crate) fn commit(
        &mut self,
        ops: &[EntityOp],
        live: LiveHolders<'_>,
    ) -> Result<ChangeReport, sqyre_persist::PersistError> {
        self.library.writer()?.commit(ops, live)
    }

    /// Commit `ops` with no live holders; panics when refused.
    #[cfg(test)]
    pub(crate) fn commit_for_tests(&mut self, ops: &[EntityOp]) -> ChangeReport {
        self.commit(
            ops,
            LiveHolders {
                hotkey_tag_filters: &mut Vec::new(),
            },
        )
        .expect("the test ops commit")
    }

    /// Write the library to `db.yaml`.
    pub(crate) fn persist_database(&mut self) -> Result<(), sqyre_persist::PersistError> {
        self.library.writer()?.save()
    }
}
