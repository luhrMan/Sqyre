//! Confine macro file I/O under the configured variables directory.

use crate::error::{ExecError, Result};
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Resolve `relative` under `base`, rejecting absolute paths, `..` / prefix
/// components, and any symlink encountered while walking down to the final
/// component. Rejecting symlinks (rather than only checking the final
/// canonicalized path) keeps this safe even when the target file does not
/// yet exist, which is the common case for `SaveVariable`.
pub(crate) fn resolve_under_dir(base: &Path, relative: &str) -> Result<PathBuf> {
    let rel = Path::new(relative);
    if rel.as_os_str().is_empty() {
        return Err(ExecError::Message("file path cannot be empty".into()));
    }
    if rel.is_absolute() {
        return Err(ExecError::Message(format!(
            "absolute file paths are not allowed: {relative}"
        )));
    }
    for c in rel.components() {
        match c {
            Component::Normal(s) => {
                if s.to_string_lossy().contains('\0') {
                    return Err(ExecError::Message(format!(
                        "file path contains NUL: {relative}"
                    )));
                }
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(ExecError::Message(format!(
                    "file path escapes variables directory: {relative}"
                )));
            }
        }
    }

    let mut resolved = base.to_path_buf();
    for c in rel.components() {
        if let Component::Normal(s) = c {
            resolved.push(s);
            let is_symlink = fs::symlink_metadata(&resolved)
                .map(|meta| meta.file_type().is_symlink())
                .unwrap_or(false);
            if is_symlink {
                return Err(ExecError::Message(format!(
                    "file path traverses a symlink: {relative}"
                )));
            }
        }
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Lexical confinement: relative paths (with `.` parts) resolve under
    /// `base`; empty, absolute, `..`-escaping and NUL paths are refused.
    #[test]
    fn resolve_under_dir_confines_paths_lexically() {
        let base = Path::new("/tmp/vars");
        for (rel, want) in [
            ("out.txt", base.join("out.txt")),
            ("./x.txt", base.join("x.txt")),
            ("a/./b.txt", base.join("a").join("b.txt")),
        ] {
            assert_eq!(resolve_under_dir(base, rel).unwrap(), want, "{rel:?}");
        }
        for rel in ["", "/etc/passwd", "../etc/passwd", "a/../../x"] {
            assert!(resolve_under_dir(base, rel).is_err(), "{rel:?}");
        }
        let err = resolve_under_dir(base, "a\0b.txt").unwrap_err().to_string();
        assert!(err.contains("NUL"), "{err}");
    }

    /// On disk: real directories resolve, a symlink out of `base` is refused
    /// as a directory component or as the leaf.
    #[cfg(unix)]
    #[test]
    fn resolve_under_dir_rejects_symlink_escape() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().expect("tempdir");
        let base = tmp.path().join("variables");
        fs::create_dir_all(base.join("sub")).expect("create base/sub");

        let outside = tmp.path().join("outside");
        fs::create_dir_all(&outside).expect("create outside dir");
        fs::write(outside.join("passwd"), b"secret").expect("write outside file");
        symlink(&outside, base.join("link")).expect("create dir symlink");
        symlink(outside.join("passwd"), base.join("leaf_link")).expect("create leaf symlink");

        assert!(resolve_under_dir(&base, "link/passwd").is_err());
        assert!(resolve_under_dir(&base, "leaf_link").is_err());
        assert_eq!(
            resolve_under_dir(&base, "real.txt").unwrap(),
            base.join("real.txt")
        );
        assert_eq!(
            resolve_under_dir(&base, "sub/x.txt").unwrap(),
            base.join("sub").join("x.txt")
        );
    }
}
