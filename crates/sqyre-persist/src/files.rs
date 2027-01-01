//! Where an entity's files are under the data folder, and how a commit
//! carries out the file changes that go with it.
//!
//! Every path is relative to the [`DataDir`]; [`confined_join`] turns one
//! into a path under it, refusing a component that would escape. A commit
//! makes its file changes by moves alone (a write or a copy first lands in
//! the commit's trash), so undo is one rule: apply the recorded moves back
//! in reverse.

#[cfg(test)]
mod tests;

use crate::dirs::DataDir;
use crate::error::{at, Result};
use sqyre_domain::{kind, EntityKind, EntityName, Kind, ProgramEntityKind};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;
use uuid::Uuid;

/// The folder under the data folder that a commit's deleted and replaced
/// files wait in.
pub(crate) const TRASH_FOLDER: &str = "trash";
/// How long a commit's trash is kept before startup prunes it.
pub const TRASH_KEEP_DAYS: u64 = 30;
const SECONDS_PER_DAY: u64 = 24 * 60 * 60;

/// Why a file step could not be carried out.
#[derive(Debug, Error)]
pub enum FileError {
    /// A file or folder could not be written, copied or moved.
    #[error("could not {action} {}: {source}", path.display())]
    Io {
        action: FileAction,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    /// A required file or folder is not there.
    #[error("{} is missing", path.display())]
    Missing { path: PathBuf },
    /// A move would have overwritten a file; preview trashes it first.
    #[error("{} already exists", path.display())]
    Exists { path: PathBuf },
    /// A path component would escape the folder it is joined under.
    #[error("{name:?} is not a safe file name")]
    Unsafe { name: String },
}

/// What a file step was doing when it failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileAction {
    Write,
    Copy,
    Move,
    CreateFolder,
}

impl std::fmt::Display for FileAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Write => "write",
            Self::Copy => "copy",
            Self::Move => "move",
            Self::CreateFolder => "create",
        })
    }
}

/// The folder a kind's files sit in, relative to the data folder:
/// its layout's folder, or that folder's `{program}`; `None` for a kind with
/// no files.
pub(crate) fn entity_folder(
    kind: EntityKind,
    program: &EntityName<kind::Program>,
) -> Option<PathBuf> {
    let layout = kind.files()?;
    let mut path = PathBuf::from(layout.folder);
    if layout.per_program {
        path.push(program.as_str());
    }
    Some(path)
}

/// The file of a program's process icon, relative to the data folder.
pub(crate) fn process_icon(program: &EntityName<kind::Program>) -> PathBuf {
    file_in(kind::Program::KIND, program, program.as_str())
}

/// The one file of an entity of `kind` in `program`, relative to the
/// data folder; `None` for a kind with no single file (an item's images are
/// its variants').
pub(crate) fn entity_file(
    kind: EntityKind,
    program: &EntityName<kind::Program>,
    name: &str,
) -> Option<PathBuf> {
    match kind {
        EntityKind::Program => Some(process_icon(program)),
        EntityKind::Of(ProgramEntityKind::SearchArea | ProgramEntityKind::MousePath) => {
            Some(file_in(kind, program, name))
        }
        _ => None,
    }
}

/// The image of variant `variant` of item `item` in `program`, relative to
/// the data folder.
pub(crate) fn variant_file(
    program: &EntityName<kind::Program>,
    item: &str,
    variant: &str,
) -> PathBuf {
    let layout = kind::Variant::KIND
        .files()
        // A variant's files are its item's icons, so it always has a layout.
        .expect("an icon variant has an item's files");
    let mut path = PathBuf::from(layout.folder);
    if layout.per_program {
        path.push(program.as_str());
    }
    path.push(format!("{item}~{variant}.{}", layout.extension));
    path
}

/// Everything a program keeps on disk, relative to the data folder: each
/// per-program folder its entities keep their files in, then its process
/// icon. Two programs' lists pair up in order.
pub(crate) fn program_files(program: &EntityName<kind::Program>) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    for kind in EntityKind::ALL {
        let Some(layout) = kind.files() else {
            continue;
        };
        if !layout.per_program {
            continue;
        }
        let folder = PathBuf::from(layout.folder);
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    folders
        .into_iter()
        .map(|folder| folder.join(program.as_str()))
        .chain([process_icon(program)])
        .collect()
}

fn file_in(kind: EntityKind, program: &EntityName<kind::Program>, name: &str) -> PathBuf {
    let layout = kind
        .files()
        // Only a kind `entity_file` found a layout for reaches here.
        .expect("a kind with a file has a layout");
    let mut path = PathBuf::from(layout.folder);
    if layout.per_program {
        path.push(program.as_str());
    }
    path.push(format!("{name}.{}", layout.extension));
    path
}

/// Joins `relative` under `base`, refusing a component that is `..` or
/// absolute: no file step may reach outside the data folder.
pub(crate) fn confined_join(
    base: &Path,
    relative: &Path,
) -> std::result::Result<PathBuf, FileError> {
    if relative.as_os_str().is_empty() {
        return Err(FileError::Unsafe {
            name: String::new(),
        });
    }
    let mut out = base.to_path_buf();
    for component in relative.components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => {
                return Err(FileError::Unsafe {
                    name: relative.display().to_string(),
                })
            }
        }
    }
    Ok(out)
}

/// One file change a commit makes. Paths are relative to the data folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileStep {
    /// `from` (file or folder) to `to`. `required`: a missing `from` is an
    /// error (a variant is its file); otherwise a missing `from` is skipped
    /// (a search area may have no image yet).
    Move {
        from: PathBuf,
        to: PathBuf,
        required: bool,
    },
    /// New bytes at `to`.
    Write { to: PathBuf, bytes: Arc<[u8]> },
    /// A copy of `from` (file or folder) at `to`; a missing `from` follows
    /// `required`.
    Copy {
        from: PathBuf,
        to: PathBuf,
        required: bool,
    },
    /// `path` (file or folder) into this commit's trash; skipped when absent
    /// unless `required`.
    Trash { path: PathBuf, required: bool },
}

impl FileStep {
    pub(crate) fn moved(from: PathBuf, to: PathBuf, required: bool) -> Self {
        Self::Move { from, to, required }
    }

    pub(crate) fn copied(from: PathBuf, to: PathBuf, required: bool) -> Self {
        Self::Copy { from, to, required }
    }

    pub(crate) fn trashed(path: PathBuf, required: bool) -> Self {
        Self::Trash { path, required }
    }
}

/// A move that was made: what undo reverses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Moved {
    pub(crate) from: PathBuf,
    pub(crate) to: PathBuf,
}

/// One commit's trash folder: `trash/{unix_secs}-{uuid}` under the data
/// folder, made only when a step needs it.
#[derive(Debug)]
pub(crate) struct TrashDir {
    data: PathBuf,
    name: String,
}

impl TrashDir {
    /// A fresh trash folder for a commit made now.
    pub(crate) fn for_commit(data: &DataDir) -> Self {
        Self {
            data: data.path().to_path_buf(),
            name: format!("{}-{}", unix_secs(SystemTime::now()), Uuid::new_v4()),
        }
    }

    pub(crate) fn path(&self) -> PathBuf {
        self.data.join(TRASH_FOLDER).join(&self.name)
    }

    /// The folder, made when first needed.
    pub(crate) fn ensure(&self) -> std::result::Result<PathBuf, FileError> {
        let path = self.path();
        fs::create_dir_all(&path).map_err(|source| FileError::Io {
            action: FileAction::CreateFolder,
            path: path.clone(),
            source,
        })?;
        Ok(path)
    }
}

/// Carries out `steps` in order, returning the moves made. When one fails,
/// the moves already made are reversed and its error returned.
pub(crate) fn carry_out(
    data: &DataDir,
    trash: &TrashDir,
    steps: &[FileStep],
) -> std::result::Result<Vec<Moved>, FileError> {
    let mut moved = Vec::new();
    for step in steps {
        if let Err(error) = carry_out_one(data, trash, step, &mut moved) {
            undo_moves(&moved);
            return Err(error);
        }
    }
    Ok(moved)
}

fn carry_out_one(
    data: &DataDir,
    trash: &TrashDir,
    step: &FileStep,
    moved: &mut Vec<Moved>,
) -> std::result::Result<(), FileError> {
    match step {
        FileStep::Move { from, to, required } => move_rel(data, from, to, *required, moved),
        FileStep::Write { to, bytes } => {
            let staged = staged_path(trash, to)?;
            if let Some(parent) = staged.parent() {
                make_dir(parent)?;
            }
            fs::write(&staged, bytes).map_err(|source| FileError::Io {
                action: FileAction::Write,
                path: staged.clone(),
                source,
            })?;
            place(data, staged, to, moved)
        }
        FileStep::Copy { from, to, required } => {
            let source = confined_join(data.path(), from)?;
            if !source.exists() {
                return if *required {
                    Err(FileError::Missing { path: from.clone() })
                } else {
                    Ok(())
                };
            }
            let staged = staged_path(trash, to)?;
            if let Some(parent) = staged.parent() {
                make_dir(parent)?;
            }
            copy_any(&source, &staged)?;
            place(data, staged, to, moved)
        }
        FileStep::Trash { path, required } => {
            let source = confined_join(data.path(), path)?;
            if !source.exists() {
                return if *required {
                    Err(FileError::Missing { path: path.clone() })
                } else {
                    Ok(())
                };
            }
            let dest = confined_join(&trash.ensure()?, path)?;
            if let Some(parent) = dest.parent() {
                make_dir(parent)?;
            }
            rename(&source, &dest)?;
            moved.push(Moved {
                from: source,
                to: dest,
            });
            Ok(())
        }
    }
}

fn move_rel(
    data: &DataDir,
    from: &Path,
    to: &Path,
    required: bool,
    moved: &mut Vec<Moved>,
) -> std::result::Result<(), FileError> {
    let source = confined_join(data.path(), from)?;
    if !source.exists() {
        return if required {
            Err(FileError::Missing {
                path: from.to_path_buf(),
            })
        } else {
            Ok(())
        };
    }
    place(data, source, to, moved).map(|_| ())
}

/// Puts `source` (already inside the data folder or this commit's trash) at
/// `to` (relative to the data folder), recording the moves.
fn place(
    data: &DataDir,
    source: PathBuf,
    to: &Path,
    moved: &mut Vec<Moved>,
) -> std::result::Result<(), FileError> {
    let dest = confined_join(data.path(), to)?;
    if let Some(parent) = dest.parent() {
        make_dir(parent)?;
    }
    if source == dest {
        return Ok(());
    }
    if dest.exists() {
        // A case-only rename: on a case-insensitive file system `dest` is
        // `source` under another spelling. Move through a third name so the
        // two never meet.
        // On any other, `dest` is a file of its own and stays.
        if is_case_only(&source, &dest) && !is_listed(&dest)? {
            let middle = with_suffix(&dest, ".sqyre-rename");
            rename(&source, &middle)?;
            moved.push(Moved {
                from: source,
                to: middle.clone(),
            });
            rename(&middle, &dest)?;
            moved.push(Moved {
                from: middle,
                to: dest,
            });
            return Ok(());
        }
        return Err(FileError::Exists {
            path: to.to_path_buf(),
        });
    }
    rename(&source, &dest)?;
    moved.push(Moved {
        from: source,
        to: dest,
    });
    Ok(())
}

fn is_case_only(a: &Path, b: &Path) -> bool {
    a != b && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Whether the folder of `path` lists it spelled so. A case-insensitive
/// file system finds a file under any spelling and lists only its own.
fn is_listed(path: &Path) -> std::result::Result<bool, FileError> {
    let Some((folder, name)) = path.parent().zip(path.file_name()) else {
        return Ok(false);
    };
    let read = || -> std::io::Result<bool> {
        for entry in fs::read_dir(folder)? {
            if entry?.file_name() == name {
                return Ok(true);
            }
        }
        Ok(false)
    };
    read().map_err(|source| FileError::Io {
        action: FileAction::Move,
        path: path.to_path_buf(),
        source,
    })
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// The staged path of a write or copy inside this commit's trash:
/// `trash/{stamp}/staged/{to}`.
fn staged_path(trash: &TrashDir, to: &Path) -> std::result::Result<PathBuf, FileError> {
    confined_join(&trash.ensure()?.join("staged"), to)
}

fn rename(from: &Path, to: &Path) -> std::result::Result<(), FileError> {
    fs::rename(from, to).map_err(|source| FileError::Io {
        action: FileAction::Move,
        path: from.to_path_buf(),
        source,
    })
}

fn make_dir(path: &Path) -> std::result::Result<(), FileError> {
    fs::create_dir_all(path).map_err(|source| FileError::Io {
        action: FileAction::CreateFolder,
        path: path.to_path_buf(),
        source,
    })
}

fn copy_any(from: &Path, to: &Path) -> std::result::Result<(), FileError> {
    if from.is_dir() {
        make_dir(to)?;
        let entries = fs::read_dir(from).map_err(|source| FileError::Io {
            action: FileAction::Copy,
            path: from.to_path_buf(),
            source,
        })?;
        for entry in entries {
            let entry = entry.map_err(|source| FileError::Io {
                action: FileAction::Copy,
                path: from.to_path_buf(),
                source,
            })?;
            copy_any(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(from, to)
            .map(|_| ())
            .map_err(|source| FileError::Io {
                action: FileAction::Copy,
                path: from.to_path_buf(),
                source,
            })
    }
}

/// Reverses the moves made so far, best effort: the first error is the one
/// a caller reports.
fn undo_moves(moved: &[Moved]) {
    for step in moved.iter().rev() {
        if step.to.exists() && !step.from.exists() {
            let _ = fs::rename(&step.to, &step.from);
        }
    }
}

/// Carries out `moved` in reverse, for undoing a commit.
pub(crate) fn reverse_moves(moved: &[Moved]) -> std::result::Result<(), FileError> {
    for step in moved.iter().rev() {
        move_back(&step.to, &step.from)?;
    }
    Ok(())
}

/// Moves `from` to `to`, where an earlier commit had it: `from` must be
/// there and `to` free.
fn move_back(from: &Path, to: &Path) -> std::result::Result<(), FileError> {
    if !from.exists() {
        return Err(FileError::Missing {
            path: from.to_path_buf(),
        });
    }
    if to.exists() {
        return Err(FileError::Exists {
            path: to.to_path_buf(),
        });
    }
    if let Some(parent) = to.parent() {
        make_dir(parent)?;
    }
    rename(from, to)
}

/// Carries out `moved` in order, for redoing a commit or its undo. On
/// failure the moves already made are reversed.
pub(crate) fn apply_moves(moved: &[Moved]) -> std::result::Result<(), FileError> {
    let mut made = Vec::new();
    for step in moved {
        if let Err(error) = apply_one(step, &mut made) {
            undo_moves(&made);
            return Err(error);
        }
    }
    Ok(())
}

fn apply_one(step: &Moved, made: &mut Vec<Moved>) -> std::result::Result<(), FileError> {
    if step.from == step.to {
        return Ok(());
    }
    move_back(&step.from, &step.to)?;
    made.push(step.clone());
    Ok(())
}

/// The moves that undo `moved`: its reverse, each swapped.
pub(crate) fn reversed_moves(moved: &[Moved]) -> Vec<Moved> {
    moved
        .iter()
        .rev()
        .map(|step| Moved {
            from: step.to.clone(),
            to: step.from.clone(),
        })
        .collect()
}

/// Removes each child of `trash/` older than [`TRASH_KEEP_DAYS`]. A child
/// whose name does not begin with a timestamp is left alone.
pub fn prune_trash(data: &DataDir, now: SystemTime) -> Result<usize> {
    let trash = data.path().join(TRASH_FOLDER);
    let entries = match fs::read_dir(&trash) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(at(&trash)(e)),
    };
    let cutoff = now
        .checked_sub(std::time::Duration::from_secs(
            TRASH_KEEP_DAYS * SECONDS_PER_DAY,
        ))
        .unwrap_or(UNIX_EPOCH);
    let cutoff = unix_secs(cutoff);
    let mut removed = 0;
    for entry in entries {
        let entry = entry.map_err(at(&trash))?;
        let name = entry.file_name();
        let Some(stamp) = name.to_str().and_then(|n| n.split('-').next()) else {
            continue;
        };
        let Ok(stamp) = stamp.parse::<u64>() else {
            continue;
        };
        if stamp < cutoff {
            let path = entry.path();
            if path.is_dir() {
                fs::remove_dir_all(&path).map_err(at(&path))?;
            } else {
                fs::remove_file(&path).map_err(at(&path))?;
            }
            removed += 1;
        }
    }
    Ok(removed)
}

fn unix_secs(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
