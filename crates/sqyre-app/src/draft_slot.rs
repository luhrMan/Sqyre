//! One form's unsaved edits: the draft, the value it started from, and
//! whether the two differ.

#[cfg(test)]
mod tests;

use serde::Serialize;
use sqyre_domain::EntityId;
use sqyre_persist::{Draft, Entity, Library, Op};
use sqyre_ui::Path;

use crate::core::Core;

/// The edits of one entity.
pub(crate) struct OpenDraft<E: Entity> {
    /// The draft to edit; `measure` after.
    pub(crate) draft: Draft<E>,
    /// The entity as the library last held it.
    base: E,
    /// Kept by `measure`, never encoded per frame.
    dirty: bool,
}

/// What a library change did to an open draft's entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rebased {
    /// It is as it was, or there were no edits and the draft follows.
    Same,
    /// It changed; the edits stay, over its new value.
    Moved,
    /// The library no longer holds it.
    Gone,
}

impl<E: Entity + PartialEq + Serialize> OpenDraft<E> {
    /// Edit entity `id`, when `library` holds it.
    pub(crate) fn new(library: &Library, id: EntityId<E::Kind>) -> Option<Self> {
        let draft = library.draft::<E>(library.target::<E::Kind>(id)?)?;
        Some(Self {
            base: draft.value.clone(),
            draft,
            dirty: false,
        })
    }

    pub(crate) fn id(&self) -> EntityId<E::Kind> {
        self.draft.target().id()
    }

    /// The entity as the library last held it.
    pub(crate) fn base(&self) -> &E {
        &self.base
    }

    /// Whether the draft holds edits to save.
    pub(crate) fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Compare the edited draft with its base, as written, so a
    /// case-only rename counts as a change.
    pub(crate) fn measure(&mut self) {
        self.dirty = written(&self.draft.value) != written(&self.base);
    }

    /// Follow a library change under the draft.
    pub(crate) fn rebase(&mut self, library: &Library) -> Rebased {
        match library.draft::<E>(self.draft.target()) {
            None => Rebased::Gone,
            Some(current) if current.value == self.base => Rebased::Same,
            Some(current) if !self.dirty => {
                self.base = current.value.clone();
                self.draft = current;
                Rebased::Same
            }
            Some(current) => {
                self.base = current.value;
                self.measure();
                Rebased::Moved
            }
        }
    }
}

fn written<E: Serialize>(value: &E) -> String {
    serde_yaml::to_string(value).unwrap_or_default()
}

/// The entity one form edits, while it edits one.
pub(crate) struct DraftSlot<E: Entity> {
    open: Option<OpenDraft<E>>,
}

impl<E: Entity> Default for DraftSlot<E> {
    fn default() -> Self {
        Self { open: None }
    }
}

impl<E: Entity + PartialEq + Serialize> DraftSlot<E> {
    /// Edit entity `id`, keeping the edits when it is already the one
    /// open. Whether the library holds it; the slot is empty when not.
    pub(crate) fn open(&mut self, library: &Library, id: EntityId<E::Kind>) -> bool {
        if self.open.as_ref().is_none_or(|open| open.id() != id) {
            self.open = OpenDraft::new(library, id);
        }
        self.open.is_some()
    }

    /// Drop the draft and its edits.
    pub(crate) fn clear(&mut self) {
        self.open = None;
    }

    /// Save `draft`, the open one; once it lands, its problems and the slot
    /// are cleared. Whether it did.
    pub(crate) fn commit(&mut self, core: &mut Core, draft: Draft<E>, scope: &Path) -> bool {
        let landed = core.commit(vec![Op::update(draft)], scope);
        if landed {
            core.report.forget(scope);
            self.clear();
        }
        landed
    }

    /// Drop the draft; its entity, when that dropped edits.
    pub(crate) fn close(&mut self) -> Option<EntityId<E::Kind>> {
        let open = self.open.take()?;
        open.is_dirty().then(|| open.id())
    }

    pub(crate) fn get(&self) -> Option<&Draft<E>> {
        self.open.as_ref().map(|open| &open.draft)
    }

    /// The draft to edit; `measure` after.
    pub(crate) fn get_mut(&mut self) -> Option<&mut Draft<E>> {
        self.open.as_mut().map(|open| &mut open.draft)
    }

    /// Whether entity `id` is the one being edited; `None` is no entity.
    pub(crate) fn is_of(&self, id: Option<EntityId<E::Kind>>) -> bool {
        self.open.as_ref().map(OpenDraft::id) == id
    }

    /// Whether `library` no longer holds the entity being edited.
    pub(crate) fn is_gone_from(&self, library: &Library) -> bool {
        self.open
            .as_ref()
            .is_some_and(|open| library.target::<E::Kind>(open.id()).is_none())
    }

    /// Whether the draft holds edits to save.
    pub(crate) fn is_dirty(&self) -> bool {
        self.open.as_ref().is_some_and(OpenDraft::is_dirty)
    }

    pub(crate) fn measure(&mut self) {
        if let Some(open) = &mut self.open {
            open.measure();
        }
    }

    /// Follow a library change under the open draft. Whether its entity
    /// changed; one that is gone takes the draft with it.
    pub(crate) fn rebase(&mut self, library: &Library) -> bool {
        match self.open.as_mut().map(|open| open.rebase(library)) {
            Some(Rebased::Moved) => true,
            Some(Rebased::Gone) => {
                self.open = None;
                false
            }
            Some(Rebased::Same) | None => false,
        }
    }
}
