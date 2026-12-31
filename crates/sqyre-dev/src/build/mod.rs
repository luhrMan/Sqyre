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
pub(crate) mod queue;
mod release;
pub(crate) mod smoke;
mod tool;
pub(crate) mod windows;

use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

use crate::files::{FileContext, FileError};
use crate::git::GitError;

pub(crate) use docker::host_path;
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
    #[error(transparent)]
    File(#[from] FileError),
    #[error(transparent)]
    Git(#[from] GitError),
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

pub(crate) use tool::cargo;

/// Where Cargo builds to.
pub(crate) fn target_dir(root: &Path) -> PathBuf {
    match crate::env::var_os("CARGO_TARGET_DIR") {
        Some(_) if tool::sandbox_target_dir() => root.join("target"),
        Some(dir) => PathBuf::from(dir),
        None => root.join("target"),
    }
}

/// `bin/`, where every finished build goes.
fn bin_dir(root: &Path) -> Result<PathBuf, FileError> {
    let bin = root.join("bin");
    create_dir(&bin)?;
    Ok(bin)
}

fn create_dir(dir: &Path) -> Result<(), FileError> {
    std::fs::create_dir_all(dir).during("create", dir)
}

/// Leaves `dir` empty.
fn fresh_dir(dir: &Path) -> Result<(), FileError> {
    remove_dir(dir)?;
    create_dir(dir)
}

fn remove_dir(dir: &Path) -> Result<(), FileError> {
    match std::fs::remove_dir_all(dir) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error).during("delete", dir),
        _ => Ok(()),
    }
}

/// Copies a file, creating the directory it goes in.
fn copy(from: &Path, to: &Path) -> Result<(), FileError> {
    if let Some(dir) = to.parent() {
        create_dir(dir)?;
    }
    std::fs::copy(from, to).during("copy", from)?;
    Ok(())
}

fn write(path: &Path, content: impl AsRef<[u8]>) -> Result<(), FileError> {
    std::fs::write(path, content).during("write", path)
}
