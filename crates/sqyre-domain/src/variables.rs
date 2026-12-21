//! Declared macro variables and runtime store.

use crate::{kind, EntityName};
use crate::{
    NameKey, ScalarValue, FOREACH_CELL_BUILTIN_VARS, FOREACH_ROW_BUILTIN_ROW,
    FOREACH_ROW_BUILTIN_ROW_COUNT,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// Image Search builtins set inside sub-actions.
pub const IMAGE_SEARCH_BUILTIN_VARS: [&str; 7] = [
    "StackMax",
    "Cols",
    "Rows",
    "ItemName",
    "VariantName",
    "ImagePixelWidth",
    "ImagePixelHeight",
];

/// Fixed descriptions for Image Search builtins (same order as [`IMAGE_SEARCH_BUILTIN_VARS`]).
const IMAGE_SEARCH_BUILTIN_DESCS: &[&str] = &[
    "Max stack depth for the matched image (Image Search)",
    "Column count of the matched grid (Image Search)",
    "Row count of the matched grid (Image Search)",
    "Name of the matched item (Image Search)",
    "Name of the matched icon variant, or empty for the default (Image Search)",
    "Template image width in pixels (Image Search)",
    "Template image height in pixels (Image Search)",
];

/// Fixed descriptions for ForEachCell builtins (same order as [`FOREACH_CELL_BUILTIN_VARS`]).
const FOREACH_CELL_BUILTIN_DESCS: &[&str] = &[
    "Cell center X in screen pixels (ForEachCell)",
    "Cell center Y in screen pixels (ForEachCell)",
    "Current 1-based row index in the Collection (ForEachCell)",
    "Current 1-based column index in the Collection (ForEachCell)",
    "Total cells in the selected range (ForEachCell)",
    "Current cell left edge in screen pixels (ForEachCell)",
    "Current cell top edge in screen pixels (ForEachCell)",
    "Current cell right edge in screen pixels (ForEachCell)",
    "Current cell bottom edge in screen pixels (ForEachCell)",
];

/// Name + description for a system-provided runtime variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltinVariableInfo {
    pub name: EntityName<kind::Variable>,
    pub description: &'static str,
}

/// Monitor builtin names for `num_monitors` displays (1-based).
/// When `num_monitors < 1`, returns names for one monitor.
pub fn monitor_builtin_var_names(num_monitors: usize) -> Vec<EntityName<kind::Variable>> {
    let n = num_monitors.max(1);
    let mut names = Vec::with_capacity(n * 2);
    for i in 1..=n {
        names.push(EntityName::<kind::Variable>::new(format!(
            "monitor{i}Width"
        )));
        names.push(EntityName::<kind::Variable>::new(format!(
            "monitor{i}Height"
        )));
    }
    names
}

/// Full reference catalog of builtins for the Variables panel (not filtered by macro content).
pub fn builtin_variable_catalog(num_monitors: usize) -> Vec<BuiltinVariableInfo> {
    let n = num_monitors.max(1);
    let mut out = Vec::with_capacity(
        n * 2 + IMAGE_SEARCH_BUILTIN_VARS.len() + 2 + FOREACH_CELL_BUILTIN_VARS.len(),
    );
    for i in 1..=n {
        out.push(BuiltinVariableInfo {
            name: EntityName::<kind::Variable>::new(format!("monitor{i}Width")),
            description: "Display width in pixels (set at macro start)",
        });
        out.push(BuiltinVariableInfo {
            name: EntityName::<kind::Variable>::new(format!("monitor{i}Height")),
            description: "Display height in pixels (set at macro start)",
        });
    }
    for (name, description) in IMAGE_SEARCH_BUILTIN_VARS
        .iter()
        .zip(IMAGE_SEARCH_BUILTIN_DESCS.iter())
    {
        out.push(BuiltinVariableInfo {
            name: EntityName::<kind::Variable>::new(*name),
            description,
        });
    }
    out.push(BuiltinVariableInfo {
        name: EntityName::<kind::Variable>::new(FOREACH_ROW_BUILTIN_ROW),
        description: "Current 1-based row index (ForEachRow)",
    });
    out.push(BuiltinVariableInfo {
        name: EntityName::<kind::Variable>::new(FOREACH_ROW_BUILTIN_ROW_COUNT),
        description: "Total row count of the driving source (ForEachRow)",
    });
    for (name, description) in FOREACH_CELL_BUILTIN_VARS
        .iter()
        .zip(FOREACH_CELL_BUILTIN_DESCS.iter())
    {
        out.push(BuiltinVariableInfo {
            name: EntityName::<kind::Variable>::new(*name),
            description,
        });
    }
    out
}

/// The set of known variable names, by [`NameKey`], with O(1) lookup.
///
/// Keeps the first-seen spelling of each key for display (autocomplete,
/// chips) via [`KnownVariableNames::iter`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KnownVariableNames {
    by_key: HashMap<NameKey, EntityName<kind::Variable>>,
}

impl KnownVariableNames {
    /// Insert `name`, keeping the first-seen spelling of a key already present.
    pub(crate) fn insert(&mut self, name: EntityName<kind::Variable>) {
        if name.key().is_empty() {
            return;
        }
        self.by_key.entry(name.key().clone()).or_insert(name);
    }

    /// True when a name with `key` is in the set, in O(1).
    pub fn contains(&self, key: &NameKey) -> bool {
        self.by_key.contains_key(key)
    }

    /// First-seen spellings, in arbitrary order.
    pub fn iter(&self) -> impl Iterator<Item = &EntityName<kind::Variable>> {
        self.by_key.values()
    }

    pub fn len(&self) -> usize {
        self.by_key.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }
}

impl FromIterator<EntityName<kind::Variable>> for KnownVariableNames {
    fn from_iter<T: IntoIterator<Item = EntityName<kind::Variable>>>(iter: T) -> Self {
        let mut out = Self::default();
        for name in iter {
            out.insert(name);
        }
        out
    }
}

/// Known-name set for known/unknown nested variable chips.
pub fn known_variable_set(
    names: impl IntoIterator<Item = EntityName<kind::Variable>>,
) -> KnownVariableNames {
    names.into_iter().collect()
}

/// True when a name with `key` is in the known set, in O(1).
pub fn is_known_variable(known: &KnownVariableNames, key: &NameKey) -> bool {
    known.contains(key)
}

/// True when `name` is a runtime builtin's (Image Search / ForEachRow /
/// ForEachCell / monitors), by [`NameKey`].
pub fn is_reserved_runtime_variable_name(name: &EntityName<kind::Variable>) -> bool {
    let key = name.key();
    if key.is_empty() {
        return false;
    }
    let fixed = IMAGE_SEARCH_BUILTIN_VARS
        .iter()
        .chain([FOREACH_ROW_BUILTIN_ROW, FOREACH_ROW_BUILTIN_ROW_COUNT].iter())
        .chain(FOREACH_CELL_BUILTIN_VARS.iter());
    if fixed.into_iter().any(|n| &NameKey::of(n) == key) {
        return true;
    }
    is_monitor_builtin(name.as_str().trim())
}

/// `monitor{N}Width` / `monitor{N}Height` for any positive `N`: the
/// prefix and suffix compared by [`NameKey`], `N` ASCII digits.
fn is_monitor_builtin(name: &str) -> bool {
    let chars: Vec<char> = name.chars().collect();
    let part = |range: std::ops::Range<usize>| -> NameKey {
        NameKey::of(&chars[range].iter().collect::<String>())
    };
    const PREFIX: usize = "monitor".len();
    ["width", "height"].iter().any(|suffix| {
        let n = suffix.len();
        chars.len() > PREFIX + n
            && part(0..PREFIX) == NameKey::of("monitor")
            && part(chars.len() - n..chars.len()) == NameKey::of(suffix)
            && chars[PREFIX..chars.len() - n]
                .iter()
                .all(char::is_ascii_digit)
    })
}

crate::string_enum! {
    /// Declared value type of a user-defined macro variable.
    #[derive(Default)]
    pub enum VariableType {
        #[default]
        Auto = "auto" => "Auto",
        Text = "text" => "Text",
        Number = "number" => "Number",
    }
}

/// A variable a macro declares, saved under its name in the macro's
/// `variables` mapping.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize, crate::Fields)]
pub struct VariableDecl {
    /// What kind of value it holds.
    #[serde(rename = "type", default)]
    #[field(label = "Type")]
    pub type_: VariableType,
    /// The value it holds when the macro starts.
    #[serde(
        rename = "initialvalue",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub initial_value: String,
    /// What the variable is for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

impl crate::Unused for VariableDecl {}

impl VariableDecl {
    pub fn initial_stored_value(&self) -> ScalarValue {
        match self.type_ {
            VariableType::Number => {
                let trimmed = self.initial_value.trim();
                if let Ok(i) = trimmed.parse::<i64>() {
                    return ScalarValue::Int(i);
                }
                if let Ok(f) = trimmed.parse::<f64>() {
                    return ScalarValue::Float(f);
                }
                ScalarValue::String(self.initial_value.clone())
            }
            _ => ScalarValue::String(self.initial_value.clone()),
        }
    }
}

/// Process-wide source of [`VariableStore::revision`] stamps.
///
/// Global (not per-store) so revisions from different stores never collide —
/// observers such as the live-variables sink compare a single last-seen stamp
/// while the executor switches between a caller's and a sub-macro's store.
static NEXT_STORE_REVISION: AtomicU64 = AtomicU64::new(1);

/// Runtime variable store (not persisted), keyed by [`NameKey`] for O(1)
/// get / set / delete. Keeps the spelling of a variable's first set.
#[derive(Debug, Clone, Default)]
pub struct VariableStore {
    entries: HashMap<NameKey, (EntityName<kind::Variable>, ScalarValue)>,
    /// Bumped whenever the contents actually change; see [`Self::revision`].
    revision: u64,
}

/// Contents only — [`VariableStore::revision`] is observer bookkeeping, not state.
impl PartialEq for VariableStore {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries
    }
}

impl VariableStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Opaque stamp that changes whenever the contents change.
    ///
    /// Lets observers skip work when nothing has been written since last time.
    /// Only equality is meaningful — do not compare with `<` / `>`.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn touch(&mut self) {
        self.revision = NEXT_STORE_REVISION.fetch_add(1, Ordering::Relaxed);
    }

    pub fn get(&self, key: &NameKey) -> Option<&ScalarValue> {
        self.entries.get(key).map(|(_, v)| v)
    }

    pub fn set(&mut self, name: impl Into<EntityName<kind::Variable>>, value: ScalarValue) {
        let name = name.into();
        match self.entries.get_mut(name.key()) {
            Some((_, v)) => {
                if *v == value {
                    return;
                }
                *v = value;
            }
            None => {
                self.entries.insert(name.key().clone(), (name, value));
            }
        }
        self.touch();
    }

    /// Remove the variable with `key`. No-op when it is missing.
    pub fn delete(&mut self, key: &NameKey) {
        if self.entries.remove(key).is_some() {
            self.touch();
        }
    }

    pub fn clear(&mut self) {
        if !self.entries.is_empty() {
            self.entries.clear();
            self.touch();
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&EntityName<kind::Variable>, &ScalarValue)> {
        self.entries.values().map(|(n, v)| (n, v))
    }
}

#[cfg(test)]
mod known_tests {
    use super::*;

    #[test]
    fn a_variable_is_one_name_per_key() {
        let mut vars = VariableStore::new();
        vars.set("Straße", ScalarValue::Int(1));
        vars.set(" STRASSE ", ScalarValue::Int(2));
        assert_eq!(vars.iter().count(), 1);
        assert_eq!(
            vars.get(&NameKey::of("strasse")),
            Some(&ScalarValue::Int(2))
        );
        let (name, _) = vars.iter().next().expect("one variable");
        assert_eq!(name.as_str(), "Straße", "the first spelling stays");
        vars.delete(&NameKey::of("STRASSE"));
        assert!(vars.get(&NameKey::of("Straße")).is_none());

        let known = known_variable_set(["Count", "COUNT"].map(EntityName::<kind::Variable>::new));
        assert_eq!(known.len(), 1);
        assert!(is_known_variable(&known, &NameKey::of("count")));
    }

    #[test]
    fn builtin_names_are_reserved_in_any_case() {
        for name in ["ROWCOUNT", " stackmax", "Monitor2WIDTH", "monitor10height"] {
            assert!(
                is_reserved_runtime_variable_name(&EntityName::<kind::Variable>::new(name)),
                "{name}"
            );
        }
        for name in ["monitorWidth", "monitor2", "monitorxwidth", "count", ""] {
            assert!(
                !is_reserved_runtime_variable_name(&EntityName::<kind::Variable>::new(name)),
                "{name}"
            );
        }
    }

    #[test]
    fn monitor_builtin_names_scale_with_count() {
        let names = |n| -> Vec<String> {
            monitor_builtin_var_names(n)
                .iter()
                .map(ToString::to_string)
                .collect()
        };
        assert_eq!(
            names(2),
            vec![
                "monitor1Width",
                "monitor1Height",
                "monitor2Width",
                "monitor2Height",
            ]
        );
        assert_eq!(names(0), vec!["monitor1Width", "monitor1Height"]);
    }

    #[test]
    fn builtin_catalog_includes_monitors_image_search_and_foreach() {
        let cat = builtin_variable_catalog(2);
        let names: Vec<&str> = cat.iter().map(|b| b.name.as_str()).collect();
        assert!(names.contains(&"monitor1Width"));
        assert!(names.contains(&"monitor2Height"));
        assert!(names.contains(&"StackMax"));
        assert!(names.contains(&"Row"));
        assert!(names.contains(&"RowCount"));
        assert!(names.contains(&"CellX"));
        assert!(names.contains(&"CellCount"));
        assert_eq!(
            cat.len(),
            2 * 2 + IMAGE_SEARCH_BUILTIN_VARS.len() + 2 + FOREACH_CELL_BUILTIN_VARS.len()
        );
    }
}
