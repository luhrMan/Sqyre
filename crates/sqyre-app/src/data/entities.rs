//! Programs and program entities as command targets: new, duplicate and
//! rename.

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use sqyre_domain::{
    kind, Atlas, EntityId, EntityKind, EntityName, Item, Mask, OverlayButton, Point,
    ProgramEntityKind, ProgramMeta, Resolution, SearchArea,
};
use sqyre_persist::{InProgram, Library, Op};
use sqyre_ui::{Command, Intent, Path, Segment};

use crate::confirms::PendingRename;
use crate::data::lists::active_bucket;
use crate::unsaved::{Edits, Then};
use crate::view::data::{program_path, DataSelection};
use crate::SqyreApp;

/// The name as spelled of the selected entity, wherever its
/// program holds it (a point/search area in any bucket).
pub(crate) fn selection_name(
    library: &sqyre_persist::Library,
    selection: DataSelection,
) -> Option<String> {
    let programs: Vec<&sqyre_domain::Program> = library.programs().iter().map(|(_, p)| p).collect();
    let found = match selection {
        DataSelection::Item(id) => programs
            .iter()
            .find_map(|p| p.items.by_id(id).map(|(n, _)| n.as_str().to_string())),
        DataSelection::Point(id) => programs.iter().find_map(|p| {
            p.coordinates
                .values()
                .find_map(|c| c.points.by_id(id).map(|(n, _)| n.as_str().to_string()))
        }),
        DataSelection::SearchArea(id) => programs.iter().find_map(|p| {
            p.coordinates.values().find_map(|c| {
                c.search_areas
                    .by_id(id)
                    .map(|(n, _)| n.as_str().to_string())
            })
        }),
        DataSelection::Mask(id) => programs
            .iter()
            .find_map(|p| p.masks.by_id(id).map(|(n, _)| n.as_str().to_string())),
        DataSelection::Atlas(id) => programs
            .iter()
            .find_map(|p| p.atlases.by_id(id).map(|(n, _)| n.as_str().to_string())),
        DataSelection::OverlayButton(id) => programs.iter().find_map(|p| {
            p.overlay_buttons
                .by_id(id)
                .map(|(n, _)| n.as_str().to_string())
        }),
    };
    found
}

/// A Data Editor target parsed from a command's path: a program,
/// one of its entities, or an item's icon variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DataTarget {
    Program(EntityId<kind::Program>),
    Item(EntityId<kind::Program>, EntityId<kind::Item>),
    Point(EntityId<kind::Program>, EntityId<kind::Point>),
    SearchArea(EntityId<kind::Program>, EntityId<kind::SearchArea>),
    Mask(EntityId<kind::Program>, EntityId<kind::Mask>),
    Atlas(EntityId<kind::Program>, EntityId<kind::Atlas>),
    OverlayButton(EntityId<kind::Program>, EntityId<kind::OverlayButton>),
    Variant(
        EntityId<kind::Program>,
        EntityId<kind::Item>,
        EntityId<kind::Variant>,
    ),
}

impl DataTarget {
    /// The program the target belongs to (itself, for a program).
    pub(crate) fn program(self) -> EntityId<kind::Program> {
        match self {
            DataTarget::Program(id)
            | DataTarget::Item(id, _)
            | DataTarget::Point(id, _)
            | DataTarget::SearchArea(id, _)
            | DataTarget::Mask(id, _)
            | DataTarget::Atlas(id, _)
            | DataTarget::OverlayButton(id, _)
            | DataTarget::Variant(id, _, _) => id,
        }
    }

    /// The target as a selection, when it is a program entity.
    pub(crate) fn selection(self) -> Option<DataSelection> {
        match self {
            DataTarget::Item(_, id) => Some(DataSelection::Item(id)),
            DataTarget::Point(_, id) => Some(DataSelection::Point(id)),
            DataTarget::SearchArea(_, id) => Some(DataSelection::SearchArea(id)),
            DataTarget::Mask(_, id) => Some(DataSelection::Mask(id)),
            DataTarget::Atlas(_, id) => Some(DataSelection::Atlas(id)),
            DataTarget::OverlayButton(_, id) => Some(DataSelection::OverlayButton(id)),
            DataTarget::Program(_) | DataTarget::Variant(_, _, _) => None,
        }
    }

    /// The target's kind.
    pub(crate) fn kind(self) -> EntityKind {
        match self {
            DataTarget::Program(_) => EntityKind::Program,
            DataTarget::Item(_, _) => EntityKind::Of(ProgramEntityKind::Item),
            DataTarget::Point(_, _) => EntityKind::Of(ProgramEntityKind::Point),
            DataTarget::SearchArea(_, _) => EntityKind::Of(ProgramEntityKind::SearchArea),
            DataTarget::Mask(_, _) => EntityKind::Of(ProgramEntityKind::Mask),
            DataTarget::Atlas(_, _) => EntityKind::Of(ProgramEntityKind::Atlas),
            DataTarget::OverlayButton(_, _) => EntityKind::Of(ProgramEntityKind::OverlayButton),
            DataTarget::Variant(_, _, _) => EntityKind::Variant,
        }
    }

    /// The identity path the target is commanded at.
    pub(crate) fn path(self) -> Path {
        match self {
            DataTarget::Program(id) => program_path(id),
            DataTarget::Variant(program, item, variant) => program_path(program)
                .child(Segment::Item(item))
                .child(Segment::Variant(variant)),
            DataTarget::Item(program, id) => DataSelection::Item(id).path(program),
            DataTarget::Point(program, id) => DataSelection::Point(id).path(program),
            DataTarget::SearchArea(program, id) => DataSelection::SearchArea(id).path(program),
            DataTarget::Mask(program, id) => DataSelection::Mask(id).path(program),
            DataTarget::Atlas(program, id) => DataSelection::Atlas(id).path(program),
            DataTarget::OverlayButton(program, id) => {
                DataSelection::OverlayButton(id).path(program)
            }
        }
    }
}

/// Entity identities of one kind in one program, captured before a
/// create/duplicate so the new one can be selected after it.
enum DataIdSet {
    Program(HashSet<EntityId<kind::Program>>),
    Item(HashSet<EntityId<kind::Item>>),
    Point(HashSet<EntityId<kind::Point>>),
    SearchArea(HashSet<EntityId<kind::SearchArea>>),
    Mask(HashSet<EntityId<kind::Mask>>),
    Atlas(HashSet<EntityId<kind::Atlas>>),
    OverlayButton(HashSet<EntityId<kind::OverlayButton>>),
    Variant(HashSet<EntityId<kind::Variant>>),
}

/// Every loaded program, taken before a commit that makes one.
fn existing_program_ids(library: &Library) -> HashSet<EntityId<kind::Program>> {
    library.programs().entries().map(|(id, _, _)| id).collect()
}

/// The identities `kind` holds in `program` (in `bucket`, for the
/// per-resolution kinds).
fn capture_data_ids(
    program: &sqyre_domain::Program,
    bucket: Option<Resolution>,
    kind: ProgramEntityKind,
) -> DataIdSet {
    match kind {
        ProgramEntityKind::Item => {
            DataIdSet::Item(program.items.entries().map(|(id, _, _)| id).collect())
        }
        ProgramEntityKind::Point => DataIdSet::Point(
            bucket
                .and_then(|bucket| program.coordinates.get(&bucket))
                .map(|coordinates| coordinates.points.entries().map(|(id, _, _)| id).collect())
                .unwrap_or_default(),
        ),
        ProgramEntityKind::SearchArea => DataIdSet::SearchArea(
            bucket
                .and_then(|bucket| program.coordinates.get(&bucket))
                .map(|coordinates| {
                    coordinates
                        .search_areas
                        .entries()
                        .map(|(id, _, _)| id)
                        .collect()
                })
                .unwrap_or_default(),
        ),
        ProgramEntityKind::Mask => {
            DataIdSet::Mask(program.masks.entries().map(|(id, _, _)| id).collect())
        }
        ProgramEntityKind::Atlas => {
            DataIdSet::Atlas(program.atlases.entries().map(|(id, _, _)| id).collect())
        }
        ProgramEntityKind::OverlayButton => DataIdSet::OverlayButton(
            program
                .overlay_buttons
                .entries()
                .map(|(id, _, _)| id)
                .collect(),
        ),
    }
}

/// Parse a command path's Data Editor target, if it names one.
pub(crate) fn data_target_at(path: &Path) -> Option<DataTarget> {
    let mut program: Option<EntityId<kind::Program>> = None;
    let mut item: Option<EntityId<kind::Item>> = None;
    let mut target = None;
    for segment in path.segments() {
        match *segment {
            Segment::Program(id) => {
                program = Some(id);
                target = Some(DataTarget::Program(id));
            }
            Segment::Item(id) => {
                item = Some(id);
                target = program.map(|p| DataTarget::Item(p, id));
            }
            Segment::Point(id) => {
                target = program.map(|p| DataTarget::Point(p, id));
            }
            Segment::SearchArea(id) => {
                target = program.map(|p| DataTarget::SearchArea(p, id));
            }
            Segment::Mask(id) => {
                target = program.map(|p| DataTarget::Mask(p, id));
            }
            Segment::Atlas(id) => {
                target = program.map(|p| DataTarget::Atlas(p, id));
            }
            Segment::OverlayButton(id) => {
                target = program.map(|p| DataTarget::OverlayButton(p, id));
            }
            Segment::Variant(id) => {
                target = match (program, item) {
                    (Some(p), Some(i)) => Some(DataTarget::Variant(p, i, id)),
                    _ => None,
                };
            }
            _ => {}
        }
    }
    target
}

impl SqyreApp {
    /// New program from the program list's search row: one commit,
    /// selected.
    pub(crate) fn new_program(&mut self) {
        let before = existing_program_ids(self.core.library.handle.library());
        let scope = Path::root();
        let created = Op::create::<ProgramMeta>(
            EntityName::<kind::Program>::new("New Program"),
            ProgramMeta::default(),
        );
        if self.core.commit(vec![created], &scope) {
            self.select_new_program(&before);
        }
    }

    /// Select the program a commit just made (not in `before`).
    fn select_new_program(&mut self, before: &HashSet<EntityId<kind::Program>>) {
        let library = self.core.library.handle.library();
        let found = library
            .programs()
            .entries()
            .find(|(id, _, _)| !before.contains(id))
            .map(|(id, _, _)| id);
        if let Some(id) = found {
            self.selected_program = Some(id);
            self.selected_broken_program = None;
            self.selected_data = None;
            self.selected_variant = None;
        }
    }

    /// New entity of the active tab in the selected program, from
    /// the centre list's search row: blank of its kind, one commit,
    /// selected. A point or search area joins at the active bucket;
    /// an overlay button is named after the first macro without one
    /// in the program, and when every macro has one nothing is
    /// created and the status line says so.
    pub(crate) fn new_data_entity(&mut self, path: &Path) {
        let Some(program_id) = self.selected_program else {
            self.core
                .report
                .error(path.clone(), "Select a program first");
            return;
        };
        let Some(kind) = self.data_tab.entity_kind() else {
            return;
        };
        let (target, before, first_free_macro, program_name) = {
            let library = self.core.library.handle.library();
            let Some((program_name, program)) = library.programs().by_id(program_id) else {
                return;
            };
            let bucket = active_bucket(program, self.primary_resolution);
            let first_free_macro: Option<String> = library
                .macros()
                .entries()
                .find(|(_, name, _)| !program.overlay_buttons.contains(name.key()))
                .map(|(_, name, _)| name.as_str().to_string());
            (
                library
                    .target::<kind::Program>(program_id)
                    .expect("selected program held"),
                capture_data_ids(program, bucket, kind),
                first_free_macro,
                program_name.as_str().to_string(),
            )
        };
        let resolution = match kind {
            ProgramEntityKind::Point | ProgramEntityKind::SearchArea => {
                self.data_bucket.or(self.primary_resolution)
            }
            _ => None,
        };
        let op = match kind {
            ProgramEntityKind::Item => Op::create::<Item>(
                InProgram {
                    program: target,
                    at: (),
                    name: EntityName::new("New Item"),
                },
                Item::default(),
            ),
            ProgramEntityKind::Point => {
                let Some(at) = resolution else {
                    self.core.report.error(
                        path.clone(),
                        "No screen resolution is recorded for this program, and no primary monitor is available",
                    );
                    return;
                };
                Op::create::<Point>(
                    InProgram {
                        program: target,
                        at,
                        name: EntityName::new("New Point"),
                    },
                    Point::default(),
                )
            }
            ProgramEntityKind::SearchArea => {
                let Some(at) = resolution else {
                    self.core.report.error(
                        path.clone(),
                        "No screen resolution is recorded for this program, and no primary monitor is available",
                    );
                    return;
                };
                Op::create::<SearchArea>(
                    InProgram {
                        program: target,
                        at,
                        name: EntityName::new("New Search Area"),
                    },
                    SearchArea::default(),
                )
            }
            ProgramEntityKind::Mask => Op::create::<Mask>(
                InProgram {
                    program: target,
                    at: (),
                    name: EntityName::new("New Mask"),
                },
                Mask::default(),
            ),
            ProgramEntityKind::Atlas => Op::create::<Atlas>(
                InProgram {
                    program: target,
                    at: (),
                    name: EntityName::new("New Atlas"),
                },
                Atlas::default(),
            ),
            ProgramEntityKind::OverlayButton => {
                let Some(macro_name) = first_free_macro else {
                    self.core.report.error(
                        path.clone(),
                        format!("Every macro already has an overlay button in {program_name}"),
                    );
                    return;
                };
                Op::create::<OverlayButton>(
                    InProgram {
                        program: target,
                        at: (),
                        name: EntityName::new(macro_name),
                    },
                    self.core.settings.value.overlay.new_button(),
                )
            }
        };
        if self.core.commit(vec![op], path) {
            self.select_new_data_entity(program_id, &before);
        }
    }

    /// Select the entity a commit just made (its id not in `before`).
    fn select_new_data_entity(&mut self, program_id: EntityId<kind::Program>, before: &DataIdSet) {
        let library = self.core.library.handle.library().clone();
        let Some((_, program)) = library.programs().by_id(program_id) else {
            return;
        };
        let bucket = active_bucket(program, self.primary_resolution);
        let found: Option<DataSelection> = match before {
            DataIdSet::Program(_) | DataIdSet::Variant(_) => None,
            DataIdSet::Item(ids) => program
                .items
                .entries()
                .find(|(id, _, _)| !ids.contains(id))
                .map(|(id, _, _)| DataSelection::Item(id)),
            DataIdSet::Point(ids) => bucket
                .and_then(|bucket| program.coordinates.get(&bucket))
                .and_then(|coordinates| {
                    coordinates
                        .points
                        .entries()
                        .find(|(id, _, _)| !ids.contains(id))
                        .map(|(id, _, _)| DataSelection::Point(id))
                }),
            DataIdSet::SearchArea(ids) => bucket
                .and_then(|bucket| program.coordinates.get(&bucket))
                .and_then(|coordinates| {
                    coordinates
                        .search_areas
                        .entries()
                        .find(|(id, _, _)| !ids.contains(id))
                        .map(|(id, _, _)| DataSelection::SearchArea(id))
                }),
            DataIdSet::Mask(ids) => program
                .masks
                .entries()
                .find(|(id, _, _)| !ids.contains(id))
                .map(|(id, _, _)| DataSelection::Mask(id)),
            DataIdSet::Atlas(ids) => program
                .atlases
                .entries()
                .find(|(id, _, _)| !ids.contains(id))
                .map(|(id, _, _)| DataSelection::Atlas(id)),
            DataIdSet::OverlayButton(ids) => program
                .overlay_buttons
                .entries()
                .find(|(id, _, _)| !ids.contains(id))
                .map(|(id, _, _)| DataSelection::OverlayButton(id)),
        };
        if let Some(selection) = found {
            self.selected_data = Some(selection);
            self.data_tab = selection.tab();
            self.selected_variant = None;
        }
    }

    /// Duplicate the entity `path` names, beside it, one commit,
    /// selected. An icon variant duplicates its file the same way.
    pub(crate) fn duplicate_data(&mut self, target: DataTarget) {
        if matches!(target, DataTarget::OverlayButton(_, _)) {
            return;
        }
        let scope = target.path();
        let program_id = target.program();
        let before = match target {
            DataTarget::Variant(_, item, _) => {
                let ids: HashSet<EntityId<kind::Variant>> = self
                    .core
                    .library
                    .handle
                    .library()
                    .variants(item)
                    .map(|variants| variants.entries().map(|(id, _, ())| id).collect())
                    .unwrap_or_default();
                DataIdSet::Variant(ids)
            }
            DataTarget::Program(_) => {
                DataIdSet::Program(existing_program_ids(self.core.library.handle.library()))
            }
            DataTarget::Item(_, _)
            | DataTarget::Point(_, _)
            | DataTarget::SearchArea(_, _)
            | DataTarget::Mask(_, _)
            | DataTarget::Atlas(_, _)
            | DataTarget::OverlayButton(_, _) => {
                let library = self.core.library.handle.library().clone();
                let bucket = self.data_bucket;
                let (_, program) = library
                    .programs()
                    .by_id(program_id)
                    .expect("duplicate target's program");
                let kind = target.kind();
                let kind = match kind {
                    EntityKind::Of(kind) => kind,
                    _ => unreachable!("entity target"),
                };
                capture_data_ids(program, bucket, kind)
            }
        };
        let op = {
            let library = self.core.library.handle.library().clone();
            match target {
                DataTarget::Program(id) => {
                    Op::duplicate(library.target::<kind::Program>(id).expect("program held"))
                }
                DataTarget::Item(_, id) => {
                    Op::duplicate(library.target::<kind::Item>(id).expect("item held"))
                }
                DataTarget::Point(_, id) => {
                    Op::duplicate(library.target::<kind::Point>(id).expect("point held"))
                }
                DataTarget::SearchArea(_, id) => Op::duplicate(
                    library
                        .target::<kind::SearchArea>(id)
                        .expect("search area held"),
                ),
                DataTarget::Mask(_, id) => {
                    Op::duplicate(library.target::<kind::Mask>(id).expect("mask held"))
                }
                DataTarget::Atlas(_, id) => {
                    Op::duplicate(library.target::<kind::Atlas>(id).expect("atlas held"))
                }
                DataTarget::OverlayButton(_, _) => {
                    unreachable!("overlay buttons are not duplicable (guarded above)")
                }
                DataTarget::Variant(_, _, id) => {
                    Op::duplicate(library.target::<kind::Variant>(id).expect("variant held"))
                }
            }
        };
        if !self.core.commit(vec![op], &scope) {
            return;
        }
        match before {
            DataIdSet::Program(ids) => self.select_new_program(&ids),
            DataIdSet::Variant(ids) => {
                if let DataTarget::Variant(_, item, _) = target {
                    let library = self.core.library.handle.library().clone();
                    if let Some(variants) = library.variants(item) {
                        if let Some((id, _, ())) =
                            variants.entries().find(|(id, _, ())| !ids.contains(id))
                        {
                            self.selected_variant = Some(id);
                        }
                    }
                }
            }
            other => self.select_new_data_entity(program_id, &other),
        }
    }

    /// Rename the entity `path` names to the name-row text, one
    /// commit (every reference and file follows in persist). A
    /// variant's rename is two-phase: the row menu's Rename only
    /// opens its inline editor; Enter in the editor commits.
    pub(crate) fn rename_data(&mut self, target: DataTarget) {
        match target {
            DataTarget::Variant(program, item, id) => {
                if self.variant_name.of() != Some(id) {
                    let lost = match self.variant_name.is_dirty() {
                        true => vec![Edits::VariantName],
                        false => Vec::new(),
                    };
                    let again = Intent::Run(target.path(), Command::Rename);
                    if self.ask_first(lost, Then::Do(again)) {
                        return;
                    }
                    let library = self.core.library.handle.library();
                    let variants = library.variants(item);
                    if let Some((name, ())) = variants.and_then(|variants| variants.by_id(id)) {
                        self.variant_name.follow(id, name.as_str());
                        self.selected_variant = Some(id);
                    }
                    return;
                }
                let to =
                    EntityName::<kind::Variant>::new(self.variant_name.text.trim().to_string());
                let current = self
                    .core
                    .library
                    .handle
                    .library()
                    .variants(item)
                    .and_then(|variants| variants.by_id(id))
                    .map(|(name, ())| name.clone());
                if current.as_ref() == Some(&to) {
                    self.variant_name.close();
                    return;
                }
                let pending = PendingRename::Variant { id, to };
                let scope = DataTarget::Variant(program, item, id).path();
                self.commit_rename(&pending, &scope);
            }
            DataTarget::Program(id) => {
                let to = EntityName::<kind::Program>::new(self.data_name.text.trim().to_string());
                let current = self
                    .core
                    .library
                    .handle
                    .library()
                    .programs()
                    .by_id(id)
                    .map(|(name, _)| name.clone());
                if current.as_ref() == Some(&to) {
                    return;
                }
                let pending = PendingRename::Program { id, to };
                self.commit_rename(&pending, &program_path(id));
            }
            DataTarget::OverlayButton(_, _) => {
                // Not a Rename-command kind: its macro picker
                // renames it (see `rename_overlay_button`).
            }
            DataTarget::Item(_, _)
            | DataTarget::Point(_, _)
            | DataTarget::SearchArea(_, _)
            | DataTarget::Mask(_, _)
            | DataTarget::Atlas(_, _) => {
                self.rename_data_entity(target);
            }
        }
    }

    /// Rename a non-variant program entity to the name-row text
    /// (through the rename door, `commit_rename`).
    fn rename_data_entity(&mut self, target: DataTarget) {
        let scope = target.path();
        let to = self.data_name.text.trim().to_string();
        let library = self.core.library.handle.library();
        let current = match target {
            DataTarget::Item(_, id) => selection_name(library, DataSelection::Item(id)),
            DataTarget::Point(_, id) => selection_name(library, DataSelection::Point(id)),
            DataTarget::SearchArea(_, id) => selection_name(library, DataSelection::SearchArea(id)),
            DataTarget::Mask(_, id) => selection_name(library, DataSelection::Mask(id)),
            DataTarget::Atlas(_, id) => selection_name(library, DataSelection::Atlas(id)),
            DataTarget::Program(_)
            | DataTarget::Variant(_, _, _)
            | DataTarget::OverlayButton(_, _) => None,
        };
        if current.as_deref() == Some(to.as_str()) {
            return;
        }
        let pending = PendingRename::Entity { target, to };
        self.commit_rename(&pending, &scope);
    }

    /// Point the selected overlay button at the macro `picked`:
    /// choosing another macro in its form renames the button (its
    /// name is its macro's), through the rename door — there is
    /// no rename op for a button, so it lands as delete + create
    /// under the new macro's name in one commit, asking first
    /// when that macro already has a button (`entities.md`).
    pub(crate) fn rename_overlay_button(&mut self, picked: &str) {
        let (Some(program_id), Some(DataSelection::OverlayButton(id))) =
            (self.selected_program, self.selected_data)
        else {
            return;
        };
        if selection_name(
            self.core.library.handle.library(),
            DataSelection::OverlayButton(id),
        )
        .as_deref()
            == Some(picked)
        {
            return;
        }
        let pending = PendingRename::OverlayButton {
            program: program_id,
            button: id,
            picked: picked.to_string(),
        };
        let scope = DataSelection::OverlayButton(id).path(program_id);
        self.commit_rename(&pending, &scope);
    }

    /// Whether `command` at `path` may run right now — the one table
    /// every offer of a command (button, menu, shortcut, palette)
    /// reads, and dispatch re-checks (`shell.md` Commands). While a
    /// macro runs, every command that changes it is unavailable.
    /// Whether `command` may act on a Data Editor target: the
    /// entity exists, its kind allows the change, a fixed entity
    /// (General, Original, the hub button) is neither renamed nor
    /// deleted, an item keeps its last variant, and a tool changes
    /// nothing it lists.
    pub(crate) fn data_command_may(&self, target: DataTarget, command: Command) -> bool {
        if self.data_tab.is_tool() {
            return false;
        }
        let library = self.core.library.handle.library();
        let name: Option<String> = match target {
            DataTarget::Program(id) => library
                .programs()
                .by_id(id)
                .map(|(name, _)| name.as_str().to_string()),
            DataTarget::Variant(_, item, id) => library
                .variants(item)
                .and_then(|variants| variants.by_id(id))
                .map(|(name, ())| name.as_str().to_string()),
            DataTarget::Item(_, id) => selection_name(library, DataSelection::Item(id)),
            DataTarget::Point(_, id) => selection_name(library, DataSelection::Point(id)),
            DataTarget::SearchArea(_, id) => selection_name(library, DataSelection::SearchArea(id)),
            DataTarget::Mask(_, id) => selection_name(library, DataSelection::Mask(id)),
            DataTarget::Atlas(_, id) => selection_name(library, DataSelection::Atlas(id)),
            DataTarget::OverlayButton(_, id) => {
                selection_name(library, DataSelection::OverlayButton(id))
            }
        };
        let Some(name) = name else {
            return false;
        };
        let kind = target.kind();
        let fixed = kind.spec().is_fixed(&sqyre_domain::NameKey::of(&name));
        let allowed = |op: sqyre_domain::OpKind| kind.ops().contains(&op);
        match command {
            Command::Duplicate => allowed(sqyre_domain::OpKind::Duplicate),
            Command::Rename => !fixed && allowed(sqyre_domain::OpKind::Rename),
            Command::Delete => {
                if fixed || !allowed(sqyre_domain::OpKind::Delete) {
                    return false;
                }
                match target {
                    DataTarget::Variant(_, item, _) => library
                        .variants(item)
                        .map(|variants| variants.len() > 1)
                        .unwrap_or(false),
                    _ => true,
                }
            }
            _ => false,
        }
    }
}
