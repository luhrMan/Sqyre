//! [`EntityId`]: who an entity is while Sqyre runs, whatever its name.

use crate::Kind;
use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use uuid::Uuid;

/// An entity's identity while Sqyre runs: given to each entity when it is
/// loaded or made, kept through renames, and never saved (the files refer
/// to entities by name). A view's path and an op's target hold one, so
/// neither changes when the entity is renamed.
pub struct EntityId<K: Kind> {
    uuid: Uuid,
    kind: PhantomData<fn() -> K>,
}

impl<K: Kind> EntityId<K> {
    /// A new identity, unlike any other.
    pub fn new() -> Self {
        Self {
            uuid: Uuid::new_v4(),
            kind: PhantomData,
        }
    }
}

impl<K: Kind> Default for EntityId<K> {
    fn default() -> Self {
        Self::new()
    }
}

// By hand: derives would bound `K`, which is a marker with no values.
impl<K: Kind> Clone for EntityId<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Kind> Copy for EntityId<K> {}

impl<K: Kind> PartialEq for EntityId<K> {
    fn eq(&self, other: &Self) -> bool {
        self.uuid == other.uuid
    }
}

impl<K: Kind> Eq for EntityId<K> {}

impl<K: Kind> PartialOrd for EntityId<K> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<K: Kind> Ord for EntityId<K> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.uuid.cmp(&other.uuid)
    }
}

impl<K: Kind> Hash for EntityId<K> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.uuid.hash(state);
    }
}

impl<K: Kind> fmt::Debug for EntityId<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}({})", K::KIND.spec().title, self.uuid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind;

    #[test]
    fn each_new_identity_is_its_own() {
        let a = EntityId::<kind::Macro>::new();
        let b = EntityId::<kind::Macro>::new();
        let copy = a;
        assert_ne!(a, b);
        assert_eq!(a, copy);
    }

    #[test]
    fn an_identity_shows_its_kind() {
        let id = EntityId::<kind::SearchArea>::new();
        assert!(format!("{id:?}").starts_with("Search Area("));
    }
}
