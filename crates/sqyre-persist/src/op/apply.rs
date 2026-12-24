//! Applying ops to a copy of the library: [`Library::preview`].
//!
//! Every op applies to the copy in order, and a refused one refuses them
//! all, so the library either takes every op or none. A rename or delete
//! follows through every reference in the copy's macros and programs.

use super::{
    AnyTarget, Change, Created, InItem, InMacro, InProgram, InTree, MaskImage, OfProgram,
    PicturedItem, ProgramIconImage, Replace, Target, Updated, VariantImage,
};
use crate::files::{self, FileStep};
use crate::Library;
use sqyre_domain::{
    kind, Action, ActionType, EntityChange, EntityId, EntityKind, EntityName, EntityRef,
    EntityTarget, InsertSlot, Kind, Macro, MacroMeta, NameKey, NameRule, Program,
    ProgramEntityKind, ProgramMeta, RefEdit, RefHolder, TreeError, TreeNodeRef, VariableDecl,
    ORIGINAL_VARIANT,
};
use sqyre_validate::{validate_named, ValidateError};
use thiserror::Error;

/// Why ops were refused. Nothing changes when one is.
#[derive(Debug, Error)]
pub enum CommitError {
    /// The entity an op names is not in the library (an earlier op of the
    /// same preview may have deleted it).
    #[error("the {} is not in the library", .0.spec().noun)]
    NotFound(EntityKind),
    /// A rename onto a name another entity holds, without saying what
    /// becomes of it.
    #[error("{0} already exists")]
    Taken(EntityTarget),
    /// An entity Sqyre relies on cannot be renamed, deleted or replaced.
    #[error("{0} can't be renamed or deleted: Sqyre relies on it")]
    Fixed(EntityTarget),
    /// The root loop cannot be moved, duplicated or deleted.
    #[error("the root loop can't be moved, duplicated or deleted")]
    Root,
    /// An item must keep one icon variant: its image is what Image Search
    /// looks for.
    #[error("{0}'s last icon variant can't be deleted")]
    LastVariant(EntityTarget),
    /// A rename onto a name another variable of the macro holds, without
    /// saying what becomes of it.
    #[error("variable “{0}” already exists")]
    VariableTaken(EntityName<kind::Variable>),
    /// An overlay button is named after a macro the library does not hold.
    #[error("no macro is named “{0}”: an overlay button is named after the macro it starts")]
    NoMacro(EntityName<kind::Macro>),
    /// An action's draft is another type of action than the one it saves
    /// to.
    #[error("a {} draft can't be saved to a {} action", .draft.label(), .action.label())]
    OtherType {
        action: ActionType,
        draft: ActionType,
    },
    #[error(transparent)]
    Name(#[from] ValidateError),
    #[error(transparent)]
    Tree(#[from] TreeError),
}

type Result<T> = std::result::Result<T, CommitError>;

/// What a change does: each rename and delete, in order, every reference it
/// rewrote or cleared, and every file it trashes. A preview shows it before
/// the change; a commit returns it after.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangeReport {
    pub(crate) changes: Vec<EntityChange>,
    pub(crate) edits: Vec<RefEdit>,
    pub(crate) files: Vec<FileStep>,
}

impl ChangeReport {
    /// Each rename and delete, in order.
    pub fn changes(&self) -> &[EntityChange] {
        &self.changes
    }
    /// Every reference the changes rewrote or cleared, one per line of a
    /// confirm.
    pub fn edits(&self) -> &[RefEdit] {
        &self.edits
    }
    /// Every path a commit moves to the trash, one per line of a confirm.
    pub fn files(&self) -> impl Iterator<Item = &std::path::Path> {
        self.files.iter().filter_map(|step| match step {
            FileStep::Trash { path, .. } => Some(path.as_path()),
            _ => None,
        })
    }
}

/// The library after ops, what they did, and the file changes a commit
/// makes.
#[derive(Debug, Clone)]
pub(crate) struct Preview {
    pub(crate) library: Library,
    pub(crate) report: ChangeReport,
    pub(crate) files: Vec<FileStep>,
}

#[cfg(test)]
impl Preview {
    pub(crate) fn library(&self) -> &Library {
        &self.library
    }
    pub(crate) fn changes(&self) -> &[EntityChange] {
        self.report.changes()
    }
    pub(crate) fn edits(&self) -> &[RefEdit] {
        self.report.edits()
    }
}

impl Library {
    /// What `ops` would do, applied in order to a copy of the library; the
    /// library itself does not change.
    pub(crate) fn preview(&self, ops: &[super::Op]) -> Result<Preview> {
        let mut preview = Preview {
            library: self.clone(),
            report: ChangeReport::default(),
            files: Vec::new(),
        };
        for op in ops {
            preview.apply(&op.change)?;
        }
        let changed = crate::history::changed_ids(&self.macros, &preview.library.macros);
        preview.library.recheck(changed);
        preview.report.files = preview.files.clone();
        Ok(preview)
    }

    /// Whether the library holds the entity `target` names.
    pub(crate) fn holds(&self, target: AnyTarget) -> bool {
        match target {
            AnyTarget::Macro(id) => self.macros.by_id(id).is_some(),
            AnyTarget::Program(id) => self.programs.by_id(id).is_some(),
            AnyTarget::Action(id) => self.action_macro(id).is_some(),
            AnyTarget::Variable(id) => self.variable_macro(id).is_some(),
            AnyTarget::Item(id) => locate(self, id).is_some(),
            AnyTarget::Point(id) => locate(self, id).is_some(),
            AnyTarget::SearchArea(id) => locate(self, id).is_some(),
            AnyTarget::Mask(id) => locate(self, id).is_some(),
            AnyTarget::Atlas(id) => locate(self, id).is_some(),
            AnyTarget::OverlayButton(id) => locate(self, id).is_some(),
            AnyTarget::Variant(id) => self
                .variants
                .values()
                .any(|variants| variants.by_id(id).is_some()),
        }
    }

    /// The macro whose tree holds action `id`.
    fn action_macro(&self, id: EntityId<kind::Action>) -> Option<EntityId<kind::Macro>> {
        self.macros
            .iter()
            .find(|(_, m)| m.root.contains_id(id))
            .and_then(|(name, _)| self.macros.id(name.key()))
    }

    /// The macro declaring variable `id`.
    fn variable_macro(&self, id: EntityId<kind::Variable>) -> Option<EntityId<kind::Macro>> {
        self.macros
            .iter()
            .find(|(_, m)| m.variable_decls.by_id(id).is_some())
            .and_then(|(name, _)| self.macros.id(name.key()))
    }
}

pub(crate) fn read_macro(library: &Library, id: EntityId<kind::Macro>) -> Option<MacroMeta> {
    library.macros.by_id(id).map(|(_, m)| m.meta.clone())
}

pub(crate) fn read_program(library: &Library, id: EntityId<kind::Program>) -> Option<ProgramMeta> {
    library.programs.by_id(id).map(|(_, p)| p.meta.clone())
}

pub(crate) fn read_action(library: &Library, id: EntityId<kind::Action>) -> Option<Action> {
    let macro_ = library.action_macro(id)?;
    let (_, m) = library.macros.by_id(macro_)?;
    m.root.find_by_id(id).cloned()
}

pub(crate) fn read_variable(
    library: &Library,
    id: EntityId<kind::Variable>,
) -> Option<VariableDecl> {
    let macro_ = library.variable_macro(id)?;
    let (_, m) = library.macros.by_id(macro_)?;
    m.variable_decls.by_id(id).map(|(_, d)| d.clone())
}

pub(crate) fn read_of_program<K: OfProgram>(
    library: &Library,
    id: EntityId<K>,
) -> Option<K::Value> {
    library.programs.iter().find_map(|(_, p)| {
        K::lists(p)
            .into_iter()
            .find_map(|(_, list)| list.by_id(id).map(|(_, v)| v.clone()))
    })
}

/// Where a program entity is: its program, the list it is in, and its
/// name.
struct Located<K: OfProgram> {
    program: EntityId<kind::Program>,
    program_name: EntityName<kind::Program>,
    at: K::At,
    name: EntityName<K>,
}

fn locate<K: OfProgram>(library: &Library, id: EntityId<K>) -> Option<Located<K>> {
    library.programs.iter().find_map(|(program_name, p)| {
        K::lists(p).into_iter().find_map(|(at, list)| {
            let (name, _) = list.by_id(id)?;
            Some(Located {
                program: library.programs.id(program_name.key())?,
                program_name: program_name.clone(),
                at,
                name: name.clone(),
            })
        })
    })
}

/// The program entity of `K` named `name` in `program`, as references
/// name it.
fn target_of<K: OfProgram>(program: &EntityName<kind::Program>, name: &str) -> EntityTarget {
    EntityTarget::of(K::PROGRAM_KIND, program.as_str(), name)
}

/// Where an icon variant is: its program and item, and its name.
struct VariantAt {
    program_name: EntityName<kind::Program>,
    item: EntityId<kind::Item>,
    item_name: EntityName<kind::Item>,
    name: EntityName<kind::Variant>,
}

fn locate_variant(library: &Library, id: EntityId<kind::Variant>) -> Option<VariantAt> {
    library.variants.iter().find_map(|(item, variants)| {
        let (name, ()) = variants.by_id(id)?;
        let found = locate::<kind::Item>(library, *item)?;
        Some(VariantAt {
            program_name: found.program_name,
            item: *item,
            item_name: found.name,
            name: name.clone(),
        })
    })
}

/// The variant named `name` of the item `at` names, as references name it.
fn variant_target(
    program: &EntityName<kind::Program>,
    item: &EntityName<kind::Item>,
    name: &EntityName<kind::Variant>,
) -> EntityTarget {
    EntityTarget::Variant {
        item: EntityRef::new(program.as_str(), item.as_str()),
        name: name.clone(),
    }
}

/// `base`, or "New ‹Kind›" when it is blank, with a counter while the name
/// is taken or reserved.
fn fresh<K: Kind>(base: &str, taken: impl Fn(&NameKey) -> bool) -> EntityName<K> {
    let spec = K::KIND.spec();
    let base = if base.trim().is_empty() {
        format!("New {}", spec.title)
    } else {
        base.to_string()
    };
    let free = |name: &str| !taken(&NameKey::of(name)) && spec.reservation(name).is_none();
    let name = if free(&base) {
        base
    } else {
        (2..)
            .map(|n| format!("{base} {n}"))
            .find(|name| free(name))
            .unwrap_or_default()
    };
    EntityName::new(name)
}

/// Refuses `name` when it is not a name its kind may have.
fn check_name<K: Kind>(name: &EntityName<K>) -> Result<()> {
    Ok(validate_named(K::KIND, name.as_str())?)
}

/// Refuses a change to an entity Sqyre relies on.
fn check_not_fixed<K: Kind>(
    name: &EntityName<K>,
    target: impl FnOnce() -> EntityTarget,
) -> Result<()> {
    if K::KIND.spec().is_fixed(name.key()) {
        return Err(CommitError::Fixed(target()));
    }
    Ok(())
}

impl Preview {
    fn apply(&mut self, change: &Change) -> Result<()> {
        match change {
            Change::Create(created) => self.create(created),
            Change::Duplicate(target) => self.duplicate(*target),
            Change::Rename {
                target,
                to,
                replace,
            } => self.rename(*target, to, *replace),
            Change::Delete(target) => self.delete(*target),
            Change::DeleteBroken(target) => self.delete_broken(target.clone()),
            Change::SeedTemporaryProgram => self.seed_temporary_program(),
            Change::SeedQuickAccessHub => self.seed_quick_access_hub(),
            Change::SetMaskImage { target, image } => self.set_mask_image(*target, image),
            Change::SetProgramIcon { target, image } => self.set_program_icon(*target, image),
            Change::ReplaceMacroDocument {
                replaces,
                name,
                macro_,
            } => self.replace_macro_document(replaces.clone(), name.clone(), macro_.clone()),
            Change::Update(updated) => self.update(updated),
            Change::Move { targets, to, slot } => self.move_actions(targets, *to, *slot),
        }
    }

    /// Follows `change` through every reference, and keeps it.
    fn follow(&mut self, change: EntityChange) {
        let report = &mut self.report;
        report.edits.extend(self.library.macros.follow(&change));
        report.edits.extend(self.library.programs.follow(&change));
        report.changes.push(change);
    }

    fn create(&mut self, created: &Created) -> Result<()> {
        let library = &mut self.library;
        match created {
            Created::Macro(name, meta) => {
                let name = fresh(name.as_str(), |k| library.macro_holding(k).is_some());
                check_name(&name)?;
                library.macros.add(name, Macro::with_meta(meta.clone()));
            }
            Created::Program(name, meta) => {
                let name = fresh(name.as_str(), |k| library.program_holding(k).is_some());
                check_name(&name)?;
                let program = Program {
                    meta: meta.clone(),
                    ..Program::default()
                };
                library.programs.add(name, program);
            }
            Created::Variable(InMacro { macro_, name }, decl) => {
                let m = library
                    .macros
                    .by_id_mut(macro_.id)
                    .ok_or(CommitError::NotFound(EntityKind::Macro))?;
                let name = fresh(name.as_str(), |k| m.variable_decls.contains(k));
                check_name(&name)?;
                m.variable_decls.add(name, decl.clone());
            }
            Created::Action(InTree { parent, slot }, action) => {
                let macro_ = library
                    .action_macro(parent.owner())
                    .ok_or(CommitError::NotFound(EntityKind::Action))?;
                let m = library
                    .macros
                    .by_id_mut(macro_)
                    .ok_or(CommitError::NotFound(EntityKind::Macro))?;
                let mut action = action.clone();
                action.reassign_uids();
                m.root.insert_at(*parent, *slot, action)?;
            }
            Created::Item(place, value) => {
                self.create_in(place, value)?;
            }
            Created::Point(place, value) => {
                self.create_in(place, value)?;
            }
            Created::SearchArea(place, value) => {
                self.create_in(place, value)?;
            }
            Created::Mask(place, value) => {
                self.create_in(place, value)?;
            }
            Created::Atlas(place, value) => {
                self.create_in(place, value)?;
            }
            Created::OverlayButton(place, value) => {
                self.create_in(place, value)?;
            }
            Created::Variant(place, image) => self.create_variant(place, image)?,
            Created::PicturedItem(place, PicturedItem { item, original }) => {
                let id = self.create_in(place, item)?;
                let place = InItem {
                    item: Target { id },
                    name: EntityName::new(ORIGINAL_VARIANT),
                    overwrite: false,
                };
                self.create_variant(&place, original)?;
            }
        }
        Ok(())
    }

    /// A new icon variant, or the item's first, which is always Original. A
    /// taken name replaces that variant's image when `overwrite` says so.
    fn create_variant(&mut self, place: &InItem, image: &VariantImage) -> Result<()> {
        let found = locate::<kind::Item>(&self.library, place.item.id).ok_or(
            CommitError::NotFound(EntityKind::Of(ProgramEntityKind::Item)),
        )?;
        let mut steps = Vec::new();
        let (name, held) = {
            let variants = self.library.variants.entry(place.item.id).or_default();
            let name = if variants.is_empty() {
                EntityName::new(ORIGINAL_VARIANT)
            } else {
                place.name.clone()
            };
            check_name(&name)?;
            let held = variants.contains(name.key());
            if !held {
                // A free name, so `add` takes it.
                variants.add(name.clone(), ());
            }
            (name, held)
        };
        let path = files::variant_file(&found.program_name, found.name.as_str(), name.as_str());
        if held {
            if !place.overwrite {
                return Err(CommitError::Taken(variant_target(
                    &found.program_name,
                    &found.name,
                    &name,
                )));
            }
            steps.push(FileStep::Trash {
                path: path.clone(),
                required: true,
            });
        }
        steps.push(FileStep::Write {
            to: path,
            png: image.shared(),
        });
        self.files.extend(steps);
        Ok(())
    }

    /// A mask's image set or removed: the file it had goes to the
    /// trash (undo brings it back), then the new bytes are written
    /// when `image` says so. The mask itself does not change.
    fn set_mask_image(
        &mut self,
        target: EntityId<kind::Mask>,
        image: &Option<MaskImage>,
    ) -> Result<()> {
        let found = locate::<kind::Mask>(&self.library, target).ok_or(CommitError::NotFound(
            EntityKind::Of(ProgramEntityKind::Mask),
        ))?;
        let path = files::entity_file(
            EntityKind::Of(ProgramEntityKind::Mask),
            &found.program_name,
            found.name.as_str(),
        )
        // A mask's file is its one image, so it always has a layout.
        .expect("a mask has a file layout");
        let mut steps = vec![FileStep::Trash {
            path: path.clone(),
            required: false,
        }];
        if let Some(image) = image {
            steps.push(FileStep::Write {
                to: path,
                png: image.shared(),
            });
        }
        self.files.extend(steps);
        Ok(())
    }

    /// A program's process icon set or removed: the file it had goes
    /// to the trash (undo brings it back), then the new bytes are
    /// written when `image` says so. The program itself does not
    /// change.
    fn set_program_icon(
        &mut self,
        target: EntityId<kind::Program>,
        image: &Option<ProgramIconImage>,
    ) -> Result<()> {
        let (name, _) = self
            .library
            .programs
            .by_id(target)
            .ok_or(CommitError::NotFound(EntityKind::Program))?;
        let path = files::process_icon(name);
        let mut steps = vec![FileStep::Trash {
            path: path.clone(),
            required: false,
        }];
        if let Some(image) = image {
            steps.push(FileStep::Write {
                to: path,
                png: image.shared(),
            });
        }
        self.files.extend(steps);
        Ok(())
    }

    /// A new program entity. One named after another entity (an overlay
    /// button after its macro) takes that one's name, and is refused where
    /// the name is taken; any other takes a free one.
    fn create_in<K: OfProgram>(
        &mut self,
        place: &InProgram<K>,
        value: &K::Value,
    ) -> Result<EntityId<K>> {
        let library = &mut self.library;
        let named_after = K::KIND.spec().name_rule == NameRule::NamedAfterAnother;
        let after = if named_after {
            let macro_ = library
                .macros
                .name(place.name.key())
                .ok_or_else(|| CommitError::NoMacro(EntityName::new(place.name.as_str())))?;
            Some(EntityName::<K>::new(macro_.as_str()))
        } else {
            None
        };
        let (program_name, program) = library
            .programs
            .by_id(place.program.id)
            .map(|(n, _)| n.clone())
            .zip(library.programs.by_id_mut(place.program.id))
            .ok_or(CommitError::NotFound(EntityKind::Program))?;
        let list = K::list_at(program, place.at);
        let name = match after {
            Some(name) if list.contains(name.key()) => {
                return Err(CommitError::Taken(target_of::<K>(
                    &program_name,
                    name.as_str(),
                )));
            }
            Some(name) => name,
            None => fresh(place.name.as_str(), |k| list.contains(k)),
        };
        check_name(&name)?;
        Ok(list
            .add(name, value.clone())
            // The name was just found free.
            .expect("a free name is taken"))
    }

    fn duplicate(&mut self, target: AnyTarget) -> Result<()> {
        let library = &mut self.library;
        match target {
            AnyTarget::Macro(id) => {
                let (name, m) = library
                    .macros
                    .by_id(id)
                    .ok_or(CommitError::NotFound(EntityKind::Macro))?;
                let (base, mut copy) = (name.as_str().to_string(), m.clone());
                copy.renew_ids();
                let name = fresh(&base, |k| library.macro_holding(k).is_some());
                library.macros.add(name, copy);
            }
            AnyTarget::Program(id) => {
                let (name, p) = library
                    .programs
                    .by_id(id)
                    .ok_or(CommitError::NotFound(EntityKind::Program))?;
                let old_name = name.clone();
                let (base, mut copy) = (old_name.as_str().to_string(), p.clone());
                let items: Vec<(EntityId<kind::Item>, String)> = p
                    .items
                    .entries()
                    .map(|(item, name, _)| (item, name.as_str().to_string()))
                    .collect();
                copy.renew_ids();
                let new_name = fresh(&base, |k| library.program_holding(k).is_some());
                check_name(&new_name)?;
                let new_id = library
                    .programs
                    .add(new_name.clone(), copy)
                    // The name was just found free.
                    .unwrap_or_else(|| unreachable!("fresh chose a free program name"));
                let new_items: Vec<(EntityId<kind::Item>, String)> = library
                    .programs
                    .by_id(new_id)
                    .map(|(_, p)| {
                        p.items
                            .entries()
                            .map(|(item, name, _)| (item, name.as_str().to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let mut steps = Vec::new();
                for (item, item_name) in &items {
                    let Some(new_item) = new_items
                        .iter()
                        .find(|(_, name)| name == item_name)
                        .map(|(id, _)| *id)
                    else {
                        continue;
                    };
                    let Some(variants) = library.variants.get(item).cloned() else {
                        continue;
                    };
                    let mut copied = variants;
                    copied.renew_ids();
                    library.variants.insert(new_item, copied);
                }
                steps.extend(program_file_copies(&old_name, &new_name));
                self.files.extend(steps);
            }
            AnyTarget::Action(id) => {
                let m = self.action_macro_mut(id)?;
                if m.root.id == id {
                    return Err(CommitError::Root);
                }
                let list = m
                    .root
                    .containing_list(id)
                    .ok_or(CommitError::NotFound(EntityKind::Action))?;
                let mut copy = m
                    .root
                    .find_by_id(id)
                    .cloned()
                    .ok_or(CommitError::NotFound(EntityKind::Action))?;
                copy.reassign_uids();
                m.root.insert_at(list, InsertSlot::After(id), copy)?;
            }
            AnyTarget::Item(id) => self.duplicate_item(id)?,
            AnyTarget::Point(id) => self.duplicate_in(id)?,
            AnyTarget::SearchArea(id) => self.duplicate_in(id)?,
            AnyTarget::Mask(id) => self.duplicate_in(id)?,
            AnyTarget::Atlas(id) => self.duplicate_in(id)?,
            AnyTarget::Variant(id) => self.duplicate_variant(id)?,
            AnyTarget::Variable(_) | AnyTarget::OverlayButton(_) => {
                unreachable!("Op::duplicate is bounded by Duplicable, which these kinds lack")
            }
        }
        Ok(())
    }

    /// A copy of item `id` under a free name, with its icon variants under
    /// new identities and copies of their files.
    fn duplicate_item(&mut self, id: EntityId<kind::Item>) -> Result<()> {
        let found = locate::<kind::Item>(&self.library, id).ok_or(CommitError::NotFound(
            EntityKind::Of(ProgramEntityKind::Item),
        ))?;
        let (name, new_id, copy) = {
            let program = self
                .library
                .programs
                .by_id_mut(found.program)
                .ok_or(CommitError::NotFound(EntityKind::Program))?;
            let name = fresh(found.name.as_str(), |key| program.items.contains(key));
            check_name(&name)?;
            let value = program
                .items
                .by_id(id)
                .map(|(_, value)| value.clone())
                .ok_or(CommitError::NotFound(EntityKind::Of(
                    ProgramEntityKind::Item,
                )))?;
            let new_id = program.items.add(name.clone(), value);
            let new_id = new_id.ok_or(CommitError::Taken(target_of::<kind::Item>(
                &found.program_name,
                name.as_str(),
            )))?;
            (name, new_id, self.library.variants.get(&id).cloned())
        };
        let mut steps = Vec::new();
        if let Some(mut variants) = copy {
            for (variant, _) in variants.iter() {
                steps.push(FileStep::Copy {
                    from: files::variant_file(
                        &found.program_name,
                        found.name.as_str(),
                        variant.as_str(),
                    ),
                    to: files::variant_file(&found.program_name, name.as_str(), variant.as_str()),
                    required: true,
                });
            }
            variants.renew_ids();
            self.library.variants.insert(new_id, variants);
        }
        self.files.extend(steps);
        Ok(())
    }

    /// A copy of icon variant `id` in its item, under a free name.
    fn duplicate_variant(&mut self, id: EntityId<kind::Variant>) -> Result<()> {
        let at =
            locate_variant(&self.library, id).ok_or(CommitError::NotFound(EntityKind::Variant))?;
        let name = {
            let variants = self.library.variants.entry(at.item).or_default();
            let name = fresh(at.name.as_str(), |key| variants.contains(key));
            check_name(&name)?;
            // A free name, so `add` takes it.
            variants.add(name.clone(), ());
            name
        };
        self.files.push(FileStep::Copy {
            from: files::variant_file(&at.program_name, at.item_name.as_str(), at.name.as_str()),
            to: files::variant_file(&at.program_name, at.item_name.as_str(), name.as_str()),
            required: true,
        });
        Ok(())
    }

    /// A copy of a program entity under a free name, in every list that
    /// holds it (a point at every resolution), with a copy of its one image
    /// when it has one.
    fn duplicate_in<K: OfProgram>(&mut self, id: EntityId<K>) -> Result<()> {
        let found = locate(&self.library, id).ok_or(CommitError::NotFound(K::KIND))?;
        let program = self
            .library
            .programs
            .by_id_mut(found.program)
            .ok_or(CommitError::NotFound(EntityKind::Program))?;
        let name: EntityName<K> = fresh(found.name.as_str(), |k| {
            K::lists(program).iter().any(|(_, list)| list.contains(k))
        });
        check_name(&name)?;
        for (_, list) in K::lists_mut(program) {
            if let Some(value) = list.get(found.name.key()).cloned() {
                list.add(name.clone(), value);
            }
        }
        if let (Some(from), Some(to)) = (
            files::entity_file(K::KIND, &found.program_name, found.name.as_str()),
            files::entity_file(K::KIND, &found.program_name, name.as_str()),
        ) {
            self.files.push(FileStep::Copy {
                from,
                to,
                required: false,
            });
        }
        Ok(())
    }

    fn action_macro_mut(&mut self, id: EntityId<kind::Action>) -> Result<&mut Macro> {
        let macro_ = self
            .library
            .action_macro(id)
            .ok_or(CommitError::NotFound(EntityKind::Action))?;
        self.library
            .macros
            .by_id_mut(macro_)
            .ok_or(CommitError::NotFound(EntityKind::Macro))
    }

    fn rename(&mut self, target: AnyTarget, to: &str, replace: Option<Replace>) -> Result<()> {
        match target {
            AnyTarget::Macro(id) => self.rename_macro(id, EntityName::new(to), replace),
            AnyTarget::Program(id) => self.rename_program(id, EntityName::new(to), replace),
            AnyTarget::Variable(id) => self.rename_variable(id, EntityName::new(to), replace),
            AnyTarget::Item(id) => self.rename_item(id, EntityName::new(to), replace),
            AnyTarget::Point(id) => self.rename_in(id, EntityName::new(to), replace),
            AnyTarget::SearchArea(id) => self.rename_in(id, EntityName::new(to), replace),
            AnyTarget::Mask(id) => self.rename_in(id, EntityName::new(to), replace),
            AnyTarget::Atlas(id) => self.rename_in(id, EntityName::new(to), replace),
            AnyTarget::Variant(id) => self.rename_variant(id, EntityName::new(to), replace),
            AnyTarget::Action(_) | AnyTarget::OverlayButton(_) => {
                unreachable!("Op::rename is bounded by Renamable, which these kinds lack")
            }
        }
    }

    /// An item renamed in its program: its icon variant files move with it.
    /// A name another item holds is taken over when `replace` says so, after
    /// its files go to the trash.
    fn rename_item(
        &mut self,
        id: EntityId<kind::Item>,
        to: EntityName<kind::Item>,
        replace: Option<Replace>,
    ) -> Result<()> {
        let found = locate::<kind::Item>(&self.library, id).ok_or(CommitError::NotFound(
            EntityKind::Of(ProgramEntityKind::Item),
        ))?;
        let (program_name, old) = (found.program_name, found.name);
        check_not_fixed(&old, || {
            target_of::<kind::Item>(&program_name, old.as_str())
        })?;
        check_name(&to)?;
        let taken = to.key() != old.key()
            && self
                .library
                .programs
                .by_id(found.program)
                .is_some_and(|(_, program)| program.items.contains(to.key()));
        let mut steps = Vec::new();
        let mut cleared = None;
        if taken {
            let holder = target_of::<kind::Item>(&program_name, to.as_str());
            let replace = replace.ok_or_else(|| CommitError::Taken(holder.clone()))?;
            let holder_id = self
                .library
                .programs
                .by_id(found.program)
                .and_then(|(_, program)| program.items.id(to.key()));
            if let Some(holder_id) = holder_id {
                if let Some(variants) = self.library.variants.remove(&holder_id) {
                    for (variant, _) in variants.iter() {
                        steps.push(FileStep::Trash {
                            path: files::variant_file(&program_name, to.as_str(), variant.as_str()),
                            required: true,
                        });
                    }
                }
            }
            if let Some(program) = self.library.programs.by_id_mut(found.program) {
                program.items.remove(to.key());
            }
            if replace == Replace::Clear {
                cleared = Some(EntityChange::Deleted(holder));
            }
        }
        if let Some(variants) = self.library.variants.get(&id) {
            for (variant, _) in variants.iter() {
                steps.push(FileStep::Move {
                    from: files::variant_file(&program_name, old.as_str(), variant.as_str()),
                    to: files::variant_file(&program_name, to.as_str(), variant.as_str()),
                    required: true,
                });
            }
        }
        if let Some(program) = self.library.programs.by_id_mut(found.program) {
            program.items.rename(id, to.clone());
        }
        if let Some(change) = cleared {
            self.follow(change);
        }
        self.follow(EntityChange::renamed(
            target_of::<kind::Item>(&program_name, old.as_str()),
            to.as_str(),
        ));
        self.files.extend(steps);
        Ok(())
    }

    /// An icon variant renamed in its item; its file moves with it. A name
    /// another variant of the item holds is replaced when `replace` says so.
    fn rename_variant(
        &mut self,
        id: EntityId<kind::Variant>,
        to: EntityName<kind::Variant>,
        replace: Option<Replace>,
    ) -> Result<()> {
        let at =
            locate_variant(&self.library, id).ok_or(CommitError::NotFound(EntityKind::Variant))?;
        check_not_fixed(&at.name, || {
            variant_target(&at.program_name, &at.item_name, &at.name)
        })?;
        check_name(&to)?;
        let mut steps = Vec::new();
        let mut cleared = None;
        {
            let variants = self.library.variants.entry(at.item).or_default();
            let taken = to.key() != at.name.key() && variants.contains(to.key());
            if taken {
                let holder = variant_target(&at.program_name, &at.item_name, &to);
                let replace = replace.ok_or_else(|| CommitError::Taken(holder.clone()))?;
                if kind::Variant::KIND.spec().is_fixed(to.key()) {
                    return Err(CommitError::Fixed(holder));
                }
                variants.remove(to.key());
                steps.push(FileStep::Trash {
                    path: files::variant_file(&at.program_name, at.item_name.as_str(), to.as_str()),
                    required: true,
                });
                if replace == Replace::Clear {
                    cleared = Some(EntityChange::Deleted(holder));
                }
            }
            variants.rename(id, to.clone());
        }
        steps.push(FileStep::Move {
            from: files::variant_file(&at.program_name, at.item_name.as_str(), at.name.as_str()),
            to: files::variant_file(&at.program_name, at.item_name.as_str(), to.as_str()),
            required: true,
        });
        if let Some(change) = cleared {
            self.follow(change);
        }
        self.follow(EntityChange::renamed(
            variant_target(&at.program_name, &at.item_name, &at.name),
            to.as_str(),
        ));
        self.files.extend(steps);
        Ok(())
    }

    fn rename_macro(
        &mut self,
        id: EntityId<kind::Macro>,
        to: EntityName<kind::Macro>,
        replace: Option<Replace>,
    ) -> Result<()> {
        let old = self
            .library
            .macros
            .by_id(id)
            .map(|(name, _)| name.clone())
            .ok_or(CommitError::NotFound(EntityKind::Macro))?;
        check_not_fixed(&old, || EntityTarget::Macro(old.clone()))?;
        check_name(&to)?;
        if to.key() != old.key() {
            if let Some(holder) = self.library.macro_holding(to.key()).cloned() {
                let replace = replace
                    .ok_or_else(|| CommitError::Taken(EntityTarget::Macro(holder.clone())))?;
                self.remove_macro(&holder, replace == Replace::Clear);
            }
        }
        self.library.macros.rename(id, to.clone());
        for (_, program) in self.library.programs.iter_mut() {
            let buttons = &mut program.overlay_buttons;
            if let Some(button) = buttons.id(old.key()) {
                buttons.rename(button, EntityName::new(to.as_str()));
            }
        }
        self.follow(EntityChange::renamed(EntityTarget::Macro(old), to.as_str()));
        Ok(())
    }

    /// Takes macro `name` out, loaded or not, with the overlay buttons
    /// named after it; with `clear`, every reference to it is cleared.
    fn remove_macro(&mut self, name: &EntityName<kind::Macro>, clear: bool) {
        self.library.macros.remove(name.key());
        self.library.broken_macros.retain(|b| b.name() != name);
        // The buttons named after it go with it, recorded so a
        // delete prompt can list them (`entities.md`).
        let mut removed_buttons = Vec::new();
        for (program_name, program) in self.library.programs.iter_mut() {
            if program.overlay_buttons.remove(name.key()).is_some() {
                removed_buttons.push(EntityTarget::OverlayButton(EntityRef::new(
                    program_name.as_str(),
                    name.as_str(),
                )));
            }
        }
        if clear {
            self.follow(EntityChange::Deleted(EntityTarget::Macro(name.clone())));
        }
        for target in removed_buttons {
            self.follow(EntityChange::Deleted(target));
        }
    }

    fn rename_program(
        &mut self,
        id: EntityId<kind::Program>,
        to: EntityName<kind::Program>,
        replace: Option<Replace>,
    ) -> Result<()> {
        let old = self
            .library
            .programs
            .by_id(id)
            .map(|(name, _)| name.clone())
            .ok_or(CommitError::NotFound(EntityKind::Program))?;
        check_not_fixed(&old, || EntityTarget::Program(old.clone()))?;
        check_name(&to)?;
        if to.key() != old.key() {
            if let Some(holder) = self.library.program_holding(to.key()).cloned() {
                let replace = replace
                    .ok_or_else(|| CommitError::Taken(EntityTarget::Program(holder.clone())))?;
                check_not_fixed(&holder, || EntityTarget::Program(holder.clone()))?;
                self.replace_program(&holder, id, replace);
            }
        }
        self.library.programs.rename(id, to.clone());
        self.files.extend(program_moves(&old, &to));
        self.follow(EntityChange::renamed(
            EntityTarget::Program(old),
            to.as_str(),
        ));
        Ok(())
    }

    /// Takes program `holder` out for program `survivor` to take its name.
    /// Overwrite clears only the references to its entities that the
    /// survivor has none of the same name for; Clear clears every
    /// reference to it. Either way its files go to the trash.
    fn replace_program(
        &mut self,
        holder: &EntityName<kind::Program>,
        survivor: EntityId<kind::Program>,
        replace: Replace,
    ) {
        let removed = self.library.programs.remove(holder.key());
        self.library.broken_programs.retain(|b| b.name() != holder);
        let mut steps = Vec::new();
        if let Some((_, gone)) = &removed {
            let items: Vec<EntityId<kind::Item>> =
                gone.items.entries().map(|(item, _, _)| item).collect();
            for item in items {
                self.library.variants.remove(&item);
            }
        }
        steps.extend(program_file_trash(holder));
        self.files.extend(steps);
        match replace {
            Replace::Clear => {
                self.follow(EntityChange::Deleted(EntityTarget::Program(holder.clone())))
            }
            Replace::Overwrite => {
                let Some((_, gone)) = removed else { return };
                let Some((_, kept)) = self.library.programs.by_id(survivor) else {
                    return;
                };
                let mut orphans = Vec::new();
                orphans_of::<kind::Item>(&gone, kept, holder, &mut orphans);
                orphans_of::<kind::Point>(&gone, kept, holder, &mut orphans);
                orphans_of::<kind::SearchArea>(&gone, kept, holder, &mut orphans);
                orphans_of::<kind::Mask>(&gone, kept, holder, &mut orphans);
                orphans_of::<kind::Atlas>(&gone, kept, holder, &mut orphans);
                orphans_of::<kind::OverlayButton>(&gone, kept, holder, &mut orphans);
                for change in orphans {
                    self.follow(change);
                }
            }
        }
    }

    fn rename_variable(
        &mut self,
        id: EntityId<kind::Variable>,
        to: EntityName<kind::Variable>,
        replace: Option<Replace>,
    ) -> Result<()> {
        let macro_ = self
            .library
            .variable_macro(id)
            .ok_or(CommitError::NotFound(EntityKind::Variable))?;
        let m = self
            .library
            .macros
            .by_id_mut(macro_)
            .ok_or(CommitError::NotFound(EntityKind::Macro))?;
        let decls = &mut m.variable_decls;
        let old = decls
            .by_id(id)
            .map(|(name, _)| name.clone())
            .ok_or(CommitError::NotFound(EntityKind::Variable))?;
        check_name(&to)?;
        if to.key() != old.key() && decls.contains(to.key()) {
            // A variable is named in text, not by a reference, so
            // Overwrite and Clear both just take the holder out.
            if replace.is_none() {
                return Err(CommitError::VariableTaken(to));
            }
            decls.remove(to.key());
        }
        decls.rename(id, to);
        Ok(())
    }

    /// A program entity renamed in every list that holds it (a point at
    /// every resolution), with its one image when it has one.
    fn rename_in<K: OfProgram>(
        &mut self,
        id: EntityId<K>,
        to: EntityName<K>,
        replace: Option<Replace>,
    ) -> Result<()> {
        let found = locate(&self.library, id).ok_or(CommitError::NotFound(K::KIND))?;
        let (program_name, old) = (found.program_name, found.name);
        check_not_fixed(&old, || target_of::<K>(&program_name, old.as_str()))?;
        check_name(&to)?;
        let program = self
            .library
            .programs
            .by_id_mut(found.program)
            .ok_or(CommitError::NotFound(EntityKind::Program))?;
        let taken = to.key() != old.key()
            && K::lists(program)
                .iter()
                .any(|(_, list)| list.contains(to.key()));
        let mut cleared = None;
        let mut steps = Vec::new();
        if taken {
            let holder = target_of::<K>(&program_name, to.as_str());
            let replace = replace.ok_or_else(|| CommitError::Taken(holder.clone()))?;
            let fixed = K::KIND.spec().is_fixed(to.key());
            if fixed {
                return Err(CommitError::Fixed(holder));
            }
            for (_, list) in K::lists_mut(program) {
                list.remove(to.key());
            }
            if let Some(path) = files::entity_file(K::KIND, &program_name, to.as_str()) {
                steps.push(FileStep::Trash {
                    path,
                    required: false,
                });
            }
            if replace == Replace::Clear {
                cleared = Some(EntityChange::Deleted(holder));
            }
        }
        for (_, list) in K::lists_mut(program) {
            if let Some(entity) = list.id(old.key()) {
                list.rename(entity, to.clone());
            }
        }
        if let (Some(from), Some(to_path)) = (
            files::entity_file(K::KIND, &program_name, old.as_str()),
            files::entity_file(K::KIND, &program_name, to.as_str()),
        ) {
            steps.push(FileStep::Move {
                from,
                to: to_path,
                required: false,
            });
        }
        if let Some(change) = cleared {
            self.follow(change);
        }
        self.follow(EntityChange::renamed(
            target_of::<K>(&program_name, old.as_str()),
            to.as_str(),
        ));
        self.files.extend(steps);
        Ok(())
    }

    fn delete(&mut self, target: AnyTarget) -> Result<()> {
        match target {
            AnyTarget::Macro(id) => {
                let name = self
                    .library
                    .macros
                    .by_id(id)
                    .map(|(name, _)| name.clone())
                    .ok_or(CommitError::NotFound(EntityKind::Macro))?;
                check_not_fixed(&name, || EntityTarget::Macro(name.clone()))?;
                self.remove_macro(&name, true);
            }
            AnyTarget::Program(id) => {
                let (name, gone) = self
                    .library
                    .programs
                    .by_id(id)
                    .ok_or(CommitError::NotFound(EntityKind::Program))?;
                let name = name.clone();
                check_not_fixed(&name, || EntityTarget::Program(name.clone()))?;
                let items: Vec<EntityId<kind::Item>> =
                    gone.items.entries().map(|(item, _, _)| item).collect();
                for item in items {
                    self.library.variants.remove(&item);
                }
                let steps = program_file_trash(&name);
                self.library.programs.remove(name.key());
                self.follow(EntityChange::Deleted(EntityTarget::Program(name)));
                self.files.extend(steps);
            }
            AnyTarget::Action(id) => {
                let m = self.action_macro_mut(id)?;
                if m.root.id == id {
                    return Err(CommitError::Root);
                }
                m.root.remove_by_id(id);
            }
            AnyTarget::Variable(id) => {
                let macro_ = self
                    .library
                    .variable_macro(id)
                    .ok_or(CommitError::NotFound(EntityKind::Variable))?;
                if let Some(m) = self.library.macros.by_id_mut(macro_) {
                    m.variable_decls.remove_by_id(id);
                }
            }
            AnyTarget::Item(id) => self.delete_item(id)?,
            AnyTarget::Point(id) => self.delete_in(id)?,
            AnyTarget::SearchArea(id) => self.delete_in(id)?,
            AnyTarget::Mask(id) => self.delete_in(id)?,
            AnyTarget::Atlas(id) => self.delete_in(id)?,
            AnyTarget::OverlayButton(id) => self.delete_in(id)?,
            AnyTarget::Variant(id) => self.delete_variant(id)?,
        }
        Ok(())
    }

    /// A broken entry deleted by name, as written: refused when no
    /// broken entry holds the name (a loaded entity is deleted by
    /// target, never by name), and when the name is fixed.
    fn delete_broken(&mut self, target: EntityTarget) -> Result<()> {
        match target {
            EntityTarget::Macro(name) => {
                if !self.library.broken_macros.iter().any(|b| b.name() == &name) {
                    return Err(CommitError::NotFound(EntityKind::Macro));
                }
                check_not_fixed(&name, || EntityTarget::Macro(name.clone()))?;
                self.remove_macro(&name, true);
            }
            EntityTarget::Program(name) => {
                if !self
                    .library
                    .broken_programs
                    .iter()
                    .any(|b| b.name() == &name)
                {
                    return Err(CommitError::NotFound(EntityKind::Program));
                }
                check_not_fixed(&name, || EntityTarget::Program(name.clone()))?;
                let steps = program_file_trash(&name);
                self.library.broken_programs.retain(|b| b.name() != &name);
                self.follow(EntityChange::Deleted(EntityTarget::Program(name)));
                self.files.extend(steps);
            }
            other => {
                return Err(CommitError::NotFound(match other {
                    EntityTarget::Macro(_) => EntityKind::Macro,
                    EntityTarget::Program(_) => EntityKind::Program,
                    EntityTarget::Item(_)
                    | EntityTarget::Point(_)
                    | EntityTarget::SearchArea(_)
                    | EntityTarget::Mask(_)
                    | EntityTarget::Atlas(_)
                    | EntityTarget::OverlayButton(_) => EntityKind::Of(ProgramEntityKind::Item),
                    EntityTarget::Variant { .. } => EntityKind::Variant,
                }));
            }
        }
        Ok(())
    }

    /// The Quick Access Hub appears in General when absent (created
    /// with General), or its locked face is repaired when present —
    /// the one button no user op may create (its reserved name is no
    /// macro's, so the named-after-a-macro check cannot pass it).
    /// Without General there is nowhere to seed it: a no-op.
    fn seed_quick_access_hub(&mut self) -> Result<()> {
        let general = NameKey::of(sqyre_domain::GENERAL_PROGRAM);
        let Some(id) = self.library.programs.id(&general) else {
            return Ok(());
        };
        let Some(program) = self.library.programs.by_id_mut(id) else {
            return Ok(());
        };
        let hub_key = NameKey::of(sqyre_domain::QUICK_ACCESS_HUB_NAME);
        match program.overlay_buttons.get_mut(&hub_key) {
            Some(btn) => {
                crate::settings::repair_quick_access_hub(btn);
            }
            None => {
                program.overlay_buttons.add(
                    EntityName::<kind::OverlayButton>::new(sqyre_domain::QUICK_ACCESS_HUB_NAME),
                    crate::settings::default_quick_access_hub_button(),
                );
            }
        }
        Ok(())
    }

    /// The Temporary program appears when absent — the one program no
    /// user op may create (its name is reserved for recording).
    fn seed_temporary_program(&mut self) -> Result<()> {
        let key = NameKey::of(sqyre_domain::TEMPORARY_PROGRAM);
        if self.library.programs.id(&key).is_none() {
            self.library.programs.add(
                EntityName::<kind::Program>::new(sqyre_domain::TEMPORARY_PROGRAM),
                Program {
                    meta: ProgramMeta::default(),
                    ..Program::default()
                },
            );
        }
        Ok(())
    }

    /// A whole macro document under `name`, replacing `replaces` when
    /// named: the replaced entry (loaded or broken) goes without
    /// clearing references or its overlay button, a rename follows
    /// references and the button like a rename does, and a taken
    /// name is uniquified free.
    fn replace_macro_document(
        &mut self,
        replaces: Option<EntityName<kind::Macro>>,
        name: EntityName<kind::Macro>,
        macro_: Macro,
    ) -> Result<()> {
        if let Some(src) = &replaces {
            check_not_fixed(src, || EntityTarget::Macro(src.clone()))?;
            self.library.macros.remove(src.key());
            self.library.broken_macros.retain(|b| b.name() != src);
            if name.key() != src.key() {
                for (_, program) in self.library.programs.iter_mut() {
                    let buttons = &mut program.overlay_buttons;
                    if let Some(button) = buttons.id(src.key()) {
                        buttons.rename(button, EntityName::new(name.as_str()));
                    }
                }
                self.follow(EntityChange::renamed(
                    EntityTarget::Macro(src.clone()),
                    name.as_str(),
                ));
            }
        }
        let name = fresh(name.as_str(), |k| self.library.macro_holding(k).is_some());
        check_name(&name)?;
        self.library.macros.add(name, macro_);
        Ok(())
    }

    /// An item deleted with its icon variants and their files.
    fn delete_item(&mut self, id: EntityId<kind::Item>) -> Result<()> {
        let found = locate::<kind::Item>(&self.library, id).ok_or(CommitError::NotFound(
            EntityKind::Of(ProgramEntityKind::Item),
        ))?;
        let target = target_of::<kind::Item>(&found.program_name, found.name.as_str());
        check_not_fixed(&found.name, || target.clone())?;
        let mut steps = Vec::new();
        if let Some(variants) = self.library.variants.remove(&id) {
            for (variant, _) in variants.iter() {
                steps.push(FileStep::Trash {
                    path: files::variant_file(
                        &found.program_name,
                        found.name.as_str(),
                        variant.as_str(),
                    ),
                    required: true,
                });
            }
        }
        if let Some(program) = self.library.programs.by_id_mut(found.program) {
            program.items.remove_by_id(id);
        }
        self.follow(EntityChange::Deleted(target));
        self.files.extend(steps);
        Ok(())
    }

    /// An icon variant deleted, its file to the trash. An item keeps its
    /// last one.
    fn delete_variant(&mut self, id: EntityId<kind::Variant>) -> Result<()> {
        let at =
            locate_variant(&self.library, id).ok_or(CommitError::NotFound(EntityKind::Variant))?;
        let target = variant_target(&at.program_name, &at.item_name, &at.name);
        check_not_fixed(&at.name, || target.clone())?;
        {
            let variants = self.library.variants.entry(at.item).or_default();
            if variants.len() <= 1 {
                return Err(CommitError::LastVariant(target));
            }
            variants.remove_by_id(id);
        }
        self.follow(EntityChange::Deleted(target));
        self.files.push(FileStep::Trash {
            path: files::variant_file(&at.program_name, at.item_name.as_str(), at.name.as_str()),
            required: true,
        });
        Ok(())
    }

    /// A program entity deleted from every list that holds it (a point at
    /// every resolution), its one image to the trash when it has one.
    fn delete_in<K: OfProgram>(&mut self, id: EntityId<K>) -> Result<()> {
        let found = locate(&self.library, id).ok_or(CommitError::NotFound(K::KIND))?;
        let target = target_of::<K>(&found.program_name, found.name.as_str());
        check_not_fixed(&found.name, || target.clone())?;
        if let Some(program) = self.library.programs.by_id_mut(found.program) {
            for (_, list) in K::lists_mut(program) {
                list.remove(found.name.key());
            }
        }
        self.follow(EntityChange::Deleted(target));
        if let Some(path) = files::entity_file(K::KIND, &found.program_name, found.name.as_str()) {
            self.files.push(FileStep::Trash {
                path,
                required: false,
            });
        }
        Ok(())
    }

    fn update(&mut self, updated: &Updated) -> Result<()> {
        let library = &mut self.library;
        match updated {
            Updated::Macro(id, meta) => {
                library
                    .macros
                    .by_id_mut(*id)
                    .ok_or(CommitError::NotFound(EntityKind::Macro))?
                    .meta = meta.clone();
            }
            Updated::Program(id, meta) => {
                library
                    .programs
                    .by_id_mut(*id)
                    .ok_or(CommitError::NotFound(EntityKind::Program))?
                    .meta = meta.clone();
            }
            Updated::Variable(id, decl) => {
                let macro_ = library
                    .variable_macro(*id)
                    .ok_or(CommitError::NotFound(EntityKind::Variable))?;
                let m = library
                    .macros
                    .by_id_mut(macro_)
                    .ok_or(CommitError::NotFound(EntityKind::Macro))?;
                if let Some(d) = m.variable_decls.by_id_mut(*id) {
                    *d = decl.clone();
                }
            }
            Updated::Action(id, draft) => {
                let m = self.action_macro_mut(*id)?;
                let action = m
                    .root
                    .find_by_id_mut(*id)
                    .ok_or(CommitError::NotFound(EntityKind::Action))?;
                save_action(action, draft)?;
            }
            Updated::Item(id, value) => self.update_in(*id, value)?,
            Updated::Point(id, value) => self.update_in(*id, value)?,
            Updated::SearchArea(id, value) => self.update_in(*id, value)?,
            Updated::Mask(id, value) => self.update_in(*id, value)?,
            Updated::Atlas(id, value) => self.update_in(*id, value)?,
            Updated::OverlayButton(id, value) => self.update_in(*id, value)?,
        }
        Ok(())
    }

    fn update_in<K: OfProgram>(&mut self, id: EntityId<K>, value: &K::Value) -> Result<()> {
        let found = locate(&self.library, id).ok_or(CommitError::NotFound(K::KIND))?;
        let program = self
            .library
            .programs
            .by_id_mut(found.program)
            .ok_or(CommitError::NotFound(EntityKind::Program))?;
        let list = K::list_at(program, found.at);
        if let Some(v) = list.by_id_mut(id) {
            *v = value.clone();
        }
        Ok(())
    }

    fn move_actions(
        &mut self,
        ids: &[EntityId<kind::Action>],
        to: TreeNodeRef,
        slot: InsertSlot,
    ) -> Result<()> {
        let into = self
            .library
            .action_macro(to.owner())
            .ok_or(CommitError::NotFound(EntityKind::Action))?;
        let root = &mut self
            .library
            .macros
            .by_id_mut(into)
            .ok_or(CommitError::NotFound(EntityKind::Macro))?
            .root;
        if ids.contains(&root.id) {
            return Err(CommitError::Root);
        }
        root.move_actions(ids, to, slot)?;
        Ok(())
    }
}

/// The steps that move a program's per-program folders and its process icon
/// from `old` to `new`.
fn program_moves(
    old: &EntityName<kind::Program>,
    new: &EntityName<kind::Program>,
) -> Vec<FileStep> {
    let mut steps: Vec<FileStep> = files::program_folders(old)
        .into_iter()
        .zip(files::program_folders(new))
        .map(|(from, to)| FileStep::MoveFolder { from, to })
        .collect();
    steps.push(FileStep::Move {
        from: files::process_icon(old),
        to: files::process_icon(new),
        required: false,
    });
    steps
}

/// The steps that copy a program's folders and process icon to `new`.
fn program_file_copies(
    old: &EntityName<kind::Program>,
    new: &EntityName<kind::Program>,
) -> Vec<FileStep> {
    let mut steps: Vec<FileStep> = files::program_folders(old)
        .into_iter()
        .zip(files::program_folders(new))
        .map(|(from, to)| FileStep::Copy {
            from,
            to,
            required: false,
        })
        .collect();
    steps.push(FileStep::Copy {
        from: files::process_icon(old),
        to: files::process_icon(new),
        required: false,
    });
    steps
}

/// The steps that trash a program's folders and process icon.
fn program_file_trash(program: &EntityName<kind::Program>) -> Vec<FileStep> {
    let mut steps: Vec<FileStep> = files::program_folders(program)
        .into_iter()
        .map(|path| FileStep::Trash {
            path,
            required: false,
        })
        .collect();
    steps.push(FileStep::Trash {
        path: files::process_icon(program),
        required: false,
    });
    steps
}

/// The deletes that clear references to `gone`'s entities of `K` that
/// `kept` has none of the same name for.
fn orphans_of<K: OfProgram>(
    gone: &Program,
    kept: &Program,
    gone_name: &EntityName<kind::Program>,
    out: &mut Vec<EntityChange>,
) {
    let kept_has = |key: &NameKey| K::lists(kept).iter().any(|(_, list)| list.contains(key));
    let mut seen: Vec<NameKey> = Vec::new();
    for (_, list) in K::lists(gone) {
        for (name, _) in list.iter() {
            if !kept_has(name.key()) && !seen.contains(name.key()) {
                seen.push(name.key().clone());
                out.push(EntityChange::Deleted(target_of::<K>(
                    gone_name,
                    name.as_str(),
                )));
            }
        }
    }
}

/// Saves `draft` to `action`: its own fields, keeping its identity and its
/// children, which change only by their own ops.
fn save_action(action: &mut Action, draft: &Action) -> Result<()> {
    if draft.action_type() != action.action_type() {
        return Err(CommitError::OtherType {
            action: action.action_type(),
            draft: draft.action_type(),
        });
    }
    let mut next = draft.clone();
    next.id = action.id;
    if let (Some(new), Some(old)) = (next.children_mut(), action.children_mut()) {
        std::mem::swap(new, old);
    }
    if let (Some(new), Some(old)) = (next.else_children_mut(), action.else_children_mut()) {
        std::mem::swap(new, old);
    }
    *action = next;
    Ok(())
}

#[cfg(test)]
mod tests;
