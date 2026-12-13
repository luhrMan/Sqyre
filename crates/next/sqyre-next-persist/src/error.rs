//! What can go wrong reading or writing the library.

use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PersistError {
    /// The OS reports no home folder to keep the data folder in.
    #[error("there is no home folder to keep Sqyre's data in")]
    NoHome,
    /// A file or folder could not be read or written.
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// `db.yaml` as a whole did not load.
    #[error(transparent)]
    Db(#[from] crate::DbError),
    /// The library could not be written as `db.yaml`.
    #[error(transparent)]
    Encode(#[from] crate::EncodeError),
    /// The data-folder pointer names a folder by a relative path.
    #[error("{}: the data folder it names, {}, is not an absolute path", pointer.display(), named.display())]
    RelativePointer { pointer: PathBuf, named: PathBuf },
    /// A file that goes with an entity could not be moved, written or
    /// trashed.
    #[error(transparent)]
    File(#[from] crate::FileError),
}

pub type Result<T> = std::result::Result<T, PersistError>;

/// `map_err` for an I/O result at `path`.
pub(crate) fn at(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> PersistError {
    let path = path.into();
    move |source| PersistError::Io { path, source }
}
