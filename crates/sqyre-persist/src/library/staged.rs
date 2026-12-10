//! Icon variant files and entity images, staged during a change. A variant
//! is its file, so its writes, moves and removals run before the save and
//! stop the change when one fails; a failed save puts them back. An entity's
//! image ([`super::EntityOp::SetImage`]) is written the same way.

use super::Library;
use crate::{ProgramCatalog, Result};
use sqyre_domain::{EntityTarget, PROGRAM_DELIMITER};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// One variant file change waiting for the save.
#[derive(Debug, Clone)]
pub(crate) enum Staged {
    /// Write `png` as the variant (new, or a new image for one).
    Write {
        target: EntityTarget,
        png: Vec<u8>,
    },
    Move {
        from: EntityTarget,
        to: EntityTarget,
    },
    Remove(EntityTarget),
    /// Write or remove the image of program entity `target`.
    Image {
        target: EntityTarget,
        png: Option<Vec<u8>>,
    },
}

/// `{item}~{name}.png` in the program's icons folder; the unnamed variant is
/// the item's plain `{item}.png`.
pub(crate) fn variant_file(catalog: &ProgramCatalog, target: &EntityTarget) -> PathBuf {
    let EntityTarget::Variant {
        program,
        item,
        name,
    } = target
    else {
        return catalog.icons_dir("").join("__invalid__.png");
    };
    let file = if name.is_empty() {
        format!("{item}.png")
    } else {
        format!("{item}{PROGRAM_DELIMITER}{name}.png")
    };
    let ok = crate::is_safe_fs_entity_name(item)
        && (name.is_empty() || crate::is_safe_fs_entity_name(name));
    catalog
        .icons_dir(program)
        .join(if ok { file } else { "__invalid__.png".into() })
}

/// The names of `item`'s variants: its files on disk, with the changes
/// staged so far.
pub(crate) fn variant_names(lib: &Library, program: &str, item: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let own = format!("{item}.png");
    let prefix = format!("{item}{PROGRAM_DELIMITER}");
    if let Ok(rd) = std::fs::read_dir(lib.catalog.icons_dir(program)) {
        for entry in rd.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let file = entry.file_name();
            let Some(file) = file.to_str() else {
                continue;
            };
            if file == own {
                names.insert(String::new());
            } else if let Some(rest) = file.strip_prefix(&prefix) {
                if let Some(name) = rest.strip_suffix(".png") {
                    names.insert(name.to_string());
                }
            }
        }
    }
    let of_item = |t: &EntityTarget| matches!(t, EntityTarget::Variant { program: p, item: i, .. } if p == program && i == item);
    for staged in &lib.staged {
        match staged {
            Staged::Write { target, .. } if of_item(target) => {
                names.insert(target.name().to_string());
            }
            Staged::Move { from, to } if of_item(from) => {
                names.remove(from.name());
                names.insert(to.name().to_string());
            }
            Staged::Remove(target) if of_item(target) => {
                names.remove(target.name());
            }
            Staged::Write { .. }
            | Staged::Move { .. }
            | Staged::Remove(_)
            | Staged::Image { .. } => {}
        }
    }
    names
}

/// How to put one file back.
enum UndoStep {
    /// Write these bytes back, or remove the file when there were none.
    Restore {
        path: PathBuf,
        bytes: Option<Vec<u8>>,
    },
    MoveBack {
        from: PathBuf,
        to: PathBuf,
    },
}

/// The file changes a run made, newest last, to undo after a failed save.
pub(crate) struct Undo(Vec<UndoStep>);

impl Undo {
    /// Put every file back as it was, newest change first (best-effort: the
    /// change is already failing).
    pub(crate) fn undo(self) {
        for step in self.0.into_iter().rev() {
            match step {
                UndoStep::Restore {
                    path,
                    bytes: Some(bytes),
                } => {
                    let _ = std::fs::write(&path, bytes);
                    crate::invalidate_icon_fs_cache_under(&path);
                }
                UndoStep::Restore { path, bytes: None } => {
                    let _ = std::fs::remove_file(&path);
                    crate::invalidate_icon_fs_cache_under(&path);
                }
                UndoStep::MoveBack { from, to } => {
                    let _ = std::fs::rename(&from, &to);
                    crate::invalidate_icon_fs_cache_under(&from);
                    crate::invalidate_icon_fs_cache_under(&to);
                }
            }
        }
    }
}

/// Carry out `staged` in order. When one fails, the ones before it are put
/// back and the error stops the change.
pub(crate) fn run(catalog: &ProgramCatalog, staged: &[Staged]) -> Result<Undo> {
    let mut undo = Undo(Vec::new());
    for step in staged {
        if let Err(e) = run_one(catalog, step, &mut undo) {
            undo.undo();
            return Err(e);
        }
    }
    Ok(undo)
}

fn run_one(catalog: &ProgramCatalog, step: &Staged, undo: &mut Undo) -> Result<()> {
    match step {
        Staged::Write { target, png } => {
            let path = variant_file(catalog, target);
            let bytes = std::fs::read(&path).ok();
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, png)?;
            undo.0.push(UndoStep::Restore {
                path: path.clone(),
                bytes,
            });
            crate::invalidate_icon_fs_cache_under(&path);
        }
        Staged::Move { from, to } => {
            let (from, to) = (variant_file(catalog, from), variant_file(catalog, to));
            std::fs::rename(&from, &to)?;
            undo.0.push(UndoStep::MoveBack {
                from: to.clone(),
                to: from.clone(),
            });
            invalidate(&from);
            invalidate(&to);
        }
        Staged::Image { target, png } => {
            let path = catalog.entity_image(target);
            let bytes = std::fs::read(&path).ok();
            match png {
                Some(png) => {
                    if let Some(parent) = path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::write(&path, png)?;
                }
                None if bytes.is_some() => std::fs::remove_file(&path)?,
                None => return Ok(()),
            }
            undo.0.push(UndoStep::Restore {
                path: path.clone(),
                bytes,
            });
            invalidate(&path);
        }
        Staged::Remove(target) => {
            let path = variant_file(catalog, target);
            let bytes = std::fs::read(&path)?;
            std::fs::remove_file(&path)?;
            undo.0.push(UndoStep::Restore {
                path: path.clone(),
                bytes: Some(bytes),
            });
            invalidate(&path);
        }
    }
    Ok(())
}

fn invalidate(path: &Path) {
    crate::invalidate_icon_fs_cache_under(path);
}
