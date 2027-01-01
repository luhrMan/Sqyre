//! File access whose errors say what was being done, and to which file.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, thiserror::Error)]
#[error("cannot {action} {}", path.display())]
pub(crate) struct FileError {
    action: &'static str,
    path: PathBuf,
    #[source]
    source: io::Error,
}

/// Adds what was being done, and to which file, to an I/O error.
pub(crate) trait FileContext<T> {
    fn during(self, action: &'static str, path: &Path) -> Result<T, FileError>;
}

impl<T> FileContext<T> for io::Result<T> {
    fn during(self, action: &'static str, path: &Path) -> Result<T, FileError> {
        self.map_err(|source| FileError {
            action,
            path: path.to_path_buf(),
            source,
        })
    }
}

pub(crate) fn read(path: &Path) -> Result<String, FileError> {
    std::fs::read_to_string(path).during("read", path)
}

/// `None` when `path` is gone.
pub(crate) fn existing<T>(
    action: &'static str,
    path: &Path,
    result: io::Result<T>,
) -> Result<Option<T>, FileError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).during(action, path),
    }
}

/// When `path` was last written; `None` when it is gone.
pub(crate) fn modified(path: &Path) -> Result<Option<SystemTime>, FileError> {
    let time = std::fs::symlink_metadata(path).and_then(|data| data.modified());
    existing("read", path, time)
}

/// Deletes `dir` and what is in it, if it is there.
pub(crate) fn remove_dir(dir: &Path) -> Result<(), FileError> {
    existing("delete", dir, std::fs::remove_dir_all(dir)).map(|_| ())
}

/// The last part of `path`; empty when it has none or is not UTF-8.
pub(crate) fn name(path: &Path) -> &str {
    path.file_name().and_then(OsStr::to_str).unwrap_or_default()
}
