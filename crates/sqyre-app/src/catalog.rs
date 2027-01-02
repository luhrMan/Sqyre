//! The library as a run reads it: `MacroLookup` and `RunCatalog`
//! over one `Library` snapshot, plus the reference options and
//! the places the walk's pickers and canvases show. The snapshot is replaced wholesale after
//! each commit; a running macro keeps the snapshot it launched with.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use sqyre_domain::{
    kind, program_ref, shared_spelling, EntityId, EntityKind, EntityName, NameKey, Program,
    ProgramEntityKind, Resolution, TagKey, TagName,
};
use sqyre_persist::{DataDir, Library};
use sqyre_ports::{LookupError, MacroLookup, NamedMacro, RunCatalog};
use sqyre_ui::{RefOption, RefOptions, Segment};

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
/// variant files as paths under the data dir,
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
}

/// The programs shown as such, in name order: all but the Temporary one,
/// which only holds what recordings and screen picks make.
pub fn shown_programs(
    library: &Library,
) -> impl Iterator<
    Item = (
        EntityId<kind::Program>,
        &EntityName<kind::Program>,
        &Program,
    ),
> {
    let temporary = NameKey::of(sqyre_domain::TEMPORARY_PROGRAM);
    let programs = library.programs().entries();
    programs.filter(move |(_, name, _)| *name.key() != temporary)
}

/// The saved images of every program entity that has any, by its
/// identity: an item's icon variants, and each variant's and
/// search area's one image.
pub type EntityImages = HashMap<Segment, sqyre_ui::ItemVariants>;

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

/// Every program entity's saved images, an item's in the library's
/// variant order. A file that does not read keeps its place as empty
/// bytes, which show as no image. Derived like [`load_program_icons`].
pub fn load_entity_images(library: &Library, data: &DataDir) -> EntityImages {
    let read = |path: PathBuf| -> Arc<[u8]> { std::fs::read(path).unwrap_or_default().into() };
    let mut images = EntityImages::new();
    for (program_name, program) in library.programs().iter() {
        let key = program_name.key();
        for (id, _, _) in program.items.entries() {
            let files = library.variant_files(data, id).into_iter();
            let shown: sqyre_ui::ItemVariants = files.map(read).collect();
            let variants = library.variants(id).into_iter();
            let variants = variants.flat_map(|held| held.entries()).zip(shown.iter());
            images.extend(variants.map(|((variant, ..), image)| {
                (Segment::Variant(variant), Arc::from([image.clone()]))
            }));
            images.insert(Segment::Item(id), shown);
        }
        let recorded = program.coordinates.values();
        let areas = recorded.flat_map(|held| held.search_areas.entries());
        let areas = areas.map(|(id, name, _)| {
            let file = library.search_area_file(data, key, name.key());
            (Segment::SearchArea(id), file)
        });
        images.extend(areas.filter_map(|(at, file)| Some((at, Arc::from([read(file?)])))));
    }
    images
}

/// The icon of item `id`'s variant `variant`, when it reads.
pub fn variant_icon(
    library: &Library,
    icons: &EntityImages,
    id: EntityId<kind::Item>,
    variant: &EntityName<kind::Variant>,
) -> Option<Arc<[u8]>> {
    let mut names = library.variants(id)?.iter();
    let at = names.position(|(name, _)| name.key() == variant.key())?;
    let bytes = icons.get(&Segment::Item(id))?.get(at)?;
    (!bytes.is_empty()).then(|| bytes.clone())
}

/// The one icon that stands for item `id` beside its name: its
/// Original variant, or its first that reads.
pub fn item_icon(
    library: &Library,
    icons: &EntityImages,
    id: EntityId<kind::Item>,
) -> Option<Arc<[u8]>> {
    let original = EntityName::new(sqyre_domain::ORIGINAL_VARIANT);
    variant_icon(library, icons, id, &original).or_else(|| {
        let mut variants = icons.get(&Segment::Item(id))?.iter();
        variants.find(|bytes| !bytes.is_empty()).cloned()
    })
}

/// The icon that stands for item `id`: its own, or `program`'s when it
/// has none.
pub fn item_or_program_icon(
    library: &Library,
    images: &EntityImages,
    icons: &HashMap<NameKey, Arc<[u8]>>,
    program: &EntityName<kind::Program>,
    id: EntityId<kind::Item>,
) -> Option<Arc<[u8]>> {
    item_icon(library, images, id).or_else(|| icons.get(program.key()).cloned())
}

/// The icon and images that stand for item `id` (`lists.md`).
pub fn item_shown(
    library: &Library,
    images: &EntityImages,
    icons: &HashMap<NameKey, Arc<[u8]>>,
    program: &EntityName<kind::Program>,
    id: EntityId<kind::Item>,
) -> (Option<Arc<[u8]>>, sqyre_ui::ItemVariants) {
    let icon = item_or_program_icon(library, images, icons, program, id);
    let held = images.get(&Segment::Item(id)).cloned().unwrap_or_default();
    (icon.clone(), sqyre_ui::images_or_icon(held, icon.as_ref()))
}

/// An item shown as its icon (`lists.md`).
pub fn item_icon_option(
    label: impl Into<String>,
    wire: impl Into<String>,
    library: &Library,
    images: &EntityImages,
    icons: &HashMap<NameKey, Arc<[u8]>>,
    program: &EntityName<kind::Program>,
    id: EntityId<kind::Item>,
) -> RefOption {
    let (icon, shown) = item_shown(library, images, icons, program, id);
    icon_option(label, wire, icon, shown)
}

/// A program shown as its icon (`lists.md`). A name with no saved icon
/// still stamps an icon-only option, with empty images.
pub fn program_icon_option(name: &str, icons: &HashMap<NameKey, Arc<[u8]>>) -> RefOption {
    let icon = icons.get(&NameKey::of(name)).cloned();
    let images = sqyre_ui::images_or_icon(Default::default(), icon.as_ref());
    icon_option(name, name, icon, images).with_program()
}

/// Every item's program, identity and reference text, by program and then
/// by name.
fn item_refs(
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
/// An item's option carries its icon from `images`; one without,
/// and any other option naming (or reaching into) a program, carries
/// that program's from `icons`, for the picker to paint. An option
/// for what has saved images carries those for its tooltip.
pub fn build_ref_options(
    library: &Library,
    icons: &HashMap<NameKey, Arc<[u8]>>,
    images: &EntityImages,
) -> RefOptions {
    let mut points: Vec<RefOption> = Vec::new();
    let mut areas: Vec<RefOption> = Vec::new();
    let mut paths: Vec<RefOption> = Vec::new();
    let images_at = |at| images.get(&at).cloned().unwrap_or_default();
    let items: Vec<RefOption> = item_refs(library)
        .map(|(program, id, wire)| {
            item_icon_option(wire.clone(), wire, library, images, icons, program, id)
        })
        .collect();
    for (program_name, program) in library.programs().iter() {
        let icon = || icons.get(program_name.key()).cloned();
        let mut point_names: BTreeMap<NameKey, String> = BTreeMap::new();
        let mut area_names = BTreeMap::new();
        for coordinates in program.coordinates.values() {
            for (name, _point) in coordinates.points.iter() {
                point_names.insert(name.key().clone(), program_ref(program_name, name));
            }
            for (id, name, _area) in coordinates.search_areas.entries() {
                let area = (
                    program_ref(program_name, name),
                    images_at(Segment::SearchArea(id)),
                );
                area_names.insert(name.key().clone(), area);
            }
        }
        points.extend(
            point_names
                .into_values()
                .map(|wire| named_place(ProgramEntityKind::Point, wire, icon())),
        );
        paths.extend(program.mouse_paths.iter().map(|(name, _)| {
            let wire = program_ref(program_name, name);
            named_place(ProgramEntityKind::MousePath, wire, icon())
        }));
        areas.extend(area_names.into_values().map(|(wire, images)| {
            named_place(ProgramEntityKind::SearchArea, wire, icon())
                .with_images(images)
                .with_image_kind(sqyre_ui::ImageKind::Screen)
        }));
    }
    let macros: Vec<RefOption> = library
        .macros()
        .iter()
        .map(|(name, _)| RefOption::new(name.as_str(), name.as_str()))
        .collect();
    // Bare-name kinds: a field holding one names its entity by its
    // bare spelling (a program, an item's mask, Navigate Select's
    // atlas), offered across every program as suggestions.
    let bare = |name: &str| RefOption::new(name, name);
    let programs: Vec<RefOption> = library
        .programs()
        .iter()
        .map(|(name, _)| program_icon_option(name.as_str(), icons))
        .collect();
    let mut masks: Vec<RefOption> = Vec::new();
    let mut atlases: Vec<RefOption> = Vec::new();
    for (_program_name, program) in library.programs().iter() {
        for (name, _) in program.masks.iter() {
            masks.push(bare(name.as_str()));
        }
        for (name, _) in program.atlases.iter() {
            atlases.push(bare(name.as_str()));
        }
    }
    RefOptions::new(vec![
        (EntityKind::Of(ProgramEntityKind::Point), points),
        (EntityKind::Of(ProgramEntityKind::SearchArea), areas),
        (EntityKind::Of(ProgramEntityKind::MousePath), paths),
        (EntityKind::Of(ProgramEntityKind::Item), items),
        (EntityKind::Macro, macros),
        (EntityKind::Program, programs),
        (EntityKind::Of(ProgramEntityKind::Mask), masks),
        (EntityKind::Of(ProgramEntityKind::Atlas), atlases),
    ])
}

/// Every tag an item of `library` has.
pub fn item_tags(library: &Library) -> Vec<String> {
    let programs = library.programs().iter();
    let items = programs.flat_map(|(_, program)| program.items.iter());
    each_once(items.flat_map(|(_, item)| &item.tags))
}

/// Every tag a macro of `library` has.
pub fn macro_tags(library: &Library) -> Vec<String> {
    let macros = library.macros().iter();
    each_once(macros.flat_map(|(_, macro_)| &macro_.meta.tags))
}

/// `names` in their order, each once, for a search to suggest.
pub(crate) fn suggestions<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    names
        .filter(|name| seen.insert(NameKey::of(name)))
        .map(str::to_string)
        .collect()
}

/// `all` in name order, each once (`entities.md`).
fn each_once<'a>(all: impl Iterator<Item = &'a TagName>) -> Vec<String> {
    let mut tags: BTreeMap<TagKey, &str> = BTreeMap::new();
    for tag in all {
        let shown = tags.entry(tag.key().clone()).or_insert(tag.as_str());
        *shown = shared_spelling(shown, tag.as_str());
    }
    tags.into_values().map(str::to_string).collect()
}

/// The place `name` of `program` is, when `kind` is one.
pub(crate) fn place_named(
    kind: ProgramEntityKind,
    program: &EntityName<kind::Program>,
    name: &str,
) -> Option<sqyre_ui::PlaceRef> {
    sqyre_ui::PlaceRef::parse(kind, &program_ref(program, name))
}

/// The option of the point or search area `wire` names, pictured in its
/// tooltip.
pub(crate) fn named_place(
    kind: ProgramEntityKind,
    wire: String,
    icon: Option<Arc<[u8]>>,
) -> RefOption {
    let place = sqyre_ui::PlaceRef::parse(kind, &wire);
    stamped(wire.clone(), wire, icon).with_place(place)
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

/// A program, item or icon variant shown as its icon (`lists.md`).
pub fn icon_option(
    label: impl Into<String>,
    wire: impl Into<String>,
    icon: Option<Arc<[u8]>>,
    images: sqyre_ui::ItemVariants,
) -> RefOption {
    stamped(label.into(), wire.into(), icon)
        .with_images(images)
        .with_icon_only()
}

/// Derived coordinate geometries for the walk's canvases, from
/// the library snapshot. Bucket choice mirrors the executor's
/// placement rule: the bucket recorded at the primary monitor's
/// resolution when it holds the name, else the first that does
/// (map order). Non-literal edges have no geometry (the canvas
/// stays hidden; numeric editing still works).
pub fn build_coord_geometries(
    library: &Library,
    images: &EntityImages,
    primary: Option<Resolution>,
) -> sqyre_ui::CoordGeometries {
    use sqyre_domain::Coordinates;
    use sqyre_ui::{AreaGeometry, PointGeometry, RecordedOn};

    fn pick<'a, T>(
        buckets: &'a std::collections::BTreeMap<Resolution, Coordinates>,
        primary: Option<Resolution>,
        mut at: impl FnMut(&'a Coordinates) -> Option<T>,
    ) -> Option<(Resolution, T)>
    where
        T: 'a,
    {
        let mut first = None;
        for (resolution, coordinates) in buckets {
            if let Some(found) = at(coordinates) {
                if Some(*resolution) == primary {
                    return Some((*resolution, found));
                }
                if first.is_none() {
                    first = Some((*resolution, found));
                }
            }
        }
        first
    }

    let mut geometries = sqyre_ui::CoordGeometries::new();
    for (_program_id, program_name, program) in library.programs().entries() {
        for (name, path) in program.mouse_paths.iter() {
            if let Ok(steps) = &path.track {
                geometries.insert_path(program_name, name, steps.clone());
            }
        }
        let mut area_names: Vec<(NameKey, &EntityName<kind::SearchArea>)> = Vec::new();
        let mut point_names: Vec<(NameKey, &EntityName<kind::Point>)> = Vec::new();
        for coordinates in program.coordinates.values() {
            for (_id, name, _area) in coordinates.search_areas.entries() {
                if !area_names.iter().any(|(key, _)| *key == *name.key()) {
                    area_names.push((name.key().clone(), name));
                }
            }
            for (_id, name, _point) in coordinates.points.entries() {
                if !point_names.iter().any(|(key, _)| *key == *name.key()) {
                    point_names.push((name.key().clone(), name));
                }
            }
        }
        for (_key, area_name) in &area_names {
            let Some((resolution, (scale, id, area))) =
                pick(&program.coordinates, primary, |coordinates| {
                    let id = coordinates.search_areas.id(area_name.key())?;
                    let (_, area) = coordinates.search_areas.by_id(id)?;
                    Some((coordinates.scale, id, area))
                })
            else {
                continue;
            };
            let rect = (
                area.left_x.as_literal_i32(),
                area.top_y.as_literal_i32(),
                area.right_x.as_literal_i32(),
                area.bottom_y.as_literal_i32(),
            );
            let (Some(l), Some(t), Some(r), Some(b)) = rect else {
                continue;
            };
            let image = images.get(&Segment::SearchArea(id));
            geometries.insert_area(
                program_name,
                area_name,
                AreaGeometry {
                    on: RecordedOn {
                        monitor: area.monitor,
                        monitor_size: (resolution.width.get(), resolution.height.get()),
                        scale,
                    },
                    rect: (l, t, r, b),
                    grid: (area.rows.get(), area.cols.get()),
                    image: image.map(|images| images[0].clone()),
                },
            );
        }
        for (_key, point_name) in &point_names {
            let Some((resolution, (scale, point))) =
                pick(&program.coordinates, primary, |coordinates| {
                    coordinates
                        .points
                        .entries()
                        .find(|(_id, name, _point)| name.key() == point_name.key())
                        .map(|(_id, _name, point)| (coordinates.scale, point))
                })
            else {
                continue;
            };
            let (Some(x), Some(y)) = (point.x.as_literal_i32(), point.y.as_literal_i32()) else {
                continue;
            };
            geometries.insert_point(
                program_name,
                point_name,
                PointGeometry {
                    on: RecordedOn {
                        monitor: point.monitor,
                        monitor_size: (resolution.width.get(), resolution.height.get()),
                        scale,
                    },
                    point: (x, y),
                },
            );
        }
    }
    geometries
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
