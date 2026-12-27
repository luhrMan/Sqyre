//! Undo and redo: each commit is one step.
//!
//! A step is the inverse of a commit: the macros and programs it changed
//! as they were before, each under its identity, with the entries that did
//! not load and the live hotkey tag filters when it changed those. Every
//! change lives inside a macro or a program, so putting those back undoes
//! it exactly, references included, and the targets naming them still
//! hold. Undoing a step records the step that redoes it, the same way.

use crate::broken::BrokenEntry;
use crate::db::Section;
use crate::files::Moved;
use crate::Library;
use sqyre_domain::{kind, Entities, EntityId, EntityName, Kind, TagName};
use std::collections::BTreeMap;
use std::sync::Arc;

/// How many steps undo keeps; the oldest go first.
pub const UNDO_LIMIT: usize = 100;

/// What the step to undo and the one to redo did ("deleted macro Farm"),
/// `None` where there is none: all that is seen of the history outside the
/// library.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UndoState {
    pub undo: Option<Arc<str>>,
    pub redo: Option<Arc<str>>,
}

/// The steps to undo, newest last, and the steps undo made to redo.
#[derive(Debug, Default)]
pub(crate) struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
}

impl History {
    pub(crate) fn state(&self) -> UndoState {
        UndoState {
            undo: self.next_undo().map(|step| step.described.clone()),
            redo: self.next_redo().map(|step| step.described.clone()),
        }
    }

    /// A commit's step: undoable, and nothing left to redo.
    pub(crate) fn committed(&mut self, step: Step) {
        if step.is_empty() {
            return;
        }
        self.undo.push(step);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub(crate) fn next_undo(&self) -> Option<&Step> {
        self.undo.last()
    }

    pub(crate) fn next_redo(&self) -> Option<&Step> {
        self.redo.last()
    }

    pub(crate) fn take_undo(&mut self) -> Option<Step> {
        self.undo.pop()
    }

    pub(crate) fn take_redo(&mut self) -> Option<Step> {
        self.redo.pop()
    }

    /// An undo's own inverse, to redo.
    pub(crate) fn undone(&mut self, redo: Step) {
        self.redo.push(redo);
    }

    /// A redo's own inverse, to undo again.
    pub(crate) fn redone(&mut self, undo: Step) {
        self.undo.push(undo);
    }

    /// A step that could not be saved goes back where it was.
    pub(crate) fn put_back_undo(&mut self, step: Step) {
        self.undo.push(step);
    }

    pub(crate) fn put_back_redo(&mut self, step: Step) {
        self.redo.push(step);
    }
}

/// One entry of a kind as a step keeps it: its identity, and its name and
/// value, or `None` where the library did not hold it.
type Kept<K, T> = (EntityId<K>, Option<(EntityName<K>, T)>);

/// Each item's icon variants, as a step keeps them.
pub(crate) type Variants = BTreeMap<EntityId<kind::Item>, Entities<kind::Variant, ()>>;

/// What a step puts back.
#[derive(Debug, Clone)]
pub(crate) struct Step {
    /// What the commit did; the same for the step that redoes it.
    described: Arc<str>,
    macros: Vec<Kept<kind::Macro, sqyre_domain::Macro>>,
    programs: Vec<Kept<kind::Program, sqyre_domain::Program>>,
    variants: Option<Variants>,
    broken_macros: Option<Vec<BrokenEntry<kind::Macro>>>,
    broken_programs: Option<Vec<BrokenEntry<kind::Program>>>,
    hotkey_tag_filters: Option<Vec<TagName>>,
    /// The file moves this step makes when it is applied, in order.
    pub(crate) moved: Vec<Moved>,
}

impl Step {
    fn is_empty(&self) -> bool {
        self.macros.is_empty()
            && self.programs.is_empty()
            && self.variants.is_none()
            && self.broken_macros.is_none()
            && self.broken_programs.is_none()
            && self.hotkey_tag_filters.is_none()
            && self.moved.is_empty()
    }

    /// What puts `after` back to `before`: each entry `after` changed, as
    /// `before` held it.
    pub(crate) fn between(
        before: &Library,
        after: &Library,
        filters_before: &[TagName],
        filters_after: &[TagName],
        described: &str,
    ) -> Self {
        Self {
            described: described.into(),
            macros: changed(&before.macros, &after.macros),
            programs: changed(&before.programs, &after.programs),
            variants: variants_changed(&before.variants, &after.variants),
            broken_macros: broken_changed(&before.broken_macros, &after.broken_macros),
            broken_programs: broken_changed(&before.broken_programs, &after.broken_programs),
            hotkey_tag_filters: (filters_before != filters_after).then(|| filters_before.to_vec()),
            moved: Vec::new(),
        }
    }

    /// The step that puts `library` (with `filters`) back as it is now,
    /// once this step is applied: the same entries, as they are now, and the
    /// file moves the other way round.
    pub(crate) fn inverse_in(&self, library: &Library, filters: &[TagName]) -> Self {
        Self {
            described: self.described.clone(),
            macros: now(&library.macros, &self.macros),
            programs: now(&library.programs, &self.programs),
            variants: self.variants.as_ref().map(|_| library.variants.clone()),
            broken_macros: self
                .broken_macros
                .as_ref()
                .map(|_| library.broken_macros.clone()),
            broken_programs: self
                .broken_programs
                .as_ref()
                .map(|_| library.broken_programs.clone()),
            hotkey_tag_filters: self.hotkey_tag_filters.as_ref().map(|_| filters.to_vec()),
            moved: crate::files::reversed_moves(&self.moved),
        }
    }

    /// Puts the step's entries back into `library` and `filters`.
    pub(crate) fn apply(&self, library: &mut Library, filters: &mut Vec<TagName>) {
        put_back(&mut library.macros, &self.macros);
        library.recheck(self.macros.iter().map(|(id, _)| *id));
        put_back(&mut library.programs, &self.programs);
        if let Some(variants) = &self.variants {
            library.variants = variants.clone();
        }
        if let Some(broken) = &self.broken_macros {
            library.broken_macros = broken.clone();
        }
        if let Some(broken) = &self.broken_programs {
            library.broken_programs = broken.clone();
        }
        if let Some(kept) = &self.hotkey_tag_filters {
            *filters = kept.clone();
        }
    }
}

/// Each entry of `before` that `after` does not save the same, as `before`
/// held it, and each one `after` added (as `None`).
fn changed<T: Section + Clone>(
    before: &Entities<T::K, T>,
    after: &Entities<T::K, T>,
) -> Vec<Kept<T::K, T>> {
    changed_ids(before, after)
        .into_iter()
        .map(|id| (id, before.by_id(id).map(|(n, v)| (n.clone(), v.clone()))))
        .collect()
}

/// The identity of each entry of `before` that `after` does not save the
/// same, then of each one `after` added. Names and references compare by
/// key, so a value is compared as it saves: a change of spelling is a
/// change. One that does not save counts as changed, as a step may hold
/// more than it changed.
pub(crate) fn changed_ids<T: Section>(
    before: &Entities<T::K, T>,
    after: &Entities<T::K, T>,
) -> Vec<EntityId<T::K>> {
    let saved = |v: &T| v.encode().ok();
    // A value the two still share was not changed: most of them, every time.
    let shared = |id| match (before.shared(id), after.shared(id)) {
        (Some(before), Some(after)) => Arc::ptr_eq(before, after),
        _ => false,
    };
    let mut ids = Vec::new();
    for (id, name, value) in before.entries() {
        let same = after.by_id(id).is_some_and(|(n, v)| {
            n.as_str() == name.as_str()
                && (shared(id) || saved(v).is_some_and(|s| Some(s) == saved(value)))
        });
        if !same {
            ids.push(id);
        }
    }
    for (id, _, _) in after.entries() {
        if before.by_id(id).is_none() {
            ids.push(id);
        }
    }
    ids
}

/// The icon variants when the map changed, as `before` held them.
fn variants_changed(before: &Variants, after: &Variants) -> Option<Variants> {
    fn signature(map: &Variants) -> Vec<(EntityId<kind::Item>, Vec<String>)> {
        map.iter()
            .map(|(id, entities)| {
                (
                    *id,
                    entities
                        .iter()
                        .map(|(name, ())| name.as_str().to_string())
                        .collect(),
                )
            })
            .collect()
    }
    (signature(before) != signature(after)).then(|| before.clone())
}

/// The entries `step` names, as `now` holds them.
fn now<K: Kind, T: Clone>(now: &Entities<K, T>, step: &[Kept<K, T>]) -> Vec<Kept<K, T>> {
    step.iter()
        .map(|(id, _)| {
            let held = now.by_id(*id).map(|(n, v)| (n.clone(), v.clone()));
            (*id, held)
        })
        .collect()
}

/// Takes out every entry `step` names, then puts back those it holds, so a
/// rename's two names never meet.
fn put_back<K: Kind, T: Clone>(entities: &mut Entities<K, T>, step: &[Kept<K, T>]) {
    for (id, _) in step {
        entities.remove_by_id(*id);
    }
    for (id, held) in step {
        if let Some((name, value)) = held {
            // The entries the step leaves alone are as they were when it
            // was taken, so neither the name nor the identity is held.
            let put = entities.put_back(*id, name.clone(), value.clone());
            debug_assert!(put, "a step's entry goes back where it was");
        }
    }
}

fn broken_changed<K: Kind>(
    before: &[BrokenEntry<K>],
    after: &[BrokenEntry<K>],
) -> Option<Vec<BrokenEntry<K>>> {
    let names = |b: &[BrokenEntry<K>]| {
        b.iter()
            .map(|e| e.name().as_str().to_string())
            .collect::<Vec<_>>()
    };
    (names(before) != names(after)).then(|| before.to_vec())
}

#[cfg(test)]
mod tests;
