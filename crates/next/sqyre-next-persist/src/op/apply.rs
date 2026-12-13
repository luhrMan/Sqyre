//! Applying ops to a copy of the library: [`Library::preview`].
//!
//! Every op applies to the copy in order, and a refused one refuses them
//! all, so the library either takes every op or none. A rename or delete
//! follows through every reference in the copy's macros and programs.

use super::{AnyTarget, Change, Created, InMacro, InProgram, InTree, OfProgram, Replace, Updated};
use crate::Library;
use sqyre_next_domain::{
    kind, Action, ActionType, EntityChange, EntityId, EntityKind, EntityName, EntityTarget,
    InsertSlot, Kind, Macro, MacroMeta, NameKey, NameRule, Program, ProgramMeta, RefEdit,
    RefHolder, TreeError, TreeNodeRef, VariableDecl,
};
use sqyre_next_validate::{validate_named, ValidateError};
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

/// What a change does: each rename and delete, in order, and every
/// reference it rewrote or cleared. A preview shows it before the change;
/// a commit returns it after.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangeReport {
    pub(crate) changes: Vec<EntityChange>,
    pub(crate) edits: Vec<RefEdit>,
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
}

/// The library after ops, and what they did.
#[derive(Debug, Clone)]
pub(crate) struct Preview {
    pub(crate) library: Library,
    pub(crate) report: ChangeReport,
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
        };
        for op in ops {
            preview.apply(&op.change)?;
        }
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
            Change::Update(updated) => self.update(updated),
            Change::Move { target, to, slot } => self.move_action(*target, *to, *slot),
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
            Created::Item(place, value) => self.create_in(place, value)?,
            Created::Point(place, value) => self.create_in(place, value)?,
            Created::SearchArea(place, value) => self.create_in(place, value)?,
            Created::Mask(place, value) => self.create_in(place, value)?,
            Created::Atlas(place, value) => self.create_in(place, value)?,
            Created::OverlayButton(place, value) => self.create_in(place, value)?,
        }
        Ok(())
    }

    /// A new program entity. One named after another entity (an overlay
    /// button after its macro) takes that one's name, and is refused where
    /// the name is taken; any other takes a free one.
    fn create_in<K: OfProgram>(&mut self, place: &InProgram<K>, value: &K::Value) -> Result<()> {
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
        list.add(name, value.clone());
        Ok(())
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
                let (base, mut copy) = (name.as_str().to_string(), p.clone());
                copy.renew_ids();
                let name = fresh(&base, |k| library.program_holding(k).is_some());
                library.programs.add(name, copy);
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
            AnyTarget::Item(id) => self.duplicate_in(id)?,
            AnyTarget::Point(id) => self.duplicate_in(id)?,
            AnyTarget::SearchArea(id) => self.duplicate_in(id)?,
            AnyTarget::Mask(id) => self.duplicate_in(id)?,
            AnyTarget::Atlas(id) => self.duplicate_in(id)?,
            AnyTarget::Variable(_) | AnyTarget::OverlayButton(_) => {
                unreachable!("Op::duplicate is bounded by Duplicable, which these kinds lack")
            }
        }
        Ok(())
    }

    /// A copy of a program entity under a free name, in every list that
    /// holds it (a point at every resolution).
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
        for (_, list) in K::lists_mut(program) {
            if let Some(value) = list.get(found.name.key()).cloned() {
                list.add(name.clone(), value);
            }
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
            AnyTarget::Item(id) => self.rename_in(id, EntityName::new(to), replace),
            AnyTarget::Point(id) => self.rename_in(id, EntityName::new(to), replace),
            AnyTarget::SearchArea(id) => self.rename_in(id, EntityName::new(to), replace),
            AnyTarget::Mask(id) => self.rename_in(id, EntityName::new(to), replace),
            AnyTarget::Atlas(id) => self.rename_in(id, EntityName::new(to), replace),
            AnyTarget::Action(_) | AnyTarget::OverlayButton(_) => {
                unreachable!("Op::rename is bounded by Renamable, which these kinds lack")
            }
        }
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
        for (_, program) in self.library.programs.iter_mut() {
            program.overlay_buttons.remove(name.key());
        }
        if clear {
            self.follow(EntityChange::Deleted(EntityTarget::Macro(name.clone())));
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
        self.follow(EntityChange::renamed(
            EntityTarget::Program(old),
            to.as_str(),
        ));
        Ok(())
    }

    /// Takes program `holder` out for program `survivor` to take its name.
    /// Overwrite clears only the references to its entities that the
    /// survivor has none of the same name for; Clear clears every
    /// reference to it.
    fn replace_program(
        &mut self,
        holder: &EntityName<kind::Program>,
        survivor: EntityId<kind::Program>,
        replace: Replace,
    ) {
        let removed = self.library.programs.remove(holder.key());
        self.library.broken_programs.retain(|b| b.name() != holder);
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
    /// every resolution).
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
            if replace == Replace::Clear {
                cleared = Some(EntityChange::Deleted(holder));
            }
        }
        for (_, list) in K::lists_mut(program) {
            if let Some(entity) = list.id(old.key()) {
                list.rename(entity, to.clone());
            }
        }
        if let Some(change) = cleared {
            self.follow(change);
        }
        self.follow(EntityChange::renamed(
            target_of::<K>(&program_name, old.as_str()),
            to.as_str(),
        ));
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
                let name = self
                    .library
                    .programs
                    .by_id(id)
                    .map(|(name, _)| name.clone())
                    .ok_or(CommitError::NotFound(EntityKind::Program))?;
                check_not_fixed(&name, || EntityTarget::Program(name.clone()))?;
                self.library.programs.remove(name.key());
                self.follow(EntityChange::Deleted(EntityTarget::Program(name)));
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
            AnyTarget::Item(id) => self.delete_in(id)?,
            AnyTarget::Point(id) => self.delete_in(id)?,
            AnyTarget::SearchArea(id) => self.delete_in(id)?,
            AnyTarget::Mask(id) => self.delete_in(id)?,
            AnyTarget::Atlas(id) => self.delete_in(id)?,
            AnyTarget::OverlayButton(id) => self.delete_in(id)?,
        }
        Ok(())
    }

    /// A program entity deleted from every list that holds it (a point at
    /// every resolution).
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

    fn move_action(
        &mut self,
        id: EntityId<kind::Action>,
        to: TreeNodeRef,
        slot: InsertSlot,
    ) -> Result<()> {
        let from = self
            .library
            .action_macro(id)
            .ok_or(CommitError::NotFound(EntityKind::Action))?;
        let into = self
            .library
            .action_macro(to.owner())
            .ok_or(CommitError::NotFound(EntityKind::Action))?;
        let macros = &mut self.library.macros;
        let source = macros
            .by_id_mut(from)
            .ok_or(CommitError::NotFound(EntityKind::Macro))?;
        if source.root.id == id {
            return Err(CommitError::Root);
        }
        if from == into {
            source.root.move_action(id, to, slot)?;
            return Ok(());
        }
        let action = source
            .root
            .remove_by_id(id)
            .ok_or(CommitError::NotFound(EntityKind::Action))?;
        macros
            .by_id_mut(into)
            .ok_or(CommitError::NotFound(EntityKind::Macro))?
            .root
            .insert_at(to, slot, action)?;
        Ok(())
    }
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
