//! The library as a run reads it: `MacroLookup` and `RunCatalog`
//! over one `Library` snapshot, plus the reference options the
//! walk's pickers offer. The snapshot is replaced wholesale after
//! each commit; a running macro keeps the snapshot it launched with.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use sqyre_domain::{
    kind, EntityId, EntityKind, EntityName, Kind, NameKey, ProgramEntityKind, PROGRAM_DELIMITER,
};
use sqyre_persist::{DataDir, Library};
use sqyre_ports::{LookupError, MacroLookup, NamedMacro, RunCatalog};
use sqyre_ui::{RefOption, RefOptions};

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
    pub fn macro_id(&self, name: &NameKey) -> Option<sqyre_domain::EntityId<kind::Macro>> {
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
    fn programs(&self) -> &sqyre_domain::Entities<kind::Program, sqyre_domain::Program> {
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

/// Every item's icon variants, by the item's identity.
pub type ItemIcons = HashMap<EntityId<kind::Item>, sqyre_ui::ItemVariants>;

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

/// Every item's icon variants, by item, in the library's variant
/// order. A file that does not read keeps its place as empty bytes,
/// which show as no icon. Derived like [`load_program_icons`].
pub fn load_item_icons(library: &Library, data: &DataDir) -> ItemIcons {
    library
        .programs()
        .iter()
        .flat_map(|(_, program)| program.items.entries())
        .map(|(id, _, _)| {
            let variants = library
                .variant_files(data, id)
                .iter()
                .map(|path| Arc::from(std::fs::read(path).unwrap_or_default()))
                .collect();
            (id, variants)
        })
        .collect()
}

/// The icon of item `id`'s variant `variant`, when it reads.
pub fn variant_icon(
    library: &Library,
    icons: &ItemIcons,
    id: EntityId<kind::Item>,
    variant: &EntityName<kind::Variant>,
) -> Option<Arc<[u8]>> {
    let mut names = library.variants(id)?.iter();
    let at = names.position(|(name, _)| name.key() == variant.key())?;
    let bytes = icons.get(&id)?.get(at)?;
    (!bytes.is_empty()).then(|| bytes.clone())
}

/// The one icon that stands for item `id` beside its name: its
/// Original variant, or its first that reads.
pub fn item_icon(
    library: &Library,
    icons: &ItemIcons,
    id: EntityId<kind::Item>,
) -> Option<Arc<[u8]>> {
    let original = EntityName::new(sqyre_domain::ORIGINAL_VARIANT);
    variant_icon(library, icons, id, &original).or_else(|| {
        let mut variants = icons.get(&id)?.iter();
        variants.find(|bytes| !bytes.is_empty()).cloned()
    })
}

/// The reference text of `name` in `program`: `Program~Name`.
pub(crate) fn program_ref<K: Kind>(
    program: &EntityName<kind::Program>,
    name: &EntityName<K>,
) -> String {
    format!("{}{PROGRAM_DELIMITER}{}", program.as_str(), name.as_str())
}

/// Every item's program, identity and reference text, by program and then
/// by name.
pub(crate) fn item_refs(
    library: &Library,
) -> impl Iterator<Item = (&EntityName<kind::Program>, EntityId<kind::Item>, String)> {
    library.programs().iter().flat_map(|(program, held)| {
        let items = held.items.entries();
        items.map(move |(id, name, _)| (program, id, program_ref(program, name)))
    })
}

/// The pickers' options, precomputed from the snapshot: points and
/// search areas by program, items by program, and macros by name.
/// Wire text is `Program~Name` (a whole search area, no cells).
/// An item's option carries its icon from `item_icons`; one without,
/// and any other option naming (or reaching into) a program, carries
/// that program's from `icons`, for the picker to paint.
pub fn build_ref_options(
    library: &Library,
    icons: &HashMap<NameKey, Arc<[u8]>>,
    item_icons: &ItemIcons,
) -> RefOptions {
    let mut points: Vec<RefOption> = Vec::new();
    let mut areas: Vec<RefOption> = Vec::new();
    let items: Vec<RefOption> = item_refs(library)
        .map(|(program, id, wire)| {
            let icon =
                item_icon(library, item_icons, id).or_else(|| icons.get(program.key()).cloned());
            stamped(wire.clone(), wire, icon)
        })
        .collect();
    for (program_name, program) in library.programs().iter() {
        let icon = || icons.get(program_name.key()).cloned();
        let mut point_names: BTreeMap<NameKey, String> = BTreeMap::new();
        let mut area_names: BTreeMap<NameKey, String> = BTreeMap::new();
        for coordinates in program.coordinates.values() {
            for (name, _point) in coordinates.points.iter() {
                point_names.insert(name.key().clone(), program_ref(program_name, name));
            }
            for (name, _area) in coordinates.search_areas.iter() {
                area_names.insert(name.key().clone(), program_ref(program_name, name));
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

/// One reference option with its saved icon stamped, when it has
/// one.
fn stamped(label: String, wire: String, icon: Option<Arc<[u8]>>) -> RefOption {
    let option = RefOption::new(label, wire);
    match icon {
        Some(icon) => option.with_saved_icon(icon),
        None => option,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let options = build_ref_options(&Library::default(), &HashMap::new(), &HashMap::new());
        assert!(options.for_kind(EntityKind::Macro).is_empty());
        let _ = EntityName::<kind::Macro>::new("Farm");
    }
}
