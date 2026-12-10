//! Changing entities: every create, update, rename and delete goes through
//! [`Library::commit`], which checks it, applies it to a copy, follows the
//! references it changes, saves, and only then swaps the copy in. A failed
//! check or save changes nothing. [`Library::preview`] runs the same steps
//! without saving.

use super::entity::{with_entity, Entity};
use super::{staged, Library};
use crate::programs::merge_fs_warning;
use crate::{
    FsWarn, OverlayButtonConfig, ProgramAtlas, ProgramItem, ProgramMask, ProgramPoint,
    ProgramSearchArea, Result,
};
use sqyre_domain::{EntityChange, EntityKind, EntityTarget, Macro, RefEdit, RefHolder};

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
    Rename {
        target: EntityTarget,
        new_name: String,
    },
    Delete {
        target: EntityTarget,
    },
}

/// What a commit did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangeReport {
    /// Entities created, under the names they got.
    pub created: Vec<EntityTarget>,
    /// Entities whose fields were replaced.
    pub updated: Vec<EntityTarget>,
    /// Renames and deletes, in order.
    pub changes: Vec<EntityChange>,
    /// Every reference the changes rewrote or cleared.
    pub edits: Vec<RefEdit>,
    /// Files that could not be moved or removed; the change still stands.
    pub fs_warn: FsWarn,
}

impl Library {
    /// What [`Self::commit`] would do, changing nothing; `extra` are the
    /// caller's own reference holders.
    pub fn preview(&self, ops: &[EntityOp], extra: &[&dyn RefHolder]) -> Result<ChangeReport> {
        let mut work = self.clone();
        let mut report = work.apply(ops)?;
        for change in &report.changes {
            for holder in extra {
                report.edits.extend(holder.preview(change));
            }
        }
        Ok(report)
    }

    /// Check `ops`, apply them to a copy and follow the references they
    /// change, write staged variant files, `save` the copy, then swap it in
    /// and follow `extra` (the caller's own holders). When a check, a
    /// variant file or the save fails, nothing changes. Other files follow
    /// afterwards; failures there are reported, not undone.
    pub fn commit(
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
        for change in &report.changes {
            for holder in extra.iter_mut() {
                report.edits.extend(holder.follow(change));
            }
        }
        report.fs_warn = self.follow_files(ops, &report);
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
                EntityOp::Rename { target, new_name } => {
                    let new_name = new_name.trim();
                    if new_name == target.name() {
                        continue;
                    }
                    with_entity!(target.kind(), |T| T::rename(self, target, new_name))?;
                    let change = EntityChange::Renamed {
                        target: target.clone(),
                        new_name: new_name.to_string(),
                    };
                    report.edits.extend(self.follow(&change));
                    report.changes.push(change);
                }
                EntityOp::Delete { target } => {
                    with_entity!(target.kind(), |T| T::delete(self, target))?;
                    let change = EntityChange::Deleted(target.clone());
                    report.edits.extend(self.follow(&change));
                    report.changes.push(change);
                }
            }
        }
        Ok(report)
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

    /// Move or remove the files of what `report` renamed or deleted, and
    /// drop the process icon of a program that is no longer bound.
    fn follow_files(&self, ops: &[EntityOp], report: &ChangeReport) -> FsWarn {
        let mut warn = None;
        for change in &report.changes {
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
                EntityChange::Deleted(EntityTarget::Program(name)) => {
                    self.catalog.delete_program_files(name)
                }
                EntityChange::Deleted(EntityTarget::Of {
                    kind,
                    program,
                    name,
                }) => self
                    .catalog
                    .delete_entity_files((*kind).into(), program, name),
                EntityChange::Renamed { .. } | EntityChange::Deleted(_) => None,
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
