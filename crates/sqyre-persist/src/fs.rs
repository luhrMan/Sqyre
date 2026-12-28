//! File writes that never leave a half-written file.

use crate::error::{at, Result};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Write `bytes` to a temporary file beside `path`, then rename it over
/// `path`: a reader sees the old file or the new one, never part of one.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let written = fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        .map_err(at(&tmp))
        .and_then(|()| fs::rename(&tmp, path).map_err(at(path)));
    if written.is_err() {
        // The write already failed; a leftover temporary file is only clutter.
        let _ = fs::remove_file(&tmp);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_replaces_the_file_and_leaves_no_temporary_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("db.yaml");
        fs::write(&path, "old").unwrap();
        atomic_write(&path, b"new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert!(!tmp.path().join("db.yaml.tmp").exists());
    }

    #[test]
    fn a_failed_write_names_its_path() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("missing/db.yaml");
        let err = atomic_write(&path, b"x").unwrap_err();
        assert!(err.to_string().contains("db.yaml.tmp"), "{err}");
    }
}
