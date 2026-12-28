//! What a new value of each saved type starts with.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::LazyLock;

use crate::{ActionKind, ActionType};

/// What new values start with where a person chose something else than
/// Sqyre's own start: a blank action, or the type's `Default`.
/// [`crate::Visit::changed`] compares with it.
#[derive(Debug, Default)]
pub struct NewValues {
    actions: HashMap<ActionType, ActionKind>,
    others: HashMap<TypeId, Box<dyn Any + Send + Sync>>,
}

impl NewValues {
    /// Every type at Sqyre's own start.
    pub fn built_in() -> &'static Self {
        static BUILT_IN: LazyLock<NewValues> = LazyLock::new(NewValues::default);
        &BUILT_IN
    }

    /// New actions of `kind`'s type start as `kind`.
    pub fn set_action(&mut self, kind: ActionKind) {
        self.actions.insert(kind.action_type(), kind);
    }

    /// The action chosen for new ones of `action_type`.
    pub fn action(&self, action_type: ActionType) -> Option<&ActionKind> {
        self.actions.get(&action_type)
    }

    /// New values of `T`, which is no action, start as `value`.
    pub fn set<T: Any + Send + Sync>(&mut self, value: T) {
        self.others.insert(TypeId::of::<T>(), Box::new(value));
    }

    /// The value chosen for new ones of `T`.
    pub fn get<T: Any>(&self) -> Option<&T> {
        self.others.get(&TypeId::of::<T>())?.downcast_ref()
    }
}
