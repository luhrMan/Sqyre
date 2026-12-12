//! The macro library and the program catalog: the entities a change goes
//! through.

pub(crate) mod entity;
mod file;
mod handle;
mod ops;
mod runtime;
mod staged;

pub use handle::{LibraryHandle, LiveHolders, Saves, Writer};
pub use ops::{ChangeReport, EntityOp, EntityValue, ProgramFields, Replace};
pub use runtime::RuntimeCatalog;

use crate::{BrokenEntry, ProgramCatalog};
use sqyre_domain::Macro;
use std::collections::BTreeMap;

/// The working macros (with the entries that did not load) and program
/// catalog. [`Self::load_default`] reads them from `db.yaml` and
/// [`Self::save_default`] writes them back.
#[derive(Debug, Clone, Default)]
pub struct Library {
    macros: Vec<Macro>,
    broken: BTreeMap<String, BrokenEntry>,
    catalog: ProgramCatalog,
    /// Variant file changes of the commit in progress (empty otherwise).
    staged: Vec<staged::Staged>,
    /// What the commits since the last [`Self::take_reports`] did.
    reports: Vec<ChangeReport>,
    /// What `db.yaml` held at load, and whether it loaded.
    loaded: file::Loaded,
}

impl Library {
    /// The macros are kept in display-name order
    /// ([`sqyre_domain::cmp_display_name`]).
    pub fn new(
        macros: Vec<Macro>,
        broken: BTreeMap<String, BrokenEntry>,
        catalog: ProgramCatalog,
    ) -> Self {
        let mut library = Self {
            macros,
            broken,
            catalog,
            staged: Vec::new(),
            reports: Vec::new(),
            loaded: file::Loaded::default(),
        };
        library.sort_macros();
        library
    }

    fn sort_macros(&mut self) {
        self.macros
            .sort_by(|a, b| sqyre_domain::cmp_display_name(&a.name, &b.name));
    }

    pub fn macros(&self) -> &[Macro] {
        &self.macros
    }

    /// Macro entries that did not load, by name; kept as written.
    pub fn broken(&self) -> &BTreeMap<String, BrokenEntry> {
        &self.broken
    }

    /// Whether a macro other than the one at `except`, or a broken entry,
    /// holds `name`.
    pub fn macro_name_taken(&self, name: &str, except: Option<usize>) -> bool {
        self.broken.contains_key(name)
            || self
                .macros
                .iter()
                .enumerate()
                .any(|(i, m)| Some(i) != except && m.name == name)
    }

    pub fn catalog(&self) -> &ProgramCatalog {
        &self.catalog
    }

    /// The reports of the commits since the last call, oldest first, for
    /// the views that follow changes.
    pub(crate) fn take_reports(&mut self) -> Vec<ChangeReport> {
        std::mem::take(&mut self.reports)
    }

    /// The macros, to edit in place: their actions, tags, hotkeys and
    /// variables. Adding, removing and renaming macros go through
    /// [`Self::commit`].
    pub(crate) fn macros_mut(&mut self) -> &mut [Macro] {
        &mut self.macros
    }

    /// [`Self::macros_mut`] with the catalog to read beside them.
    pub(crate) fn macros_mut_and_catalog(&mut self) -> (&mut [Macro], &ProgramCatalog) {
        (&mut self.macros, &self.catalog)
    }
}

impl ProgramCatalog {
    /// This catalog with `ops` applied, committed by a library holding only
    /// it: how a catalog is built outside this crate. No database is saved,
    /// but files the ops move (a rename's, a delete's) move under the
    /// catalog's images root.
    pub fn with(self, ops: &[EntityOp]) -> crate::Result<Self> {
        let mut library = Library::new(Vec::new(), BTreeMap::new(), self);
        library.commit(ops, &mut [], |_| Ok(()))?;
        Ok(library.catalog)
    }

    /// [`Self::with`] in place; on an error the catalog is as it was.
    pub fn apply(&mut self, ops: &[EntityOp]) -> crate::Result<()> {
        *self = self.clone().with(ops)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
