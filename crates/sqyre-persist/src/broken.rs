//! `db.yaml` entries that do not load, kept as written.

use serde_yaml::Value;
use sqyre_domain::{EntityName, Kind};
use sqyre_serialize::{SerializeError, YamlValidateReport};
use std::sync::Arc;
use thiserror::Error;

/// A `db.yaml` entry of kind `K` that does not load. It stays in the
/// library as written: a save writes it back unchanged, key included, its
/// name stays taken, and it is no use until its YAML is fixed.
#[derive(Debug)]
pub struct BrokenEntry<K: Kind> {
    /// The name its key gives it ([`BrokenEntry::name_of`]).
    name: EntityName<K>,
    /// The key as written.
    key: Value,
    /// The value under the key, as written.
    yaml: Value,
    /// Why it does not load.
    error: Arc<EntryError>,
}

impl<K: Kind> Clone for BrokenEntry<K> {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            key: self.key.clone(),
            yaml: self.yaml.clone(),
            error: Arc::clone(&self.error),
        }
    }
}

/// Why one `db.yaml` entry does not load.
#[derive(Debug, Error)]
pub enum EntryError {
    /// An entry written earlier has the same name, in another spelling.
    #[error("“{earlier}” is the same name, written before it")]
    NameTaken { earlier: String },
    /// Its keys or values break the format.
    #[error("{}", .0.summary())]
    Schema(YamlValidateReport),
    #[error(transparent)]
    Decode(SerializeError),
}

impl<K: Kind> BrokenEntry<K> {
    pub(crate) fn new(key: Value, yaml: Value, error: EntryError) -> Self {
        Self {
            name: EntityName::new(Self::name_of(&key)),
            key,
            yaml,
            error: Arc::new(error),
        }
    }

    /// The name a key gives an entry: a text key as written, any other key
    /// by its YAML text.
    pub fn name_of(key: &Value) -> String {
        match key {
            Value::String(s) => s.clone(),
            other => serde_yaml::to_string(other)
                .map(|text| text.trim().to_string())
                .unwrap_or_default(),
        }
    }

    pub fn name(&self) -> &EntityName<K> {
        &self.name
    }

    /// Whether its key is `name`, spelled the same. Names compare by key,
    /// and an entry may be broken because another holds its name, so only
    /// the spelling tells the two apart.
    pub(crate) fn is_written(&self, name: &EntityName<K>) -> bool {
        self.name.as_str() == name.as_str()
    }

    /// Take the entry written as `name` out of `entries`, when there is one.
    pub(crate) fn take(entries: &mut Vec<Self>, name: &EntityName<K>) -> Option<Self> {
        let at = entries.iter().position(|b| b.is_written(name))?;
        Some(entries.remove(at))
    }

    pub fn error(&self) -> &EntryError {
        &self.error
    }

    /// The key and value as written, for the save.
    pub(crate) fn written(&self) -> (&Value, &Value) {
        (&self.key, &self.yaml)
    }

    /// The value as written, as text for the YAML Builder.
    pub fn yaml_text(&self) -> Result<String, serde_yaml::Error> {
        serde_yaml::to_string(&self.yaml)
    }
}
