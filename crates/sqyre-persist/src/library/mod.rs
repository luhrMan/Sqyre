//! The macro library and the program catalog: the entities a change goes
//! through.

pub(crate) mod entity;
mod ops;
mod runtime;
mod staged;

pub use ops::{ChangeReport, EntityOp, EntityValue, ProgramFields, Replace};

use crate::{BrokenMacro, ProgramCatalog};
use sqyre_domain::Macro;
use std::collections::BTreeMap;

/// The working macros (with the entries that did not load) and program
/// catalog, synced into the database at save.
#[derive(Debug, Clone, Default)]
pub struct Library {
    macros: Vec<Macro>,
    broken: BTreeMap<String, BrokenMacro>,
    catalog: ProgramCatalog,
    /// Variant file changes of the commit in progress (empty otherwise).
    staged: Vec<staged::Staged>,
    /// What the commits since the last [`Self::take_reports`] did.
    reports: Vec<ChangeReport>,
}

impl Library {
    /// The macros are kept in display-name order
    /// ([`sqyre_domain::cmp_display_name`]).
    pub fn new(
        macros: Vec<Macro>,
        broken: BTreeMap<String, BrokenMacro>,
        catalog: ProgramCatalog,
    ) -> Self {
        let mut library = Self {
            macros,
            broken,
            catalog,
            staged: Vec::new(),
            reports: Vec::new(),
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
    pub fn broken(&self) -> &BTreeMap<String, BrokenMacro> {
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
    pub fn take_reports(&mut self) -> Vec<ChangeReport> {
        std::mem::take(&mut self.reports)
    }

    /// For writers not yet moved onto the change pipeline
    /// (`docs/plans/entity-crud.md` Phase 4; removed in Phase 7).
    pub fn macros_mut(&mut self) -> &mut Vec<Macro> {
        &mut self.macros
    }

    /// See [`Self::macros_mut`].
    pub fn broken_mut(&mut self) -> &mut BTreeMap<String, BrokenMacro> {
        &mut self.broken
    }

    /// See [`Self::macros_mut`].
    pub fn catalog_mut(&mut self) -> &mut ProgramCatalog {
        &mut self.catalog
    }

    /// Both halves at once. See [`Self::macros_mut`].
    pub fn parts_mut(&mut self) -> (&mut Vec<Macro>, &mut ProgramCatalog) {
        (&mut self.macros, &mut self.catalog)
    }
}

#[cfg(test)]
mod tests;
