//! Changing entities: every create, update, rename and delete goes through
//! [`Library::commit`], which checks it, applies it to a copy, follows the
//! references it changes, saves, and only then swaps the copy in. A failed
//! check or save changes nothing. [`Library::preview`] runs the same steps
//! without saving.

use super::entity::{with_entity, Entity};
use super::staged::Staged;
use super::{staged, Library};
use crate::programs::merge_fs_warning;
use crate::{
    FsWarn, OverlayButtonConfig, PersistError, ProgramAtlas, ProgramItem, ProgramMask,
    ProgramPoint, ProgramSearchArea, Result,
};
use sqyre_domain::{
    EntityChange, EntityKind, EntityTarget, Macro, ProgramEntityKind, RefEdit, RefHolder,
};

/// The stored fields of one entity, as an op puts them in.
#[derive(Debug, Clone)]
pub enum EntityValue {
    Macro(Box<Macro>),
    Program(ProgramFields),
    Item(Box<ProgramItem>),
    Point(Box<ProgramPoint>),
    SearchArea(Box<ProgramSearchArea>),
    Mask(Box<ProgramMask>),
    Atlas(Box<ProgramAtlas>),
    OverlayButton(Box<OverlayButtonConfig>),
    /// An icon variant's image, encoded as PNG.
    Variant(Vec<u8>),
}

macro_rules! into_value {
    ($($T:ty => $Variant:ident),* $(,)?) => {$(
        impl From<$T> for EntityValue {
            fn from(value: $T) -> Self {
                Self::$Variant(Box::new(value))
            }
        }
    )*};
}
into_value!(
    Macro => Macro,
    ProgramItem => Item,
    ProgramPoint => Point,
    ProgramSearchArea => SearchArea,
    ProgramMask => Mask,
    ProgramAtlas => Atlas,
    OverlayButtonConfig => OverlayButton,
);

impl From<ProgramFields> for EntityValue {
    fn from(fields: ProgramFields) -> Self {
        Self::Program(fields)
    }
}

/// What a program stores besides its entities.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProgramFields {
    pub process_path: String,
    pub window_title: String,
    pub tags: Vec<String>,
}

/// One change to one entity.
#[derive(Debug, Clone)]
pub enum EntityOp {
    /// A new `kind` entity in `owner` (a program for its entities, an item
    /// for its variants, none for macros and programs), named `preferred`
    /// or "New ‹Kind›", with a counter while that name is taken or reserved.
    Create {
        kind: EntityKind,
        owner: Option<EntityTarget>,
        preferred: String,
        value: Option<EntityValue>,
    },
    Update {
        target: EntityTarget,
        value: EntityValue,
    },
    /// `replace` says what happens to an entity already holding
    /// `new_name`; with `None` such a rename is refused.
    Rename {
        target: EntityTarget,
        new_name: String,
        replace: Option<Replace>,
    },
    Delete {
        target: EntityTarget,
    },
    /// Write `png` as the image kept with program entity `target` (a mask's
    /// image, a search area's example), or remove it when `None`.
    SetImage {
        target: EntityTarget,
        png: Option<Vec<u8>>,
    },
}

impl EntityOp {
    /// Create program `name`, with nothing bound.
    pub fn create_program(name: &str) -> Self {
        Self::Create {
            kind: EntityKind::Program,
            owner: None,
            preferred: name.to_string(),
            value: None,
        }
    }

    /// Create `entity` in `program` under its own name (with a counter
    /// while that name is taken).
    pub fn create_in<T: crate::ProgramEntity + Into<EntityValue>>(
        program: &str,
        entity: T,
    ) -> Self {
        Self::Create {
            kind: EntityKind::Of(T::KIND),
            owner: Some(EntityTarget::Program(program.to_string())),
            preferred: entity.name().to_string(),
            value: Some(entity.into()),
        }
    }

    /// Set program `name`'s binding and tags.
    pub fn update_program(name: &str, fields: ProgramFields) -> Self {
        Self::Update {
            target: EntityTarget::Program(name.to_string()),
            value: fields.into(),
        }
    }
}

/// How a rename onto a taken name treats the entity holding that name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Replace {
    /// It and what belongs to it go; references to it name the one taking
    /// over, and references to what belonged to it are kept where the one
    /// taking over has something of that name, cleared where not.
    Overwrite,
    /// It and what belongs to it go, and every reference to them is
    /// cleared, as on delete.
    Clear,
}

/// What a commit did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangeReport {
    /// Entities created, under the names they got.
    pub created: Vec<EntityTarget>,
    /// Entities whose fields were replaced.
    pub updated: Vec<EntityTarget>,
    /// Entities an Overwrite replaced (their references were kept).
    pub replaced: Vec<EntityTarget>,
    /// Renames and deletes, in order.
    pub changes: Vec<EntityChange>,
    /// Every reference the changes rewrote or cleared.
    pub edits: Vec<RefEdit>,
    /// The references among `edits` that were cleared, since what they
    /// named was deleted.
    pub cleared: Vec<RefEdit>,
    /// Files that could not be moved or removed; the change still stands.
    pub fs_warn: FsWarn,
    /// Whether a [`super::LiveHolders`] holder changed, so its owner saves
    /// it.
    pub live_changed: bool,
}

impl ChangeReport {
    /// Note `edits`, the references `change` rewrote or cleared.
    fn record(&mut self, change: &EntityChange, edits: Vec<RefEdit>) {
        if matches!(change, EntityChange::Deleted(_)) {
            self.cleared.extend(edits.iter().cloned());
        }
        self.edits.extend(edits);
    }
}

impl Library {
    /// What [`Self::commit`] would do, changing nothing; `extra` are the
    /// caller's own reference holders.
    pub fn preview(&self, ops: &[EntityOp], extra: &[&dyn RefHolder]) -> Result<ChangeReport> {
        let mut work = self.clone();
        let mut report = work.apply(ops)?;
        for change in report.changes.clone() {
            for holder in extra {
                report.record(&change, holder.preview(&change));
            }
        }
        Ok(report)
    }

    /// Check `ops`, apply them to a copy and follow the references they
    /// change, write staged variant files, `save` the copy, then swap it in
    /// and follow `extra` (the caller's own holders). When a check, a
    /// variant file or the save fails, nothing changes. Other files follow
    /// afterwards; failures there are reported, not undone.
    pub(crate) fn commit(
        &mut self,
        ops: &[EntityOp],
        extra: &mut [&mut dyn RefHolder],
        save: impl FnOnce(&Library) -> Result<()>,
    ) -> Result<ChangeReport> {
        let mut work = self.clone();
        let mut report = work.apply(ops)?;
        let staged = std::mem::take(&mut work.staged);
        let undo = staged::run(&work.catalog, &staged)?;
        if let Err(e) = save(&work) {
            undo.undo();
            return Err(e);
        }
        *self = work;
        for change in report.changes.clone() {
            for holder in extra.iter_mut() {
                let edits = holder.follow(&change);
                report.record(&change, edits);
            }
        }
        report.fs_warn = self.follow_files(ops, &report);
        self.reports.push(report.clone());
        Ok(report)
    }

    /// Apply `ops` in order to this (working) library.
    fn apply(&mut self, ops: &[EntityOp]) -> Result<ChangeReport> {
        let mut report = ChangeReport::default();
        for op in ops {
            match op {
                EntityOp::Create {
                    kind,
                    owner,
                    preferred,
                    value,
                } => {
                    let target = self.new_target(*kind, owner.as_ref(), preferred);
                    with_entity!(*kind, |T| T::create(self, &target, value.clone()))?;
                    report.created.push(target);
                }
                EntityOp::Update { target, value } => {
                    with_entity!(target.kind(), |T| T::update(self, target, value.clone()))?;
                    report.updated.push(target.clone());
                }
                EntityOp::Rename {
                    target,
                    new_name,
                    replace,
                } => {
                    let new_name = new_name.trim();
                    if new_name == target.name() {
                        continue;
                    }
                    let taken = target.renamed(new_name);
                    if let Some(replace) = replace {
                        if with_entity!(target.kind(), |T| T::has(self, &taken)) {
                            self.replace(&taken, target, *replace, &mut report)?;
                        }
                    }
                    with_entity!(target.kind(), |T| T::rename(self, target, new_name))?;
                    let change = EntityChange::Renamed {
                        target: target.clone(),
                        new_name: new_name.to_string(),
                    };
                    report.record(&change, self.follow(&change));
                    report.changes.push(change);
                }
                EntityOp::Delete { target } => self.delete(target, &mut report)?,
                EntityOp::SetImage { target, png } => {
                    self.set_image(target, png.clone())?;
                    report.updated.push(target.clone());
                }
            }
        }
        Ok(report)
    }

    /// Stage the image of `target`, which must exist and be of a kind that
    /// keeps one file per entity.
    fn set_image(&mut self, target: &EntityTarget, png: Option<Vec<u8>>) -> Result<()> {
        let EntityTarget::Of { kind, .. } = target else {
            return Err(PersistError::NoImage(target.kind()));
        };
        let one_file = EntityKind::Of(*kind)
            .spec()
            .files
            .as_ref()
            .is_some_and(|f| !f.with_suffixes);
        if !one_file {
            return Err(PersistError::NoImage(target.kind()));
        }
        if !self.has(target) {
            return Err(PersistError::EntityNotFound {
                kind: target.kind(),
                name: target.name().to_string(),
            });
        }
        self.staged.push(Staged::Image {
            target: target.clone(),
            png,
        });
        Ok(())
    }

    fn delete(&mut self, target: &EntityTarget, report: &mut ChangeReport) -> Result<()> {
        with_entity!(target.kind(), |T| T::delete(self, target))?;
        let change = EntityChange::Deleted(target.clone());
        report.record(&change, self.follow(&change));
        report.changes.push(change);
        Ok(())
    }

    /// Make way for `by` to be renamed onto `taken` (see [`Replace`]).
    fn replace(
        &mut self,
        taken: &EntityTarget,
        by: &EntityTarget,
        replace: Replace,
        report: &mut ChangeReport,
    ) -> Result<()> {
        match replace {
            Replace::Clear => self.delete(taken, report),
            Replace::Overwrite => {
                let lost: Vec<EntityTarget> = self
                    .belongings(taken)
                    .into_iter()
                    .filter(|t| !self.has(&reowned(t, by)))
                    .collect();
                with_entity!(taken.kind(), |T| T::delete(self, taken))?;
                report.replaced.push(taken.clone());
                for t in lost {
                    let change = EntityChange::Deleted(t);
                    report.record(&change, self.follow(&change));
                    report.changes.push(change);
                }
                Ok(())
            }
        }
    }

    fn has(&self, target: &EntityTarget) -> bool {
        with_entity!(target.kind(), |T| T::has(self, target))
    }

    /// What belongs to `owner` and can be referred to: a program's entities
    /// (in the current resolution) and an item's icon variants.
    fn belongings(&self, owner: &EntityTarget) -> Vec<EntityTarget> {
        match owner {
            EntityTarget::Program(program) => {
                let Some(p) = self.catalog.get(program) else {
                    return Vec::new();
                };
                let res = self.catalog.default_resolution_key();
                ProgramEntityKind::ALL
                    .into_iter()
                    .flat_map(|kind| {
                        p.entity_names(kind, &res)
                            .into_iter()
                            .map(move |(name, _)| EntityTarget::of(kind, program.clone(), name))
                    })
                    .collect()
            }
            EntityTarget::Of {
                kind: ProgramEntityKind::Item,
                program,
                name,
            } => super::staged::variant_names(self, program, name)
                .into_iter()
                .filter(|v| !v.is_empty())
                .map(|v| EntityTarget::Variant {
                    program: program.clone(),
                    item: name.clone(),
                    name: v,
                })
                .collect(),
            EntityTarget::Macro(_) | EntityTarget::Of { .. } | EntityTarget::Variant { .. } => {
                Vec::new()
            }
        }
    }

    /// The target a Create makes: `preferred` (or "New ‹Kind›"), counted
    /// past names taken in `owner` or reserved.
    fn new_target(
        &self,
        kind: EntityKind,
        owner: Option<&EntityTarget>,
        preferred: &str,
    ) -> EntityTarget {
        let base = match preferred.trim() {
            "" => format!("New {}", kind.spec().title),
            name => name.to_string(),
        };
        let at = |name: &str| target_in(kind, owner, name);
        let name = sqyre_validate::unique_name(&base, |n| {
            sqyre_validate::is_reserved_name(kind, n)
                || with_entity!(kind, |T| T::has(self, &at(n)))
        });
        at(&name)
    }

    /// Rename or clear every reference in the library that `change` names.
    fn follow(&mut self, change: &EntityChange) -> Vec<RefEdit> {
        let mut edits = Vec::new();
        for m in &mut self.macros {
            edits.extend(m.follow(change));
        }
        edits.extend(self.catalog.follow(change));
        edits
    }

    /// Remove the files of the deleted `target` (a variant's file is staged
    /// with the change instead).
    fn delete_files(&self, target: &EntityTarget) -> FsWarn {
        match target {
            EntityTarget::Program(name) => self.catalog.delete_program_files(name),
            EntityTarget::Of {
                kind,
                program,
                name,
            } => self
                .catalog
                .delete_entity_files((*kind).into(), program, name),
            EntityTarget::Macro(_) | EntityTarget::Variant { .. } => None,
        }
    }

    /// Move or remove the files of what `report` renamed or deleted, and
    /// drop the process icon of a program that is no longer bound.
    fn follow_files(&self, ops: &[EntityOp], report: &ChangeReport) -> FsWarn {
        let mut warn = None;
        for target in &report.replaced {
            merge_fs_warning(&mut warn, self.delete_files(target));
        }
        for change in &report.changes {
            if let EntityChange::Deleted(t) = change {
                // Its files went with the entity it belonged to.
                if report
                    .replaced
                    .iter()
                    .any(|r| Some(r) == owner_of(t).as_ref())
                {
                    continue;
                }
            }
            let w = match change {
                EntityChange::Renamed {
                    target: EntityTarget::Program(old),
                    new_name,
                } => self.catalog.rename_program_files(old, new_name),
                EntityChange::Renamed {
                    target:
                        EntityTarget::Of {
                            kind,
                            program,
                            name,
                        },
                    new_name,
                } => self
                    .catalog
                    .rename_entity_files((*kind).into(), program, name, new_name),
                EntityChange::Deleted(target) => self.delete_files(target),
                EntityChange::Renamed { .. } => None,
            };
            merge_fs_warning(&mut warn, w);
        }
        for op in ops {
            if let EntityOp::Update {
                target: EntityTarget::Program(name),
                value: EntityValue::Program(fields),
            } = op
            {
                if fields.process_path.trim().is_empty() {
                    self.catalog.clear_process_icon(name);
                }
            }
        }
        warn
    }
}

/// What `target` belongs to, when it belongs to something.
fn owner_of(target: &EntityTarget) -> Option<EntityTarget> {
    match target {
        EntityTarget::Of { program, .. } => Some(EntityTarget::Program(program.clone())),
        EntityTarget::Variant { program, item, .. } => Some(EntityTarget::of(
            ProgramEntityKind::Item,
            program.clone(),
            item.clone(),
        )),
        EntityTarget::Macro(_) | EntityTarget::Program(_) => None,
    }
}

/// `belonging` (something of the entity `by` replaces) as it would be in
/// `by`: the same name under `by`.
fn reowned(belonging: &EntityTarget, by: &EntityTarget) -> EntityTarget {
    match (belonging, by) {
        (EntityTarget::Of { kind, name, .. }, EntityTarget::Program(program)) => {
            EntityTarget::of(*kind, program.clone(), name.clone())
        }
        (
            EntityTarget::Variant { name, .. },
            EntityTarget::Of {
                program,
                name: item,
                ..
            },
        ) => EntityTarget::Variant {
            program: program.clone(),
            item: item.clone(),
            name: name.clone(),
        },
        _ => belonging.clone(),
    }
}

/// The `kind` entity called `name` in `owner`.
fn target_in(kind: EntityKind, owner: Option<&EntityTarget>, name: &str) -> EntityTarget {
    let name = name.to_string();
    match (kind, owner) {
        (EntityKind::Macro, _) => EntityTarget::Macro(name),
        (EntityKind::Program, _) => EntityTarget::Program(name),
        (EntityKind::Of(kind), Some(EntityTarget::Program(program))) => {
            EntityTarget::of(kind, program.clone(), name)
        }
        (
            EntityKind::Variant,
            Some(EntityTarget::Of {
                program,
                name: item,
                ..
            }),
        ) => EntityTarget::Variant {
            program: program.clone(),
            item: item.clone(),
            name,
        },
        // No owner of the right kind: the create finds no program or item.
        (EntityKind::Of(kind), _) => EntityTarget::of(kind, String::new(), name),
        (EntityKind::Variant, _) => EntityTarget::Variant {
            program: String::new(),
            item: String::new(),
            name,
        },
    }
}
