//! `db.yaml` entries that do not decode, kept as written.

use serde_yaml::Value;

/// A `db.yaml` macro entry that does not decode. It stays in the library as
/// written: saving writes it back unchanged, its name stays taken, and it
/// cannot run until its YAML is fixed and applied.
#[derive(Debug, Clone, PartialEq)]
pub struct BrokenEntry {
    /// The entry's raw YAML (the value under its `macros:` key).
    pub yaml: Value,
    /// Why it does not decode.
    pub error: String,
}

impl BrokenEntry {
    /// The raw YAML as text, for the YAML Builder.
    pub fn yaml_text(&self) -> String {
        serde_yaml::to_string(&self.yaml).unwrap_or_default()
    }
}
