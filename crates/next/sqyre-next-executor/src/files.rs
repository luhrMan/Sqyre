//! Files a run reads and writes: only under the variables folder.
//!
//! A path an action names is relative to that folder. An absolute path, a
//! `..`, or a link on the way out of it is refused, so a shared macro
//! cannot read or write elsewhere.

use crate::error::Failure;
use crate::run::{Frame, Runner};
use crate::ActionError;
use sqyre_next_domain::{kind, EntityId, SaveVariable};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;

/// The destination Save Variable reads as the clipboard.
pub(crate) const CLIPBOARD: &str = "clipboard";

/// Why a file could not be read or written.
#[derive(Debug, Clone, Error)]
pub enum FileError {
    #[error("no variables folder is set, so a run reads and writes no files")]
    NoFolder,
    #[error("{} is outside the variables folder", path.display())]
    Outside { path: PathBuf },
    #[error("{} passes through a link", path.display())]
    Link { path: PathBuf },
    #[error("cannot read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: Arc<std::io::Error>,
    },
    #[error("cannot write {}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: Arc<std::io::Error>,
    },
}

/// `relative` under `dir`, if it stays inside it.
pub(crate) fn confine(dir: &Path, relative: &str) -> Result<PathBuf, FileError> {
    let rel = Path::new(relative.trim());
    let outside = || FileError::Outside {
        path: rel.to_path_buf(),
    };
    if rel.as_os_str().is_empty() {
        return Err(outside());
    }
    let mut path = dir.to_path_buf();
    for part in rel.components() {
        match part {
            Component::Normal(name) => path.push(name),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(outside())
            }
        }
        if path
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
        {
            return Err(FileError::Link {
                path: rel.to_path_buf(),
            });
        }
    }
    Ok(path)
}

/// The lines of `relative`, trailing blank lines dropped.
pub(crate) fn read_lines(dir: Option<&Path>, relative: &str) -> Result<Vec<String>, FileError> {
    let path = confine(dir.ok_or(FileError::NoFolder)?, relative)?;
    let text = std::fs::read_to_string(&path).map_err(|e| FileError::Read {
        path: path.clone(),
        source: Arc::new(e),
    })?;
    Ok(lines(&text))
}

/// `text`'s lines, trailing blank lines dropped.
pub(crate) fn lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| l.trim_end_matches('\r').to_string())
        .collect();
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    lines
}

fn write(path: &Path, text: &str, append: bool) -> Result<(), FileError> {
    let fail = |e| FileError::Write {
        path: path.to_path_buf(),
        source: Arc::new(e),
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(fail)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(append)
        .truncate(!append)
        .open(path)
        .map_err(fail)?;
    file.write_all(text.as_bytes()).map_err(fail)
}

impl Runner<'_> {
    /// Write a variable's value to the clipboard or a file. The value is
    /// never logged.
    pub(crate) fn save_variable(
        &mut self,
        id: EntityId<kind::Action>,
        save: &SaveVariable,
        frame: &Frame<'_>,
    ) -> Result<(), Failure> {
        let value = frame
            .vars
            .get(save.variable_name.key())
            .ok_or_else(|| ActionError::Unset {
                name: save.variable_name.clone(),
            })?
            .as_display();
        let destination = crate::text::expand(&save.destination, &frame.vars)?;
        if destination.trim().eq_ignore_ascii_case(CLIPBOARD) {
            self.kit.services.input.write_clipboard(&value)?;
            self.log(id, format!("Saved {} to the clipboard", save.variable_name));
            return Ok(());
        }
        let dir = self
            .kit
            .services
            .variables_dir
            .as_deref()
            .ok_or(FileError::NoFolder)?;
        let path = confine(dir, &destination)?;
        let mut text = value;
        if save.append && save.append_newline {
            text.push('\n');
        }
        write(&path, &text, save.append)?;
        self.log(
            id,
            format!("Saved {} to {}", save.variable_name, destination.trim()),
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests;
