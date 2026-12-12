//! Reading and writing `db.yaml`: the library's only way in and out.

use super::Library;
use crate::database::Database;
use crate::{db_path, PersistError, ProgramCatalog, Result};
use serde_yaml::Value;
use sqyre_ports::MonitorLayout;
use std::path::Path;

/// What `db.yaml` held when the library loaded.
#[derive(Debug, Clone)]
pub(super) enum Loaded {
    /// It loaded; its `programs:` as read, so a save keeps the program keys
    /// the catalog does not know.
    File { programs: Value },
    /// It did not load: the library refuses every save, so the file is never
    /// written over with less than it holds.
    NotLoaded,
}

impl Default for Loaded {
    fn default() -> Self {
        Self::File {
            programs: Value::Null,
        }
    }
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
        library.loaded = Loaded::File {
            programs: db.programs,
        };
        Ok(library)
    }

    /// Stands in for a `db.yaml` that did not load: empty, and every save
    /// is refused. Loading again replaces it.
    pub fn not_loaded() -> Self {
        Self {
            loaded: Loaded::NotLoaded,
            ..Self::default()
        }
    }

    /// Write the library to `db.yaml` in the data folder.
    pub fn save_default(&self) -> Result<()> {
        self.save_to(db_path())
    }

    /// Write the library to `path`, atomically.
    pub fn save_to(&self, path: impl AsRef<Path>) -> Result<()> {
        self.to_database()?.save_to_path(path)
    }

    /// The library as `db.yaml` text.
    pub fn to_yaml(&self) -> Result<String> {
        self.to_database()?.to_yaml()
    }

    fn to_database(&self) -> Result<Database> {
        let Loaded::File { programs } = &self.loaded else {
            return Err(PersistError::NotLoaded);
        };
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

    /// Seed the General program from the live monitor layout and save when
    /// it changed; `true` when it saved.
    pub fn prepare(&mut self, layout: &dyn MonitorLayout) -> Result<bool> {
        if !self.runtime().seed_general(layout)? {
            return Ok(false);
        }
        self.save_default()?;
        Ok(true)
    }
}
