//! What a run reads from the library: macros by name, and the programs their
//! actions refer to.
//!
//! The executor never depends on persist: `next-app` implements these over a
//! library snapshot (owner, 2026-12-12, `structure/plans/next-run.md`
//! decision 4).

use sqyre_next_domain::{kind, Entities, EntityName, NameKey, Program};
use sqyre_next_validate::{RunnableMacro, ValidateError};
use std::path::PathBuf;
use std::sync::Arc;
use thiserror::Error;

/// Why a macro cannot be run by name.
#[derive(Debug, Clone, Error)]
pub enum LookupError {
    /// No macro has that name.
    #[error("no macro has that name")]
    Missing,
    /// The macro exists but did not pass its check.
    #[error("macro {name} cannot run")]
    Invalid {
        name: EntityName<kind::Macro>,
        #[source]
        source: Arc<ValidateError>,
    },
}

/// A macro as a run gets it: its name as spelled, which the macro itself
/// does not hold (a macro's name is its library key), and the macro as the
/// library checked it.
#[derive(Debug, Clone)]
pub struct NamedMacro {
    pub name: EntityName<kind::Macro>,
    pub macro_: RunnableMacro,
}

/// Macros by name, as the library checked them.
///
/// It gives the [`RunnableMacro`] the library keeps and never checks a macro
/// itself (I4): one gate, built at load and at each commit.
pub trait MacroLookup: Send + Sync {
    fn get(&self, name: &NameKey) -> Result<NamedMacro, LookupError>;
}

/// The programs a run reads, and where their image files are.
pub trait RunCatalog: Send + Sync {
    /// Every program, with its points, search areas, items, masks and
    /// atlases.
    fn programs(&self) -> &Entities<kind::Program, Program>;

    /// The image files of an item's icon variants, Original included, in
    /// variant-name order; empty when the item has none.
    fn variant_files(&self, program: &NameKey, item: &NameKey) -> Vec<PathBuf>;

    /// A mask's image file, when it has one.
    fn mask_file(&self, program: &NameKey, mask: &NameKey) -> Option<PathBuf>;
}
