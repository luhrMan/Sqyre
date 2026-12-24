//! Programs and program entities as command targets: new, duplicate and
//! rename.

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use sqyre_domain::{
    kind, Atlas, Creatable, Entities, EntityId, EntityKind, EntityName, Item, Kind, Mask, Point,
    Program, ProgramEntityKind, ProgramMeta, Resolution, SearchArea,
};
use sqyre_persist::{InProgram, Library, Made, OfProgram, Op, Target};
use sqyre_ui::{Command, Intent, Path, Segment};

use crate::confirms::PendingRename;
use crate::data::draft::DataDesired;
use crate::data::lists::active_bucket;
use crate::unsaved::{Edits, Then};
use crate::view::data::{program_path, DataSelection};
use crate::SqyreApp;

/// The name as spelled of the selected entity, wherever its
/// program holds it.
pub(crate) fn selection_name(library: &Library, selection: DataSelection) -> Option<String> {
    let mut programs = library.programs().iter();
    programs.find_map(|(_, program)| name_in(program, selection).map(str::to_string))
}

/// The name of `selection` in `program`, when it holds it (a point
/// or search area in any bucket).
pub(crate) fn name_in(program: &Program, selection: DataSelection) -> Option<&str> {
    fn spelled<K: Kind, V>(held: &Entities<K, V>, id: EntityId<K>) -> Option<&str> {
        held.by_id(id).map(|(name, _)| name.as_str())
    }
    let mut buckets = program.coordinates.values();
    match selection {
        DataSelection::Item(id) => spelled(&program.items, id),
        DataSelection::Point(id) => buckets.find_map(|held| spelled(&held.points, id)),
        DataSelection::SearchArea(id) => buckets.find_map(|held| spelled(&held.search_areas, id)),
        DataSelection::Mask(id) => spelled(&program.masks, id),
        DataSelection::Atlas(id) => spelled(&program.atlases, id),
        DataSelection::OverlayButton(id) => spelled(&program.overlay_buttons, id),
    }
}

/// The entities of `kind` in `program` with their names, in name order
/// (in `bucket`, for the per-resolution kinds).
pub(crate) fn entities_of(
    program: &Program,
    kind: ProgramEntityKind,
    bucket: Option<Resolution>,
) -> Vec<(DataSelection, &str)> {
    fn listed<K: Kind, V>(
        held: &Entities<K, V>,
        entity: fn(EntityId<K>) -> DataSelection,
    ) -> Vec<(DataSelection, &str)> {
        let entries = held.entries();
        entries
            .map(|(id, name, _)| (entity(id), name.as_str()))
            .collect()
    }
    let recorded = bucket.and_then(|bucket| program.coordinates.get(&bucket));
    match kind {
        ProgramEntityKind::Item => listed(&program.items, DataSelection::Item),
        ProgramEntityKind::Point => {
            recorded.map_or_else(Vec::new, |held| listed(&held.points, DataSelection::Point))
        }
        ProgramEntityKind::SearchArea => recorded.map_or_else(Vec::new, |held| {
            listed(&held.search_areas, DataSelection::SearchArea)
        }),
        ProgramEntityKind::Mask => listed(&program.masks, DataSelection::Mask),
        ProgramEntityKind::Atlas => listed(&program.atlases, DataSelection::Atlas),
        ProgramEntityKind::OverlayButton => {
            listed(&program.overlay_buttons, DataSelection::OverlayButton)
        }
    }
}

/// A Data Editor target parsed from a command's path: a program,
/// one of its entities, or an item's icon variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DataTarget {
    Program(EntityId<kind::Program>),
    Entity(EntityId<kind::Program>, DataSelection),
    Variant(
        EntityId<kind::Program>,
        EntityId<kind::Item>,
        EntityId<kind::Variant>,
    ),
}

impl DataTarget {
    /// The target as a selection, when it is a program entity.
    pub(crate) fn selection(self) -> Option<DataSelection> {
        match self {
            DataTarget::Entity(_, entity) => Some(entity),
            DataTarget::Program(_) | DataTarget::Variant(_, _, _) => None,
        }
    }

    /// Its name as spelled, when `library` holds it.
    pub(crate) fn name(self, library: &Library) -> Option<String> {
        match self {
            DataTarget::Program(id) => DataDesired::Program(id).name(library),
            DataTarget::Entity(_, entity) => selection_name(library, entity),
            DataTarget::Variant(_, item, id) => {
                let (name, ()) = library.variants(item)?.by_id(id)?;
                Some(name.as_str().to_string())
            }
        }
    }

    /// The target's kind.
    pub(crate) fn kind(self) -> EntityKind {
        match self {
            DataTarget::Program(_) => EntityKind::Program,
            DataTarget::Entity(_, entity) => EntityKind::Of(entity.kind()),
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
            DataTarget::Entity(program, entity) => entity.path(program),
        }
    }
}

/// Every loaded program, taken before a commit that makes one.
fn existing_program_ids(library: &Library) -> HashSet<EntityId<kind::Program>> {
    library.programs().entries().map(|(id, _, _)| id).collect()
}

/// The entities [`entities_of`] lists, taken before a commit that makes one.
fn existing_entities(
    program: &Program,
    kind: ProgramEntityKind,
    bucket: Option<Resolution>,
) -> HashSet<DataSelection> {
    let held = entities_of(program, kind, bucket).into_iter();
    held.map(|(entity, _)| entity).collect()
}

/// The op that makes `value` in `program`, at `at`, as `name`.
fn create_in<K: OfProgram, E: Made<Place = InProgram<K>>>(
    program: Target<kind::Program>,
    at: K::At,
    name: &str,
    value: E,
) -> Op
where
    E::Kind: Creatable,
{
    let name = EntityName::new(name);
    Op::create(InProgram { program, at, name }, value)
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
            Segment::Variant(id) => {
                let owner = program.zip(item);
                target = owner.map(|(program, item)| DataTarget::Variant(program, item, id));
            }
            other => {
                let Some(entity) = DataSelection::at(other) else {
                    continue;
                };
                if let DataSelection::Item(id) = entity {
                    item = Some(id);
                }
                target = program.map(|program| DataTarget::Entity(program, entity));
            }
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
        let library = self.core.library.handle.library().clone();
        let Some((program_name, program)) = library.programs().by_id(program_id) else {
            return;
        };
        let target = library.target(program_id).expect("selected program held");
        let before = existing_entities(
            program,
            kind,
            active_bucket(program, self.primary_resolution),
        );
        let name = format!("New {}", kind.spec().title);
        let at = self.data_bucket.or(self.primary_resolution);
        let no_resolution = || {
            "No screen resolution is recorded for this program, and no primary monitor is available"
                .to_string()
        };
        let op = match kind {
            ProgramEntityKind::Item => Ok(create_in(target, (), &name, Item::default())),
            ProgramEntityKind::Point => at
                .map(|at| create_in(target, at, &name, Point::default()))
                .ok_or_else(no_resolution),
            ProgramEntityKind::SearchArea => at
                .map(|at| create_in(target, at, &name, SearchArea::default()))
                .ok_or_else(no_resolution),
            ProgramEntityKind::Mask => Ok(create_in(target, (), &name, Mask::default())),
            ProgramEntityKind::Atlas => Ok(create_in(target, (), &name, Atlas::default())),
            ProgramEntityKind::OverlayButton => {
                let mut macros = library.macros().iter();
                macros
                    .find(|(name, _)| !program.overlay_buttons.contains(name.key()))
                    .map(|(name, _)| {
                        let button = self.core.settings.value.overlay.new_button();
                        create_in(target, (), name.as_str(), button)
                    })
                    .ok_or_else(|| {
                        format!("Every macro already has an overlay button in {program_name}")
                    })
            }
        };
        match op {
            Ok(op) => {
                if self.core.commit(vec![op], path) {
                    self.select_new_data_entity(program_id, kind, &before);
                }
            }
            Err(why) => self.core.report.error(path.clone(), why),
        }
    }

    /// Select the entity of `kind` a commit just made (not in `before`).
    fn select_new_data_entity(
        &mut self,
        program_id: EntityId<kind::Program>,
        kind: ProgramEntityKind,
        before: &HashSet<DataSelection>,
    ) {
        let library = self.core.library.handle.library();
        let Some((_, program)) = library.programs().by_id(program_id) else {
            return;
        };
        let bucket = active_bucket(program, self.primary_resolution);
        let mut held = entities_of(program, kind, bucket).into_iter();
        if let Some((selection, _)) = held.find(|(entity, _)| !before.contains(entity)) {
            self.selected_data = Some(selection);
            self.data_tab = selection.tab();
            self.selected_variant = None;
        }
    }

    /// Duplicate the entity `path` names, beside it, one commit,
    /// selected. An icon variant duplicates its file the same way.
    pub(crate) fn duplicate_data(&mut self, target: DataTarget) {
        let scope = target.path();
        let library = self.core.library.handle.library().clone();
        match target {
            DataTarget::Program(id) => {
                let before = existing_program_ids(&library);
                let op = Op::duplicate(library.target(id).expect("program held"));
                if self.core.commit(vec![op], &scope) {
                    self.select_new_program(&before);
                }
            }
            DataTarget::Entity(program_id, entity) => {
                let op = match entity {
                    DataSelection::Item(id) => library.target(id).map(Op::duplicate),
                    DataSelection::Point(id) => library.target(id).map(Op::duplicate),
                    DataSelection::SearchArea(id) => library.target(id).map(Op::duplicate),
                    DataSelection::Mask(id) => library.target(id).map(Op::duplicate),
                    DataSelection::Atlas(id) => library.target(id).map(Op::duplicate),
                    // Its kind has no duplicate op.
                    DataSelection::OverlayButton(_) => return,
                };
                let op = op.expect("duplicate target held");
                let programs = library.programs();
                let (_, program) = programs
                    .by_id(program_id)
                    .expect("duplicate target's program");
                let before = existing_entities(program, entity.kind(), self.data_bucket);
                if self.core.commit(vec![op], &scope) {
                    self.select_new_data_entity(program_id, entity.kind(), &before);
                }
            }
            DataTarget::Variant(_, item, id) => {
                let op = Op::duplicate(library.target(id).expect("variant held"));
                if !self.core.commit(vec![op], &scope) {
                    return;
                }
                let held = |id| {
                    library
                        .variants(item)
                        .is_some_and(|v| v.by_id(id).is_some())
                };
                let now = self.core.library.handle.library().variants(item);
                let made = now.and_then(|now| now.entries().find(|(id, _, ())| !held(*id)));
                if let Some((id, _, ())) = made {
                    self.selected_variant = Some(id);
                }
            }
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
            // Not a Rename-command kind: its macro picker renames it
            // (see `rename_overlay_button`).
            DataTarget::Entity(_, DataSelection::OverlayButton(_)) => {}
            DataTarget::Entity(_, entity) => {
                let to = self.data_name.text.trim().to_string();
                let library = self.core.library.handle.library();
                if selection_name(library, entity).as_deref() == Some(to.as_str()) {
                    return;
                }
                let pending = PendingRename::Entity { entity, to };
                self.commit_rename(&pending, &target.path());
            }
        }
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
        let Some(name) = target.name(library) else {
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
