//! One form's unsaved edits: the draft, the value it started from, and
//! whether the two differ.

#[cfg(test)]
mod tests;

use serde::Serialize;
use sqyre_domain::EntityId;
use sqyre_persist::{Draft, Entity, Library};

/// The entity one form edits, while it edits one.
pub(crate) struct DraftSlot<E: Entity> {
    open: Option<Open<E>>,
}

struct Open<E: Entity> {
    draft: Draft<E>,
    /// The entity as the library last held it.
    base: E,
    /// Kept by `measure`, never encoded per frame.
    dirty: bool,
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
        if self.get().is_some_and(|draft| draft.target().id() == id) {
            return true;
        }
        self.open = library
            .target::<E::Kind>(id)
            .and_then(|target| library.draft::<E>(target))
            .map(|draft| Open {
                base: draft.value.clone(),
                draft,
                dirty: false,
            });
        self.open.is_some()
    }

    /// Drop the draft and its edits.
    pub(crate) fn clear(&mut self) {
        self.open = None;
    }

    pub(crate) fn get(&self) -> Option<&Draft<E>> {
        self.open.as_ref().map(|open| &open.draft)
    }

    /// The draft to edit; `measure` after.
    pub(crate) fn get_mut(&mut self) -> Option<&mut Draft<E>> {
        self.open.as_mut().map(|open| &mut open.draft)
    }

    /// Whether the draft holds edits to save.
    pub(crate) fn is_dirty(&self) -> bool {
        self.open.as_ref().is_some_and(|open| open.dirty)
    }

    /// Compare the edited draft with its base, as written, so a
    /// case-only rename counts as a change.
    pub(crate) fn measure(&mut self) {
        if let Some(open) = &mut self.open {
            open.dirty = written(&open.draft.value) != written(&open.base);
        }
    }

    /// Follow a library change under the open draft: its edits stay, over
    /// the entity's new value. Whether the entity changed; one that is
    /// gone takes the draft with it.
    pub(crate) fn rebase(&mut self, library: &Library) -> bool {
        let Some(open) = &mut self.open else {
            return false;
        };
        match library.draft::<E>(open.draft.target()) {
            None => {
                self.open = None;
                false
            }
            Some(current) if current.value == open.base => false,
            Some(current) => {
                open.base = current.value;
                self.measure();
                true
            }
        }
    }
}

fn written<E: Serialize>(value: &E) -> String {
    serde_yaml::to_string(value).unwrap_or_default()
}
