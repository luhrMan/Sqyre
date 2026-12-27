//! The commands that build, package and run Sqyre. Each prepares its files here and
//! hands plain commands to the tools, on this machine or in a container, so no
//! container needs a script of ours.

pub(crate) mod android;
pub(crate) mod appimage;
pub(crate) mod bundle;
pub(crate) mod desktop_entry;
mod docker;
pub(crate) mod emulator;
mod fetch;
pub(crate) mod flatpak;
pub(crate) mod ocr_models;
mod release;
pub(crate) mod smoke;
mod tool;
pub(crate) mod windows;

use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

pub(crate) use release::print_notes;

#[derive(Debug, thiserror::Error)]
pub(crate) enum BuildError {
    #[error("cannot start {program}")]
    Start {
        program: String,
        #[source]
        source: io::Error,
    },
    #[error("{command} failed ({status})")]
    Failed { command: String, status: ExitStatus },
    #[error("cannot {action} {}", path.display())]
    File {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("cannot download {url}")]
    Download {
        url: &'static str,
        #[source]
        source: Box<ureq::Error>,
    },
    #[error("{url} has SHA-256 {actual}, not the pinned {expected}")]
    Checksum {
        url: &'static str,
        expected: &'static str,
        actual: String,
    },
    #[error("{0} is not set")]
    NoVariable(&'static str),
    #[error("CHANGELOG.md has no notes under '## {0}'")]
    NoNotes(String),
    #[error("{name} {version} comes from {origin}: the Flatpak only gets crates.io crates")]
    ForeignCrate {
        name: String,
        version: String,
        origin: String,
    },
    #[error("{0}")]
    Unusable(String),
}

/// Adds what was being done, and to which file, to an I/O error.
trait FileContext<T> {
    fn during(self, action: &'static str, path: &Path) -> Result<T, BuildError>;
}

impl<T> FileContext<T> for io::Result<T> {
    fn during(self, action: &'static str, path: &Path) -> Result<T, BuildError> {
        self.map_err(|source| BuildError::File {
            action,
            path: path.to_path_buf(),
            source,
        })
    }
}

/// Where Cargo builds to.
fn target_dir(root: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from)
}

/// `bin/`, where every finished build goes.
fn bin_dir(root: &Path) -> Result<PathBuf, BuildError> {
    let bin = root.join("bin");
    create_dir(&bin)?;
    Ok(bin)
}

fn create_dir(dir: &Path) -> Result<(), BuildError> {
    std::fs::create_dir_all(dir).during("create", dir)
}

/// Leaves `dir` empty.
fn fresh_dir(dir: &Path) -> Result<(), BuildError> {
    remove_dir(dir)?;
    create_dir(dir)
}

fn remove_dir(dir: &Path) -> Result<(), BuildError> {
    match std::fs::remove_dir_all(dir) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error).during("delete", dir),
        _ => Ok(()),
    }
}

/// Copies a file, creating the directory it goes in.
fn copy(from: &Path, to: &Path) -> Result<(), BuildError> {
    if let Some(dir) = to.parent() {
        create_dir(dir)?;
    }
    std::fs::copy(from, to).during("copy", from)?;
    Ok(())
}

fn read(path: &Path) -> Result<String, BuildError> {
    std::fs::read_to_string(path).during("read", path)
}

fn write(path: &Path, content: impl AsRef<[u8]>) -> Result<(), BuildError> {
    std::fs::write(path, content).during("write", path)
}
