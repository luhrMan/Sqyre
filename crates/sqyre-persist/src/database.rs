//! On-disk macro database (`db.yaml`).

use crate::error::{PersistError, Result};
use crate::fs_util::atomic_write;
use crate::paths::{db_path, initialize_directories, MAX_DB_YAML_BYTES, MAX_MACROS};
use crate::programs::ProgramCatalog;
use serde_yaml::{Mapping, Value};
use sqyre_domain::Macro;
use sqyre_serialize::{
    check_yaml_nesting_depth, check_yaml_safety, decode_macro_from_map, encode_macro_to_map,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A `db.yaml` macro entry that does not decode. It stays in the library as
/// written: saving writes it back unchanged, its name stays taken, and it
/// cannot run until its YAML is fixed and applied.
#[derive(Debug, Clone, PartialEq)]
pub struct BrokenMacro {
    /// The entry's raw YAML (the value under its `macros:` key).
    pub yaml: Value,
    /// Why it does not decode.
    pub error: String,
}

impl BrokenMacro {
    /// The raw YAML as text, for the YAML Builder.
    pub fn yaml_text(&self) -> String {
        serde_yaml::to_string(&self.yaml).unwrap_or_default()
    }
}

/// In-memory view of `db.yaml`.
#[derive(Debug, Clone, Default)]
pub struct Database {
    pub macros: BTreeMap<String, Macro>,
    /// Entries that do not decode, by name; never also in `macros`.
    pub broken: BTreeMap<String, BrokenMacro>,
    /// Programs remain as raw YAML; use [`Self::program_catalog`] for lookups.
    pub programs: Value,
    /// Parsed catalog cache; invalidated when `programs` is replaced via known mutators.
    pub(crate) catalog_cache: RefCell<Option<Arc<ProgramCatalog>>>,
    /// Set by [`Self::not_loaded`]: every save is refused.
    pub(crate) not_loaded: bool,
}

impl Database {
    /// Stands in for a `db.yaml` that did not load. It holds nothing and
    /// refuses every save, so the file on disk is never written over with
    /// less than it holds. Loading again replaces it.
    pub fn not_loaded() -> Self {
        Self {
            not_loaded: true,
            ..Self::default()
        }
    }

    /// Parse (or reuse the cached parse of) `programs` into a [`ProgramCatalog`].
    ///
    /// Returns a shared `Arc` so cache hits are a refcount bump rather than a deep clone;
    /// callers that need an owned, mutable catalog should use `Arc::unwrap_or_clone`.
    pub fn program_catalog(&self) -> Result<Arc<ProgramCatalog>> {
        if let Some(cached) = self.catalog_cache.borrow().as_ref() {
            return Ok(Arc::clone(cached));
        }
        let catalog = Arc::new(ProgramCatalog::from_yaml_value(&self.programs)?);
        *self.catalog_cache.borrow_mut() = Some(Arc::clone(&catalog));
        Ok(catalog)
    }

    fn invalidate_catalog_cache(&mut self) {
        *self.catalog_cache.get_mut() = None;
    }

    /// Replace `programs` from a typed catalog, preserving masks/collections/atlases via merge.
    pub fn set_programs_from_catalog(&mut self, catalog: &ProgramCatalog) {
        self.programs = catalog.to_yaml_value(&self.programs);
        self.invalidate_catalog_cache();
    }

    /// Replace the macros map from an ordered list (keyed by macro name).
    /// Broken entries stay; a macro takes the place of a broken one by name.
    pub fn replace_macros(&mut self, macros: impl IntoIterator<Item = Macro>) {
        self.macros = macros.into_iter().map(|m| (m.name.clone(), m)).collect();
        self.broken
            .retain(|name, _| !self.macros.contains_key(name));
    }

    /// Whether a macro or a broken entry holds `name`.
    pub fn has_macro_name(&self, name: &str) -> bool {
        self.macros.contains_key(name) || self.broken.contains_key(name)
    }

    pub fn load_from_path(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(path)?;
        Self::from_yaml(&text)
    }

    pub fn load_default() -> Result<Self> {
        Self::load_from_path(db_path())
    }

    /// Parse `db.yaml` bytes (UTF-8). Used by WASM import and tests.
    pub fn from_yaml_bytes(bytes: &[u8]) -> Result<Self> {
        let text = std::str::from_utf8(bytes).map_err(PersistError::Utf8)?;
        Self::from_yaml(text)
    }

    /// Serialize to YAML bytes (UTF-8). Used by WASM export.
    pub fn to_yaml_bytes(&self) -> Result<Vec<u8>> {
        Ok(self.to_yaml()?.into_bytes())
    }

    /// Parse `db.yaml`. A macro entry that does not decode is kept in
    /// [`Self::broken`], so one bad entry neither locks the user out of the
    /// rest of the library nor is lost on the next save. A `programs:` value
    /// that does not parse fails the load, so it is never saved as empty.
    pub fn from_yaml(text: &str) -> Result<Self> {
        if text.len() > MAX_DB_YAML_BYTES {
            return Err(PersistError::Message(format!(
                "db.yaml too large ({} bytes; max {MAX_DB_YAML_BYTES})",
                text.len()
            )));
        }
        check_yaml_safety(text)?;
        let root: Value = serde_yaml::from_str(text)?;
        check_yaml_nesting_depth(&root)?;
        let mapping = root
            .as_mapping()
            .ok_or_else(|| PersistError::InvalidShape("db.yaml root must be a mapping".into()))?;

        let mut macros = BTreeMap::new();
        let mut broken = BTreeMap::new();
        if let Some(Value::Mapping(mm)) = mapping.get(Value::String("macros".into())) {
            if mm.len() > MAX_MACROS {
                return Err(PersistError::Message(format!(
                    "too many macros ({}; max {MAX_MACROS})",
                    mm.len()
                )));
            }
            for (k, v) in mm {
                // A non-string key names the entry by its YAML text.
                let key = match k {
                    Value::String(s) => s.clone(),
                    other => serde_yaml::to_string(other)
                        .unwrap_or_default()
                        .trim()
                        .to_string(),
                };
                match decode_macro_from_map(v) {
                    Ok(mut macro_) => {
                        if macro_.name.is_empty() {
                            macro_.name = key.clone();
                        }
                        // Structural validation is surfaced in the UI on the macro /
                        // action rows — do not turn it into an app-wide load banner.
                        macros.insert(key, macro_);
                    }
                    Err(e) => {
                        broken.insert(
                            key,
                            BrokenMacro {
                                yaml: v.clone(),
                                error: e.to_string(),
                            },
                        );
                    }
                }
            }
        }

        let programs = mapping
            .get(Value::String("programs".into()))
            .cloned()
            .unwrap_or(Value::Mapping(Mapping::new()));
        let catalog = ProgramCatalog::from_yaml_value(&programs)?;

        Ok(Self {
            macros,
            broken,
            programs,
            catalog_cache: RefCell::new(Some(Arc::new(catalog))),
            not_loaded: false,
        })
    }

    pub fn to_yaml(&self) -> Result<String> {
        let mut root = Mapping::new();
        let mut mm = Mapping::new();
        for (key, macro_) in &self.macros {
            let encoded = encode_macro_to_map(macro_)?;
            mm.insert(Value::String(key.clone()), Value::Mapping(encoded));
        }
        for (key, entry) in &self.broken {
            mm.insert(Value::String(key.clone()), entry.yaml.clone());
        }
        root.insert(Value::String("macros".into()), Value::Mapping(mm));
        root.insert(Value::String("programs".into()), self.programs.clone());
        Ok(serde_yaml::to_string(&Value::Mapping(root))?)
    }

    pub fn save_to_path(&self, path: impl AsRef<Path>) -> Result<()> {
        if self.not_loaded {
            return Err(PersistError::NotLoaded);
        }
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        atomic_write(path, self.to_yaml()?)?;
        Ok(())
    }

    pub fn save_default(&self) -> Result<()> {
        self.save_to_path(db_path())
    }

    pub fn macro_names(&self) -> Vec<String> {
        self.macros.keys().cloned().collect()
    }
}

/// Ensure `db.yaml` exists with empty macros/programs.
pub fn ensure_db_file() -> Result<PathBuf> {
    initialize_directories()?;
    let path = db_path();
    if !path.exists() {
        let db = Database::default();
        db.save_to_path(&path)?;
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_that_do_not_parse_fail_the_load() {
        for yaml in [
            "macros: {}\nprograms: [Game]\n",
            "macros: {}\nprograms: {1: {}}\n",
        ] {
            assert!(Database::from_yaml(yaml).is_err(), "{yaml:?} loaded");
        }
    }

    #[test]
    fn a_database_that_did_not_load_never_saves() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db.yaml");
        let on_disk = "macros: {}\nprograms: [Game]\n";
        fs::write(&path, on_disk).unwrap();

        let refused = Database::not_loaded().save_to_path(&path);

        assert!(
            matches!(refused, Err(PersistError::NotLoaded)),
            "{refused:?}"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), on_disk);
    }
}
