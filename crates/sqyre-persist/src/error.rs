//! Persist error type (leaf so child modules need not import through `lib.rs`).

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PersistError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Yaml(#[from] serde_yaml::Error),
    #[error(transparent)]
    Serialize(#[from] sqyre_serialize::SerializeError),
    /// `sqyre_validate::validate_entity_name` / name rules rejected input.
    #[error(transparent)]
    Validate(#[from] sqyre_validate::ValidateError),
    /// No `kind` entity is called `name` (in its owner).
    #[error("not found: {kind} {name:?}")]
    EntityNotFound {
        kind: sqyre_domain::EntityKind,
        name: String,
    },
    /// A create or rename would land on a `kind` entity that already holds `name`.
    #[error("{kind} {name:?} already exists")]
    EntityExists {
        kind: sqyre_domain::EntityKind,
        name: String,
    },
    /// The `kind` entity called `name` can't be renamed or deleted.
    #[error("the {kind} {name:?} can't be renamed or deleted")]
    Fixed {
        kind: sqyre_domain::EntityKind,
        name: String,
    },
    /// A change to a `kind` entity was given another kind's value.
    #[error("a {kind} needs a {kind} value")]
    ValueKind { kind: sqyre_domain::EntityKind },
    /// Deleting the variant would leave item `item` without an image.
    #[error("{item:?} needs at least one icon variant")]
    OnlyVariant { item: String },
    /// Item `item` already has the most icon variants an item may have.
    #[error("{item:?} already has {max} icon variants")]
    TooManyVariants { item: String, max: usize },
    /// A `kind` entity keeps no image of its own.
    #[error("a {} has no image", .0.spec().noun)]
    NoImage(sqyre_domain::EntityKind),
    /// Catalog name or path would escape the managed directory.
    #[error("{0}")]
    UnsafePath(String),
    /// `db.yaml` is not UTF-8.
    #[error("db.yaml is not UTF-8: {0}")]
    Utf8(#[from] std::str::Utf8Error),
    /// `db.yaml` has wrong shape.
    #[error("{0}")]
    InvalidShape(String),
    /// `db.yaml` did not load, so the library is read-only and never saved
    /// over (see [`crate::LibraryHandle::ReadOnly`]).
    #[error("db.yaml did not load, so changes are not saved; fix the file and reload")]
    NotLoaded,
    #[error("{0}")]
    Message(String),
}

pub type Result<T> = std::result::Result<T, PersistError>;
