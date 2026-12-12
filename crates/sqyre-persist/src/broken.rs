//! `db.yaml` entries that do not decode, kept as written.

use serde_yaml::Value;

/// A `db.yaml` macro entry that does not decode. It stays in the library as
/// written: saving writes it back unchanged, key included, its name stays
/// taken, and it cannot run until its YAML is fixed and applied.
#[derive(Debug, Clone, PartialEq)]
pub struct BrokenEntry {
    /// The entry's key as written; its name is [`Self::name_of`] this key.
    pub key: Value,
    /// The entry's raw YAML (the value under its `macros:` key).
    pub yaml: Value,
    /// Why it does not decode.
    pub error: String,
}

impl BrokenEntry {
    /// The name an entry's key gives it: a string key as is, any other key
    /// by its YAML text.
    pub fn name_of(key: &Value) -> String {
        match key {
            Value::String(s) => s.clone(),
            other => serde_yaml::to_string(other)
                .unwrap_or_default()
                .trim()
                .to_string(),
        }
    }

    /// The raw YAML as text, for the YAML Builder.
    pub fn yaml_text(&self) -> String {
        serde_yaml::to_string(&self.yaml).unwrap_or_default()
    }
}
