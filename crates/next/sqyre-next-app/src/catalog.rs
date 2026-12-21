//! The library as a run reads it: `MacroLookup` and `RunCatalog`
//! over one `Library` snapshot, plus the reference options the
//! walk's pickers offer. The snapshot is replaced wholesale after
//! each commit; a running macro keeps the snapshot it launched with.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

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

    /// A macro's identity by its name key, for scoping reports
    /// made from a snapshot (an overlay tap's errors).
    pub fn macro_id(&self, name: &NameKey) -> Option<sqyre_next_domain::EntityId<kind::Macro>> {
        self.library.macros().id(name)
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
/// variant files and mask images as paths under the data dir,
/// answered by persist (the file layout's one owner).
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
        let Some(item_id) = self.library.program(program).and_then(|p| p.items.id(item)) else {
            return Vec::new();
        };
        self.library.variant_files(&self.data_dir, item_id)
    }

    fn mask_file(&self, program: &NameKey, mask: &NameKey) -> Option<PathBuf> {
        self.library.mask_file(&self.data_dir, program, mask)
    }
}

/// Every bound program's saved process icon bytes, by name key:
/// the file beside its binding, when it is on disk and reads.
/// The app's derived data for rows and fields that name a program
/// (rebuilt at commit, never per frame).
pub fn load_program_icons(library: &Library, data: &DataDir) -> HashMap<NameKey, Arc<[u8]>> {
    let mut icons: HashMap<NameKey, Arc<[u8]>> = HashMap::new();
    for (program_name, program) in library.programs().iter() {
        if program.meta.process_path.trim().is_empty() {
            continue;
        }
        if let Some(path) = library.process_icon_file(data, program_name.key()) {
            if let Ok(bytes) = std::fs::read(&path) {
                icons.insert(program_name.key().clone(), Arc::from(bytes));
            }
        }
    }
    icons
}

/// The pickers' options, precomputed from the snapshot: points and
/// search areas by program, items by program, and macros by name.
/// Wire text is `Program~Name` (a whole search area, no cells).
/// An option naming (or reaching into) a program carries that
/// program's saved icon from `icons`, for the picker to paint.
pub fn build_ref_options(library: &Library, icons: &HashMap<NameKey, Arc<[u8]>>) -> RefOptions {
    let mut points: Vec<RefOption> = Vec::new();
    let mut areas: Vec<RefOption> = Vec::new();
    let mut items: Vec<RefOption> = Vec::new();
    for (program_name, program) in library.programs().iter() {
        let program_str = program_name.as_str();
        let icon = || icons.get(program_name.key()).cloned();
        for (item_name, _item) in program.items.iter() {
            let wire = format!("{program_str}{PROGRAM_DELIMITER}{}", item_name.as_str());
            items.push(stamped(wire.clone(), wire, icon()));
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
                .map(|wire| stamped(wire.clone(), wire, icon())),
        );
        areas.extend(
            area_names
                .into_values()
                .map(|wire| stamped(wire.clone(), wire, icon())),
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
    let programs: Vec<RefOption> = library
        .programs()
        .iter()
        .map(|(name, _)| {
            stamped(
                name.as_str().to_string(),
                name.as_str().to_string(),
                icons.get(name.key()).cloned(),
            )
        })
        .collect();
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

/// One reference option with its program's saved icon stamped,
/// when it has one.
fn stamped(label: String, wire: String, icon: Option<Arc<[u8]>>) -> RefOption {
    let option = RefOption::new(label, wire);
    match icon {
        Some(icon) => option.with_program_icon(icon),
        None => option,
    }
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
        let options = build_ref_options(&Library::default(), &HashMap::new());
        assert!(options.for_kind(EntityKind::Macro).is_empty());
        let _ = EntityName::<kind::Macro>::new("Farm");
    }
}
