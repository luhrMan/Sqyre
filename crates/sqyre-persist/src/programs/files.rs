//! An entity's image files, from its kind's [`FileLayout`]: where they are,
//! and moving or removing them with the entity. Failures are reported as an
//! [`FsWarn`]; the change to the entity stands.

use super::mutate::FsWarn;
use super::ProgramCatalog;
use crate::fs_name::{confined_join_or_invalid, is_safe_fs_entity_name};
use sqyre_domain::{EntityKind, EntityTarget, FileLayout, ProgramEntityKind, PROGRAM_DELIMITER};
use std::path::{Path, PathBuf};

impl ProgramCatalog {
    /// The folder `layout` keeps `program`'s files in:
    /// `images/{folder}/{program}`, or `images/{folder}` when not per program.
    pub(crate) fn files_dir(&self, layout: &FileLayout, program: &str) -> PathBuf {
        let root = self.images_root().join(layout.folder);
        if layout.per_program {
            confined_join_or_invalid(&root, program)
        } else {
            root
        }
    }

    /// The file of entity `name` in `program`: `{name}.png` in
    /// [`Self::files_dir`].
    pub(crate) fn entity_file(&self, layout: &FileLayout, program: &str, name: &str) -> PathBuf {
        let file = if is_safe_fs_entity_name(name) {
            format!("{name}.png")
        } else {
            "__invalid__.png".to_string()
        };
        self.files_dir(layout, program).join(file)
    }

    /// The one file of `target`, for kinds that keep one.
    pub fn entity_image(&self, target: &EntityTarget) -> PathBuf {
        match target {
            EntityTarget::Of {
                kind,
                program,
                name,
            } => self.entity_file(files_of(EntityKind::Of(*kind)), program, name),
            EntityTarget::Program(name) => self.process_icon_path(name),
            _ => self.images_root().join("__invalid__.png"),
        }
    }

    /// Move the files of `kind` entity `old` in `program` to `new`, replacing
    /// what is there.
    pub(crate) fn rename_entity_files(
        &self,
        kind: EntityKind,
        program: &str,
        old: &str,
        new: &str,
    ) -> FsWarn {
        let layout = kind.spec().files.as_ref()?;
        if !self.safe_names(layout, program, old) {
            return None;
        }
        let dir = self.files_dir(layout, program);
        let mut warnings = Vec::new();
        visit_entity_files(&dir, old, layout.with_suffixes, |path, file_name| {
            let dest = dir.join(format!("{new}{}", &file_name[old.len()..]));
            if let Some(parent) = dest.parent() {
                if let Err(e) = std::fs::create_dir_all(parent) {
                    push(
                        &mut warnings,
                        &format!("could not create {} dir", layout.folder_label),
                        e,
                    );
                }
            }
            if dest.exists() {
                let _ = std::fs::remove_file(&dest);
            }
            if let Err(e) = std::fs::rename(&path, &dest) {
                push(
                    &mut warnings,
                    &format!("could not rename {}", layout.file_label),
                    e,
                );
            }
        });
        crate::invalidate_icon_fs_cache_under(&dir);
        take(warnings)
    }

    /// Remove the files of `kind` entity `name` in `program`, into the
    /// program's screen-cap trash when the layout says so.
    pub(crate) fn delete_entity_files(
        &self,
        kind: EntityKind,
        program: &str,
        name: &str,
    ) -> FsWarn {
        let layout = kind.spec().files.as_ref()?;
        if !self.safe_names(layout, program, name) {
            return None;
        }
        let dir = self.files_dir(layout, program);
        let mut warnings = Vec::new();
        let trash = layout
            .trash_on_delete
            .then(|| self.screen_cap_trash_dir(program));
        let trash = trash.filter(|trash| match std::fs::create_dir_all(trash) {
            Ok(()) => true,
            Err(e) => {
                push(&mut warnings, "could not create trash dir", e);
                false
            }
        });
        visit_entity_files(&dir, name, layout.with_suffixes, |path, file_name| {
            if let Some(trash) = &trash {
                if std::fs::rename(&path, unique_dest(trash, file_name)).is_ok() {
                    return;
                }
            }
            if let Err(e) = std::fs::remove_file(&path) {
                push(
                    &mut warnings,
                    &format!("could not remove {}", layout.file_label),
                    e,
                );
            }
        });
        crate::invalidate_icon_fs_cache_under(&dir);
        take(warnings)
    }

    /// Move program `old`'s folders (one per kind kept per program) and its
    /// own files to `new`.
    pub(crate) fn rename_program_files(&self, old: &str, new: &str) -> FsWarn {
        if !is_safe_fs_entity_name(old) {
            return None;
        }
        let mut warnings = Vec::new();
        for layout in program_folders() {
            let src = self.files_dir(layout, old);
            let dst = self.files_dir(layout, new);
            crate::invalidate_icon_fs_cache_under(&src);
            crate::invalidate_icon_fs_cache_under(&dst);
            if !src.is_dir() {
                continue;
            }
            if dst.exists() {
                // Do not fall through to rename when clear fails: on Windows,
                // MoveFileEx(REPLACE) can replace a blocking *file* with the
                // source directory, which would drop the source path.
                if let Err(e) = std::fs::remove_dir_all(&dst) {
                    let what = format!("could not clear destination {} dir", layout.folder_label);
                    push(&mut warnings, &what, e);
                    continue;
                }
            }
            if let Err(e) = std::fs::rename(&src, &dst) {
                let what = format!("could not rename program {} dir", layout.folder_label);
                push(&mut warnings, &what, e);
            }
        }
        if let Some(w) = self.rename_entity_files(EntityKind::Program, "", old, new) {
            warnings.push(w);
        }
        take(warnings)
    }

    /// Remove program `name`'s folders and its own files.
    pub(crate) fn delete_program_files(&self, name: &str) -> FsWarn {
        if !is_safe_fs_entity_name(name) {
            return None;
        }
        let mut warnings = Vec::new();
        for layout in program_folders() {
            let path = self.files_dir(layout, name);
            crate::invalidate_icon_fs_cache_under(&path);
            if !path.exists() {
                continue;
            }
            if let Err(e) = std::fs::remove_dir_all(&path) {
                let what = format!("could not remove program {} dir", layout.folder_label);
                push(&mut warnings, &what, e);
            }
        }
        if let Some(w) = self.delete_entity_files(EntityKind::Program, "", name) {
            warnings.push(w);
        }
        take(warnings)
    }

    /// Whether `program` (when the layout keeps a folder per program) and
    /// `name` are safe to use as path components.
    fn safe_names(&self, layout: &FileLayout, program: &str, name: &str) -> bool {
        (!layout.per_program || is_safe_fs_entity_name(program)) && is_safe_fs_entity_name(name)
    }
}

/// The layout of a kind that keeps files, for the path accessors.
pub(super) fn files_of(kind: EntityKind) -> &'static FileLayout {
    kind.spec()
        .files
        .as_ref()
        .expect("the path accessors name kinds whose spec lists files")
}

/// The kinds a program keeps a folder for, one per folder.
fn program_folders() -> impl Iterator<Item = &'static FileLayout> {
    let mut seen = Vec::new();
    ProgramEntityKind::ALL.into_iter().filter_map(move |kind| {
        let layout = kind.spec().files.as_ref().filter(|l| l.per_program)?;
        if seen.contains(&layout.folder) {
            return None;
        }
        seen.push(layout.folder);
        Some(layout)
    })
}

/// Call `visit` with each file of entity `name` in `dir`: `{name}.png`, and
/// `{name}~….png` when `with_suffixes`.
fn visit_entity_files(
    dir: &Path,
    name: &str,
    with_suffixes: bool,
    mut visit: impl FnMut(PathBuf, &str),
) {
    let own = format!("{name}.png");
    if !with_suffixes {
        let path = dir.join(&own);
        if path.is_file() {
            visit(path, &own);
        }
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let prefix = format!("{name}{PROGRAM_DELIMITER}");
    for entry in rd.flatten() {
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };
        if file_name == own || (file_name.starts_with(&prefix) && file_name.ends_with(".png")) {
            visit(entry.path(), file_name);
        }
    }
}

/// `file_name` in `dir`, numbered (`x_2.png`) past files already there.
fn unique_dest(dir: &Path, file_name: &str) -> PathBuf {
    let dest = dir.join(file_name);
    if !dest.exists() {
        return dest;
    }
    let stem = dest
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name);
    let ext = dest.extension().and_then(|s| s.to_str()).unwrap_or("png");
    (2..=u32::MAX)
        .map(|n| dir.join(format!("{stem}_{n}.{ext}")))
        .find(|candidate| !candidate.exists())
        .unwrap_or(dest)
}

fn push(warnings: &mut Vec<String>, what: &str, err: impl std::fmt::Display) {
    warnings.push(format!("{what}: {err}"));
}

fn take(warnings: Vec<String>) -> FsWarn {
    (!warnings.is_empty()).then(|| warnings.join("; "))
}
