//! Programs and program entities as command targets: new, duplicate and
//! rename.

#[cfg(test)]
mod tests;

use sqyre_domain::{
    kind, Atlas, Creatable, Entities, EntityId, EntityKind, EntityName, Item, Kind, Mask, NameKey,
    OpKind, Point, Program, ProgramEntityKind, ProgramMeta, Resolution, SearchArea,
};
use sqyre_persist::{InProgram, Library, Made, OfProgram, Op, Target};
use sqyre_ui::{Command, Intent, Path, Segment};

use crate::confirms::PendingRename;
use crate::core::Core;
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

    /// Whether `command` can act on it: `library` holds it and its kind
    /// allows the change. A fixed entity (General, Original, the hub
    /// button) is neither renamed nor deleted, and an item keeps its last
    /// variant.
    pub(super) fn allows(self, command: Command, library: &Library) -> bool {
        let Some(name) = self.name(library) else {
            return false;
        };
        let kind = self.kind();
        let fixed = kind.spec().is_fixed(&NameKey::of(&name));
        let allowed = |op: OpKind| kind.ops().contains(&op);
        match command {
            Command::Duplicate => allowed(OpKind::Duplicate),
            Command::Rename => !fixed && allowed(OpKind::Rename),
            Command::Delete => {
                let last = match self {
                    DataTarget::Variant(_, item, _) => library
                        .variants(item)
                        .is_none_or(|variants| variants.len() <= 1),
                    DataTarget::Program(_) | DataTarget::Entity(_, _) => false,
                };
                !fixed && !last && allowed(OpKind::Delete)
            }
            Command::New
            | Command::Save
            | Command::Copy
            | Command::Cut
            | Command::Move
            | Command::Undo
            | Command::Redo
            | Command::RunMacro
            | Command::StopRun
            | Command::DismissWarnings => false,
        }
    }

    /// Deleting it, and the question to ask first.
    pub(super) fn delete_op(self, library: &Library) -> Option<(Op, String)> {
        let name = self.name(library)?;
        let op = match self {
            DataTarget::Program(id) => Op::delete(library.target(id)?),
            DataTarget::Variant(_, _, id) => Op::delete(library.target(id)?),
            DataTarget::Entity(_, entity) => match entity {
                DataSelection::Item(id) => Op::delete(library.target(id)?),
                DataSelection::Point(id) => Op::delete(library.target(id)?),
                DataSelection::SearchArea(id) => Op::delete(library.target(id)?),
                DataSelection::Mask(id) => Op::delete(library.target(id)?),
                DataSelection::Atlas(id) => Op::delete(library.target(id)?),
                DataSelection::OverlayButton(id) => Op::delete(library.target(id)?),
            },
        };
        let noun = self.kind().spec().noun;
        Some((op, format!("Delete {noun} {name}?")))
    }
}

/// Removing the image of `mask`, and the question to ask first.
pub(super) fn remove_mask_image(
    library: &Library,
    mask: EntityId<kind::Mask>,
) -> Option<(Op, String)> {
    let name = selection_name(library, DataSelection::Mask(mask))?;
    let target = library.target::<kind::Mask>(mask)?;
    let question =
        format!("Remove the mask image for “{name}”? Searches fall back to the shape settings.");
    Some((Op::set_mask_image(target, None), question))
}

/// Commit `op`, which makes a program, and find the program it made.
fn commit_new_program(core: &mut Core, op: Op, scope: &Path) -> Option<EntityId<kind::Program>> {
    core.commit_new(op, scope, |library| {
        library.programs().entries().map(|(id, _, _)| id).collect()
    })
}

/// Commit `op`, which makes an entity of `kind` in `program`, and find the
/// one it made.
fn commit_new_entity(
    core: &mut Core,
    op: Op,
    scope: &Path,
    program: EntityId<kind::Program>,
    kind: ProgramEntityKind,
) -> Option<DataSelection> {
    let primary = core.library.primary;
    core.commit_new(op, scope, |library| {
        let programs = library.programs();
        let Some((_, program)) = programs.by_id(program) else {
            return Vec::new();
        };
        let held = entities_of(program, kind, active_bucket(program, primary)).into_iter();
        held.map(|(entity, _)| entity).collect()
    })
}

/// Commit `op`, which makes a variant of `item`, and find the one it made.
pub(crate) fn commit_new_variant(
    core: &mut Core,
    op: Op,
    scope: &Path,
    item: EntityId<kind::Item>,
) -> Option<EntityId<kind::Variant>> {
    core.commit_new(op, scope, |library| {
        let variants = library.variants(item).into_iter();
        variants
            .flat_map(|held| held.entries().map(|(id, _, ())| id))
            .collect()
    })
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

/// Make a program with a name of its own.
pub(super) fn new_program(core: &mut Core) -> Option<DataTarget> {
    let created = Op::create::<ProgramMeta>(
        EntityName::<kind::Program>::new("New Program"),
        ProgramMeta::default(),
    );
    commit_new_program(core, created, &Path::root()).map(DataTarget::Program)
}

/// Make an entity of `kind` in `program`, blank of its kind. A point or
/// search area joins at the active bucket; an overlay button is named
/// after the first macro without one in the program. When none can be
/// made, `path` says why.
pub(super) fn new_entity(
    core: &mut Core,
    path: &Path,
    program_id: EntityId<kind::Program>,
    kind: ProgramEntityKind,
) -> Option<DataTarget> {
    let library = core.library.handle.library();
    let (program_name, program) = library.programs().by_id(program_id)?;
    let target = library.target(program_id)?;
    let name = format!("New {}", kind.spec().title);
    let primary = core.library.primary;
    let at = active_bucket(program, primary).or(primary);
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
                    let button = core.settings.value.overlay.new_button();
                    create_in(target, (), name.as_str(), button)
                })
                .ok_or_else(|| {
                    format!("Every macro already has an overlay button in {program_name}")
                })
        }
    };
    match op {
        Ok(op) => {
            let made = commit_new_entity(core, op, path, program_id, kind)?;
            Some(DataTarget::Entity(program_id, made))
        }
        Err(why) => {
            core.report.error(path.clone(), why);
            None
        }
    }
}

/// Make a copy of `target` beside it. An icon variant's file is copied the
/// same way.
pub(super) fn duplicate(core: &mut Core, target: DataTarget) -> Option<DataTarget> {
    let scope = target.path();
    let library = core.library.handle.library();
    match target {
        DataTarget::Program(id) => {
            let op = Op::duplicate(library.target(id)?);
            commit_new_program(core, op, &scope).map(DataTarget::Program)
        }
        DataTarget::Entity(program, entity) => {
            let op = match entity {
                DataSelection::Item(id) => Op::duplicate(library.target(id)?),
                DataSelection::Point(id) => Op::duplicate(library.target(id)?),
                DataSelection::SearchArea(id) => Op::duplicate(library.target(id)?),
                DataSelection::Mask(id) => Op::duplicate(library.target(id)?),
                DataSelection::Atlas(id) => Op::duplicate(library.target(id)?),
                // Its kind has no duplicate op.
                DataSelection::OverlayButton(_) => return None,
            };
            let made = commit_new_entity(core, op, &scope, program, entity.kind())?;
            Some(DataTarget::Entity(program, made))
        }
        DataTarget::Variant(program, item, id) => {
            let op = Op::duplicate(library.target(id)?);
            let made = commit_new_variant(core, op, &scope, item)?;
            Some(DataTarget::Variant(program, item, made))
        }
    }
}

impl SqyreApp {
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
                        self.data.selection.variant = Some(id);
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
            (self.data.selection.program, self.data.selection.entity)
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
}
