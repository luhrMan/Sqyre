//! The macro library and the program catalog: the entities a change goes
//! through.

use crate::ProgramCatalog;
use sqyre_domain::Macro;

/// The working macros and program catalog, synced into the database at save.
#[derive(Debug, Clone, Default)]
pub struct Library {
    macros: Vec<Macro>,
    catalog: ProgramCatalog,
}

impl Library {
    pub fn new(macros: Vec<Macro>, catalog: ProgramCatalog) -> Self {
        Self { macros, catalog }
    }

    pub fn macros(&self) -> &[Macro] {
        &self.macros
    }

    pub fn catalog(&self) -> &ProgramCatalog {
        &self.catalog
    }

    /// For writers not yet moved onto the change pipeline
    /// (`docs/plans/entity-crud.md` Phase 4; removed in Phase 7).
    pub fn macros_mut(&mut self) -> &mut Vec<Macro> {
        &mut self.macros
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
