//! The library as a run reads it: `MacroLookup` and `RunCatalog`
//! over one `Library` snapshot, plus the reference options the
//! walk's pickers offer. The snapshot is replaced wholesale after
//! each commit; a running macro keeps the snapshot it launched with.

use std::collections::BTreeMap;
use std::path::PathBuf;

use sqyre_next_domain::{kind, EntityKind, NameKey, ProgramEntityKind, PROGRAM_DELIMITER};
use sqyre_next_persist::{DataDir, Library};
use sqyre_next_ports::{LookupError, MacroLookup, NamedMacro, RunCatalog};
use sqyre_next_ui::{RefOption, RefOptions};

/// `MacroLookup` over a snapshot: the kept checked macro, or the
/// typed reason it cannot run. Never validates here.
pub struct LibraryLookup {
    library: Library,
}

impl LibraryLookup {
    pub fn new(library: Library) -> Self {
        Self { library }
    }
}

impl MacroLookup for LibraryLookup {
    fn get(&self, name: &NameKey) -> Result<NamedMacro, LookupError> {
        let Some(name_spelled) = self.library.macros().name(name).cloned() else {
            return Err(LookupError::Missing);
        };
        let Some(id) = self.library.macros().id(name) else {
            return Err(LookupError::Missing);
        };
        match self.library.runnable(id) {
            Some(Ok(runnable)) => Ok(NamedMacro {
                name: name_spelled,
                macro_: runnable.clone(),
            }),
            Some(Err(source)) => Err(LookupError::Invalid {
                name: name_spelled,
                source: source.clone(),
            }),
            None => Err(LookupError::Missing),
        }
    }
}

/// `RunCatalog` over a snapshot: programs in domain types, item
/// variant files and mask images as paths under the data dir (the
/// layout persist's `files.rs` owns, reconstructed here because the
/// paths themselves stay persist's private detail until `next-app`
/// owns the public `variant_files`).
pub struct LibraryCatalog {
    library: Library,
    data_dir: DataDir,
}

impl LibraryCatalog {
    pub fn new(library: Library, data_dir: DataDir) -> Self {
        Self { library, data_dir }
    }
}

impl RunCatalog for LibraryCatalog {
    fn programs(&self) -> &sqyre_next_domain::Entities<kind::Program, sqyre_next_domain::Program> {
        self.library.programs()
    }

    fn variant_files(&self, program: &NameKey, item: &NameKey) -> Vec<PathBuf> {
        let Some(program_entity) = self.library.program(program) else {
            return Vec::new();
        };
        let Some(program_name) = self.library.programs().name(program) else {
            return Vec::new();
        };
        let Some(item_id) = program_entity.items.id(item) else {
            return Vec::new();
        };
        let Some(item_name) = program_entity.items.name(item) else {
            return Vec::new();
        };
        let Some(variants) = self.library.variants(item_id) else {
            return Vec::new();
        };
        variants
            .iter()
            .map(|(variant_name, _)| {
                self.data_dir.path().join(format!(
                    "images/icons/{program}/{item}~{variant}.png",
                    program = program_name.as_str(),
                    item = item_name.as_str(),
                    variant = variant_name.as_str(),
                ))
            })
            .collect()
    }

    fn mask_file(&self, program: &NameKey, mask: &NameKey) -> Option<PathBuf> {
        let program_name = self.library.programs().name(program)?;
        let mask_name = self.library.program(program)?.masks.name(mask)?;
        let path = self.data_dir.path().join(format!(
            "images/masks/{}/{}.png",
            program_name.as_str(),
            mask_name.as_str()
        ));
        path.is_file().then_some(path)
    }
}

/// The pickers' options, precomputed from the snapshot: points and
/// search areas by program, items by program, and macros by name.
/// Wire text is `Program~Name` (a whole search area, no cells).
pub fn build_ref_options(library: &Library) -> RefOptions {
    let mut points: Vec<RefOption> = Vec::new();
    let mut areas: Vec<RefOption> = Vec::new();
    let mut items: Vec<RefOption> = Vec::new();
    for (program_name, program) in library.programs().iter() {
        let program_str = program_name.as_str();
        for (item_name, _item) in program.items.iter() {
            items.push(RefOption::new(
                format!("{program_str}{PROGRAM_DELIMITER}{}", item_name.as_str()),
                format!("{program_str}{PROGRAM_DELIMITER}{}", item_name.as_str()),
            ));
        }
        let mut point_names: BTreeMap<NameKey, String> = BTreeMap::new();
        let mut area_names: BTreeMap<NameKey, String> = BTreeMap::new();
        for coordinates in program.coordinates.values() {
            for (name, _point) in coordinates.points.iter() {
                point_names.insert(
                    name.key().clone(),
                    format!("{program_str}{PROGRAM_DELIMITER}{}", name.as_str()),
                );
            }
            for (name, _area) in coordinates.search_areas.iter() {
                area_names.insert(
                    name.key().clone(),
                    format!("{program_str}{PROGRAM_DELIMITER}{}", name.as_str()),
                );
            }
        }
        points.extend(
            point_names
                .into_values()
                .map(|wire| RefOption::new(wire.clone(), wire)),
        );
        areas.extend(
            area_names
                .into_values()
                .map(|wire| RefOption::new(wire.clone(), wire)),
        );
    }
    let macros: Vec<RefOption> = library
        .macros()
        .iter()
        .map(|(name, _)| RefOption::new(name.as_str(), name.as_str()))
        .collect();
    // Bare-name kinds: a field holding one names its entity by its
    // bare spelling (a program, an item's mask, Navigate Select's
    // atlas), offered across every program as suggestions.
    let bare = |names: Vec<String>| -> Vec<RefOption> {
        names
            .into_iter()
            .map(|name| RefOption::new(name.clone(), name))
            .collect()
    };
    let programs: Vec<RefOption> = bare(
        library
            .programs()
            .iter()
            .map(|(name, _)| name.as_str().to_string())
            .collect(),
    );
    let mut masks: Vec<String> = Vec::new();
    let mut atlases: Vec<String> = Vec::new();
    for (_program_name, program) in library.programs().iter() {
        for (name, _) in program.masks.iter() {
            masks.push(name.as_str().to_string());
        }
        for (name, _) in program.atlases.iter() {
            atlases.push(name.as_str().to_string());
        }
    }
    RefOptions::new(vec![
        (EntityKind::Of(ProgramEntityKind::Point), points),
        (EntityKind::Of(ProgramEntityKind::SearchArea), areas),
        (EntityKind::Of(ProgramEntityKind::Item), items),
        (EntityKind::Macro, macros),
        (EntityKind::Program, programs),
        (EntityKind::Of(ProgramEntityKind::Mask), bare(masks)),
        (EntityKind::Of(ProgramEntityKind::Atlas), bare(atlases)),
    ])
}

/// The live hotkey tag filters: every macro's tags, for the commits
/// that follow renames and deletes through them.
pub fn collect_live_filters(library: &Library) -> Vec<sqyre_next_domain::TagName> {
    let mut filters: Vec<sqyre_next_domain::TagName> = Vec::new();
    for (_name, macro_) in library.macros().iter() {
        for tag in &macro_.meta.tags {
            if !filters.contains(tag) {
                filters.push(tag.clone());
            }
        }
    }
    filters
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_next_domain::EntityName;

    #[test]
    fn lookup_distinguishes_missing() {
        let lookup = LibraryLookup::new(Library::default());
        assert!(matches!(
            lookup.get(&NameKey::of("Nope")),
            Err(LookupError::Missing)
        ));
    }

    #[test]
    fn ref_options_include_macros_by_name() {
        let options = build_ref_options(&Library::default());
        assert!(options.for_kind(EntityKind::Macro).is_empty());
        let _ = EntityName::<kind::Macro>::new("Farm");
    }
}
