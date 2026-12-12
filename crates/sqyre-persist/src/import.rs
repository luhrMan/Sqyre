//! Merge two [`Database`] values preferring the imported side on conflicts.

use crate::database::Database;
use crate::error::{PersistError, Result};
use serde_yaml::{Mapping, Value};

/// How a backup import applies an archive to the live data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportMode {
    /// Replace the live data tree with the archive.
    Overwrite,
    /// Merge macros/programs/assets preferring the archive; replace `settings.yaml`.
    Merge,
}

/// Deep-merge `imported` into `live`. Same-name macros and program entities take
/// the imported value; live-only entries are kept.
pub fn merge_databases_prefer_imported(live: &Database, imported: &Database) -> Result<Database> {
    let live_cat = live.program_catalog().map_err(|e| {
        PersistError::Message(format!("live db programs invalid during merge: {e}"))
    })?;
    let imported_cat = imported.program_catalog().map_err(|e| {
        PersistError::Message(format!("imported db programs invalid during merge: {e}"))
    })?;
    let merged_cat = live_cat.merge_prefer_imported(&imported_cat);

    // A name the archive holds, as a macro or a broken entry, takes the
    // archive's entry.
    let mut macros = live.macros.clone();
    let mut broken = live.broken.clone();
    for name in imported.macros.keys().chain(imported.broken.keys()) {
        macros.remove(name);
        broken.remove(name);
    }
    macros.extend(imported.macros.clone());
    broken.extend(imported.broken.clone());

    let mut out = Database {
        macros,
        broken,
        programs: merge_programs_yaml(&live.programs, &imported.programs),
        catalog_cache: std::cell::RefCell::new(None),
        // Merging into a library that did not load must not save over it.
        not_loaded: live.not_loaded,
    };
    out.set_programs_from_catalog(&merged_cat);
    Ok(out)
}

/// Overlay imported program YAML keys onto live (imported wins on clash).
fn merge_programs_yaml(live: &Value, imported: &Value) -> Value {
    let mut out = match live {
        Value::Mapping(m) => m.clone(),
        _ => Mapping::new(),
    };
    if let Value::Mapping(imp) = imported {
        for (k, v) in imp {
            out.insert(k.clone(), v.clone());
        }
    }
    Value::Mapping(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BrokenEntry;
    use sqyre_domain::{Macro, ScalarValue};

    fn db_with_macro(name: &str, delay: i32) -> Database {
        let m = Macro::new(name, delay, Vec::new());
        let mut db = Database::default();
        db.macros.insert(name.into(), m);
        db
    }

    #[test]
    fn macros_prefer_imported_and_keep_live_only() {
        let live = db_with_macro("A", 10);
        let mut imported = db_with_macro("A", 99);
        imported
            .macros
            .insert("B".into(), Macro::new("B", 0, Vec::new()));

        let merged = merge_databases_prefer_imported(&live, &imported).unwrap();
        assert_eq!(merged.macros["A"].global_delay, 99);
        assert!(merged.macros.contains_key("B"));
    }

    #[test]
    fn broken_entries_merge_by_name_like_macros() {
        let broken = |name: &str| BrokenEntry {
            key: Value::String(name.into()),
            yaml: Value::Null,
            error: "bad".into(),
        };
        let mut live = db_with_macro("A", 10);
        live.broken.insert("B".into(), broken("B"));
        let mut imported = db_with_macro("B", 99);
        imported.broken.insert("A".into(), broken("A"));

        let merged = merge_databases_prefer_imported(&live, &imported).unwrap();
        assert!(merged.broken.contains_key("A") && !merged.macros.contains_key("A"));
        assert!(merged.macros.contains_key("B") && !merged.broken.contains_key("B"));
    }

    #[test]
    fn broken_programs_merge_by_name_like_programs() {
        let live = Database::from_yaml("programs:\n  A: {}\n  B: [live]\n").unwrap();
        let imported = Database::from_yaml("programs:\n  A: [imported]\n  B: {}\n").unwrap();

        let merged = merge_databases_prefer_imported(&live, &imported).unwrap();

        let catalog = merged.program_catalog().unwrap();
        assert!(catalog.get("A").is_none());
        assert_eq!(
            catalog.broken()["A"].yaml,
            serde_yaml::from_str::<Value>("[imported]").unwrap()
        );
        assert!(catalog.get("B").is_some() && !catalog.broken().contains_key("B"));
    }

    #[test]
    fn programs_merge_nested_prefer_imported() {
        let live = Database::from_yaml(
            r#"
macros: {}
programs:
  Game:
    items: {}
    processpath: /live/game
    coordinates:
      1920x1080:
        points:
          Spawn: { x: 1, y: 2 }
          Keep: { x: 3, y: 4 }
"#,
        )
        .unwrap();
        let imported = Database::from_yaml(
            r#"
macros: {}
programs:
  Game:
    items: {}
    processpath: /imported/game
    coordinates:
      1920x1080:
        points:
          Spawn: { x: 9, y: 9 }
          New: { x: 5, y: 6 }
  Other:
    items: {}
"#,
        )
        .unwrap();

        let merged = merge_databases_prefer_imported(&live, &imported).unwrap();
        let cat = merged.program_catalog().unwrap();
        let game = cat.get("Game").unwrap();
        assert_eq!(game.process_path, "/imported/game");
        assert_eq!(game.points["1920x1080"]["Spawn"].x, ScalarValue::Int(9));
        assert!(game.points["1920x1080"].contains_key("Keep"));
        assert!(game.points["1920x1080"].contains_key("New"));
        assert!(cat.get("Other").is_some());
    }
}
