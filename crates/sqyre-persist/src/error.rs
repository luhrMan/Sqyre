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
    /// A named program / point / collection / atlas / entity does not exist.
    #[error("not found: {0}")]
    NotFound(String),
    /// A program has no `kind` entity called `name`.
    #[error("not found: {kind} {name:?}")]
    EntityNotFound {
        kind: sqyre_domain::ProgramEntityKind,
        name: String,
    },
    /// A rename would land on a `kind` entity that already holds `name`.
    #[error("{kind} {name:?} already exists")]
    EntityExists {
        kind: sqyre_domain::ProgramEntityKind,
        name: String,
    },
    /// Catalog name or path would escape the managed directory.
    #[error("{0}")]
    UnsafePath(String),
    /// `db.yaml` is not UTF-8.
    #[error("db.yaml is not UTF-8: {0}")]
    Utf8(#[from] std::str::Utf8Error),
    /// `db.yaml` has wrong shape.
    #[error("{0}")]
    InvalidShape(String),
    #[error("{0}")]
    Message(String),
}

pub type Result<T> = std::result::Result<T, PersistError>;
