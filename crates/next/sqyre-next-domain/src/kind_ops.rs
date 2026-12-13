//! What each kind of entity allows: the changes its row in `kinds!`
//! (`names.rs`) lists, as a value ([`EntityKind::ops`]) and as the sealed
//! traits that bound the library's op constructors.
//!
//! [`EntityKind::ops`]: crate::EntityKind::ops

use crate::Kind;

/// A change an entity may take, when its kind allows it. Editing an
/// entity's fields is not one: every kind's fields can be edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OpKind {
    New,
    Duplicate,
    Rename,
    Delete,
    Move,
}

impl OpKind {
    /// Every change, in the order menus list them.
    pub const ALL: [Self; 5] = [
        Self::New,
        Self::Duplicate,
        Self::Rename,
        Self::Delete,
        Self::Move,
    ];

    /// The change as menus and the Kinds table name it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::New => "New",
            Self::Duplicate => "Duplicate",
            Self::Rename => "Rename",
            Self::Delete => "Delete",
            Self::Move => "Move",
        }
    }
}

impl std::fmt::Display for OpKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// A kind whose entities can be created.
#[diagnostic::on_unimplemented(
    message = "`{Self}` entities cannot be created",
    note = "what a kind allows is its row in `kinds!` (sqyre-next-domain/src/names.rs)"
)]
pub trait Creatable: Kind {}

/// A kind whose entities can be duplicated.
#[diagnostic::on_unimplemented(
    message = "`{Self}` entities cannot be duplicated",
    note = "what a kind allows is its row in `kinds!` (sqyre-next-domain/src/names.rs)"
)]
pub trait Duplicable: Kind {}

/// A kind whose entities can be renamed.
#[diagnostic::on_unimplemented(
    message = "`{Self}` entities cannot be renamed",
    note = "what a kind allows is its row in `kinds!` (sqyre-next-domain/src/names.rs)"
)]
pub trait Renamable: Kind {}

/// A kind whose entities can be deleted.
#[diagnostic::on_unimplemented(
    message = "`{Self}` entities cannot be deleted",
    note = "what a kind allows is its row in `kinds!` (sqyre-next-domain/src/names.rs)"
)]
pub trait Deletable: Kind {}

/// A kind a field may name: a field holding one of its names is a
/// reference to the entity. A variable's name in a field is not: the action
/// either sets the variable or reads it, and the field says which.
#[diagnostic::on_unimplemented(
    message = "a field cannot name `{Self}` entities as a reference",
    note = "what a kind allows is its row in `kinds!` (sqyre-next-domain/src/names.rs)"
)]
pub trait Referable: Kind {}

/// A kind whose entities can be moved under another parent.
#[diagnostic::on_unimplemented(
    message = "`{Self}` entities cannot be moved",
    note = "what a kind allows is its row in `kinds!` (sqyre-next-domain/src/names.rs)"
)]
pub trait Movable: Kind {}
