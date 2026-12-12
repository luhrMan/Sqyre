//! On-disk macro database (`db.yaml`).

use crate::broken::BrokenEntry;
use crate::error::{PersistError, Result};
use crate::fs_util::atomic_write;
use crate::paths::{db_path, MAX_DB_YAML_BYTES, MAX_MACROS};
use crate::programs::ProgramCatalog;
use serde_yaml::{Mapping, Value};
use sqyre_domain::Macro;
use sqyre_serialize::{
    check_yaml_nesting_depth, check_yaml_safety, decode_macro_from_map, encode_macro_to_map,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// `db.yaml` as read and written: the codec behind [`crate::Library`].
#[derive(Debug, Clone, Default)]
pub(crate) struct Database {
    pub(crate) macros: BTreeMap<String, Macro>,
    /// Entries that do not decode, by name; never also in `macros`.
    pub(crate) broken: BTreeMap<String, BrokenEntry>,
    /// Programs as raw YAML; [`Self::program_catalog`] parses them.
    pub(crate) programs: Value,
}

impl Database {
    /// Parse `programs` into a [`ProgramCatalog`].
    pub(crate) fn program_catalog(&self) -> Result<ProgramCatalog> {
        ProgramCatalog::from_yaml_value(&self.programs)
    }

    /// Replace `programs` from a typed catalog, keeping the program keys it
    /// does not know.
    pub(crate) fn set_programs_from_catalog(&mut self, catalog: &ProgramCatalog) {
        self.programs = catalog.to_yaml_value(&self.programs);
    }

    pub(crate) fn load_from_path(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(path)?;
        Self::from_yaml(&text)
    }

    pub(crate) fn load_default() -> Result<Self> {
        Self::load_from_path(db_path())
    }

    /// Parse `db.yaml`. A macro entry that does not decode is kept in
    /// [`Self::broken`], so one bad entry neither locks the user out of the
    /// rest of the library nor is lost on the next save. A `programs:` value
    /// that does not parse fails the load, so it is never saved as empty.
    pub(crate) fn from_yaml(text: &str) -> Result<Self> {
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
                let key = BrokenEntry::name_of(k);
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
                            BrokenEntry {
                                key: k.clone(),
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
        ProgramCatalog::from_yaml_value(&programs)?;

        Ok(Self {
            macros,
            broken,
            programs,
        })
    }

    pub(crate) fn to_yaml(&self) -> Result<String> {
        let mut root = Mapping::new();
        let mut mm = Mapping::new();
        for (key, macro_) in &self.macros {
            let encoded = encode_macro_to_map(macro_)?;
            mm.insert(Value::String(key.clone()), Value::Mapping(encoded));
        }
        for entry in self.broken.values() {
            mm.insert(entry.key.clone(), entry.yaml.clone());
        }
        root.insert(Value::String("macros".into()), Value::Mapping(mm));
        root.insert(Value::String("programs".into()), self.programs.clone());
        Ok(serde_yaml::to_string(&Value::Mapping(root))?)
    }

    pub(crate) fn save_to_path(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        atomic_write(path, self.to_yaml()?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_that_are_not_a_mapping_fail_the_load() {
        for yaml in [
            "macros: {}\nprograms: [Game]\n",
            "macros: {}\nprograms: Game\n",
        ] {
            assert!(Database::from_yaml(yaml).is_err(), "{yaml:?} loaded");
        }
    }

    #[test]
    fn a_broken_macro_keeps_its_key_as_written() {
        let yaml = "macros:\n  1:\n    hotkey: [fn]\n";
        let db = Database::from_yaml(yaml).unwrap();
        assert!(db.broken.contains_key("1"));

        let saved = Database::from_yaml(&db.to_yaml().unwrap()).unwrap();

        assert_eq!(saved.broken["1"].key, Value::Number(1.into()));
    }
}
