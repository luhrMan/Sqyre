//! Reading and writing `db.yaml`: the library's only way in and out.

use super::Library;
use crate::database::Database;
use crate::{db_path, ProgramCatalog, Result};
use serde_yaml::Value;
use std::path::Path;

/// The `programs:` `db.yaml` held when the library loaded, so a save keeps
/// the program keys the catalog does not know.
#[derive(Debug, Clone, Default)]
pub(super) struct Loaded {
    programs: Value,
}

impl Library {
    /// Load `db.yaml` from the data folder; a missing file is an empty
    /// library.
    pub fn load_default() -> Result<Self> {
        Self::load(db_path())
    }

    /// Load the `db.yaml` at `path`; a missing file is an empty library.
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        Self::from_database(Database::load_from_path(path)?)
    }

    /// Parse `db.yaml` text. An entry that does not decode is kept as a
    /// [`crate::BrokenEntry`]; a `programs:` that is not a mapping fails.
    pub fn from_yaml(text: &str) -> Result<Self> {
        Self::from_database(Database::from_yaml(text)?)
    }

    fn from_database(db: Database) -> Result<Self> {
        let catalog = ProgramCatalog::from_yaml_value(&db.programs)?;
        let mut library = Self::new(db.macros.into_values().collect(), db.broken, catalog);
        library.loaded = Loaded {
            programs: db.programs,
        };
        Ok(library)
    }

    /// Write the library to `path`, atomically.
    pub(crate) fn save_to(&self, path: impl AsRef<Path>) -> Result<()> {
        self.to_database()?.save_to_path(path)
    }

    /// The library as `db.yaml` text.
    pub fn to_yaml(&self) -> Result<String> {
        self.to_database()?.to_yaml()
    }

    fn to_database(&self) -> Result<Database> {
        let programs = &self.loaded.programs;
        Ok(Database {
            macros: self
                .macros
                .iter()
                .map(|m| (m.name.clone(), m.clone()))
                .collect(),
            broken: self.broken.clone(),
            programs: self.catalog.to_yaml_value(programs),
        })
    }
}
