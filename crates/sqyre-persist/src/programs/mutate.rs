//! Program catalog mutations (YAML encode, disk side effects).

use super::{encode_program, ProgramCatalog, ProgramData};
use crate::error::{PersistError, Result};
use crate::fs_name::is_safe_fs_entity_name;
use serde_yaml::{Mapping, Value};
use sqyre_domain::{EntityKind, PROGRAM_DELIMITER, TEMPORARY_PROGRAM};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Successful map mutation; `Some` means an expected `images/` side effect failed
/// (best-effort — memory still updated).
pub type FsWarn = Option<String>;

fn push_fs_err(warnings: &mut Vec<String>, what: &str, err: impl std::fmt::Display) {
    warnings.push(format!("{what}: {err}"));
}

fn take_fs_warning(warnings: Vec<String>) -> FsWarn {
    if warnings.is_empty() {
        None
    } else {
        Some(warnings.join("; "))
    }
}

/// Merge a non-fatal filesystem warning into an accumulated slot.
pub fn merge_fs_warning(dst: &mut FsWarn, warn: FsWarn) {
    let Some(w) = warn else {
        return;
    };
    match dst {
        None => *dst = Some(w),
        Some(existing) => {
            existing.push_str("; ");
            existing.push_str(&w);
        }
    }
}

impl ProgramCatalog {
    pub fn programs_mut(&mut self) -> &mut BTreeMap<String, ProgramData> {
        self.bump_generation();
        &mut self.programs
    }

    /// Encode typed catalog fields, merging `masks` / `collections` / unknown keys from `previous`.
    pub fn to_yaml_value(&self, previous: &Value) -> Value {
        let empty_root = Mapping::new();
        let prev_map = match previous {
            Value::Mapping(m) => m,
            _ => &empty_root,
        };
        let empty_prog = Mapping::new();
        let mut out = Mapping::new();
        for (name, data) in &self.programs {
            let prev_prog = prev_map
                .get(Value::String(name.clone()))
                .and_then(|v| v.as_mapping())
                .unwrap_or(&empty_prog);
            out.insert(Value::String(name.clone()), encode_program(data, prev_prog));
        }
        Value::Mapping(out)
    }

    pub fn create_program(&mut self, name: impl Into<String>) -> Result<()> {
        let name = name.into();
        let name = name.trim();
        sqyre_validate::validate_name(EntityKind::Program, name)?;
        self.insert_program(name)
    }

    /// Add an empty program called `name`. Callers check the name.
    fn insert_program(&mut self, name: &str) -> Result<()> {
        let name = name.to_string();
        if self.programs.contains_key(&name) {
            return Err(PersistError::EntityExists {
                kind: EntityKind::Program,
                name,
            });
        }
        let res = self.default_resolution_key();
        let scale = self.runtime_scale();
        let mut data = ProgramData {
            name: name.clone(),
            ..Default::default()
        };
        if !res.is_empty() {
            data.points.insert(res.clone(), BTreeMap::new());
            data.search_areas.insert(res.clone(), BTreeMap::new());
            data.coord_scales.insert(res, scale);
        }
        self.programs.insert(name, data);
        self.bump_generation();
        Ok(())
    }

    pub fn rename_program(&mut self, old: &str, new: &str) -> Result<FsWarn> {
        let new = new.trim();
        sqyre_validate::validate_name(EntityKind::Program, new)?;
        if old == new {
            return Ok(None);
        }
        if self.programs.contains_key(new) {
            return Err(PersistError::EntityExists {
                kind: EntityKind::Program,
                name: new.to_string(),
            });
        }
        let mut data = self
            .programs
            .remove(old)
            .ok_or_else(|| PersistError::EntityNotFound {
                kind: EntityKind::Program,
                name: old.to_string(),
            })?;
        data.name = new.to_string();
        let change = sqyre_domain::EntityChange::Renamed {
            target: sqyre_domain::EntityTarget::Program(old.to_string()),
            new_name: new.to_string(),
        };
        sqyre_domain::apply_tag_change(&mut data.tags, &change);
        super::name_tag::strip(&mut data.tags, new);
        for other in self.programs.values_mut() {
            sqyre_domain::apply_tag_change(&mut other.tags, &change);
            super::name_tag::strip(&mut other.tags, &other.name);
        }
        for (key, btn) in &mut data.overlay_buttons {
            btn.set_identity(new, key);
        }
        self.programs.insert(new.to_string(), data);
        // Move item icons / masks / search-area images with the program.
        let fs_warn = if is_safe_fs_entity_name(old) {
            self.rename_program_asset_dirs(old, new)
        } else {
            None
        };
        self.bump_generation();
        Ok(fs_warn)
    }

    /// Rename `images/{icons|masks|SearchAreas}/{old}` → `{new}` (best-effort).
    fn rename_program_asset_dirs(&self, old: &str, new: &str) -> FsWarn {
        let mut warnings = Vec::new();
        for (label, src, dst) in [
            ("icons", self.icons_dir(old), self.icons_dir(new)),
            ("masks", self.masks_dir(old), self.masks_dir(new)),
            (
                "search areas",
                self.search_areas_dir(old),
                self.search_areas_dir(new),
            ),
        ] {
            if !src.is_dir() {
                continue;
            }
            if dst.exists() {
                // Do not fall through to rename when clear fails: on Windows,
                // MoveFileEx(REPLACE) can replace a blocking *file* with the
                // source directory, which would drop the source path.
                if let Err(e) = std::fs::remove_dir_all(&dst) {
                    push_fs_err(
                        &mut warnings,
                        &format!("could not clear destination {label} dir"),
                        e,
                    );
                    continue;
                }
            }
            if let Err(e) = std::fs::rename(&src, &dst) {
                push_fs_err(
                    &mut warnings,
                    &format!("could not rename program {label} dir"),
                    e,
                );
            }
        }
        let src_icon = self.process_icon_path(old);
        if src_icon.is_file() {
            let dst_icon = self.process_icon_path(new);
            if let Some(parent) = dst_icon.parent() {
                if let Err(e) = std::fs::create_dir_all(parent) {
                    push_fs_err(&mut warnings, "could not create process-icon dir", e);
                }
            }
            let dest_ready = if !dst_icon.exists() {
                true
            } else if let Err(e) = std::fs::remove_file(&dst_icon) {
                push_fs_err(&mut warnings, "could not clear destination process icon", e);
                false
            } else {
                true
            };
            if dest_ready {
                if let Err(e) = std::fs::rename(&src_icon, &dst_icon) {
                    push_fs_err(&mut warnings, "could not rename process icon", e);
                }
            }
        }
        crate::invalidate_icon_fs_cache_under(&self.icons_dir(old));
        crate::invalidate_icon_fs_cache_under(&self.icons_dir(new));
        crate::invalidate_icon_fs_cache_under(&self.masks_dir(old));
        crate::invalidate_icon_fs_cache_under(&self.masks_dir(new));
        take_fs_warning(warnings)
    }

    pub fn delete_program(&mut self, name: &str) -> Result<FsWarn> {
        if self.programs.remove(name).is_none() {
            return Err(PersistError::EntityNotFound {
                kind: EntityKind::Program,
                name: name.to_string(),
            });
        }
        // Only touch the filesystem when the name cannot escape the images root.
        let fs_warn = if is_safe_fs_entity_name(name) {
            let mut warnings = Vec::new();
            let icons = self.icons_dir(name);
            let masks = self.masks_dir(name);
            let search_areas = self.search_areas_dir(name);
            crate::invalidate_icon_fs_cache_under(&icons);
            crate::invalidate_icon_fs_cache_under(&masks);
            for (label, path) in [
                ("icons", icons),
                ("masks", masks),
                ("search areas", search_areas),
            ] {
                if !path.exists() {
                    continue;
                }
                if let Err(e) = std::fs::remove_dir_all(&path) {
                    push_fs_err(
                        &mut warnings,
                        &format!("could not remove program {label} dir"),
                        e,
                    );
                }
            }
            let process_icon = self.process_icon_path(name);
            if process_icon.is_file() {
                if let Err(e) = std::fs::remove_file(&process_icon) {
                    push_fs_err(&mut warnings, "could not remove process icon", e);
                }
            }
            take_fs_warning(warnings)
        } else {
            None
        };
        self.bump_generation();
        Ok(fs_warn)
    }

    /// Bind a catalog program to a running OS window (`process_path` + `window_title`).
    ///
    /// Clearing the path (empty `process_path`) also removes any saved process icon PNG.
    pub fn set_process_binding(
        &mut self,
        program: &str,
        process_path: impl Into<String>,
        window_title: impl Into<String>,
    ) -> Result<()> {
        let process_path = process_path.into();
        let window_title = window_title.into();
        let clear_icon = process_path.trim().is_empty();
        {
            let p = self.program_mut(program)?;
            p.process_path = process_path;
            p.window_title = window_title;
        }
        if clear_icon {
            self.clear_process_icon(program);
        }
        Ok(())
    }

    /// Remove the persisted Running-program icon for `program` (best-effort).
    pub fn clear_process_icon(&self, program: &str) {
        if !is_safe_fs_entity_name(program) {
            return;
        }
        let path = self.process_icon_path(program);
        let _ = std::fs::remove_file(&path);
    }

    /// Set extra macro tags used for while-focused hotkey selection.
    ///
    /// A tag equal to the program name is dropped; that tag is derived.
    pub fn set_program_tags(&mut self, program: &str, tags: Vec<String>) -> Result<()> {
        let p = self.program_mut(program)?;
        p.tags = tags;
        super::name_tag::strip(&mut p.tags, program);
        let name = p.name.clone();
        super::name_tag::strip(&mut p.tags, &name);
        Ok(())
    }

    /// Move `{old}.png` and `{old}~*.png` icon files to the new item name.
    ///
    /// Clears any existing dest path first so overwrite-rename (Data Editor
    /// `delete_item` then `rename_item`) always leaves the source icons under
    /// the new name, including on platforms where `rename` cannot replace.
    pub(super) fn rename_item_icon_files(&self, program: &str, old: &str, new: &str) -> FsWarn {
        let dir = self.icons_dir(program);
        let prefix = format!("{old}{PROGRAM_DELIMITER}");
        let legacy = format!("{old}.png");
        let mut warnings = Vec::new();
        visit_item_icon_files(&dir, old, |path, name| {
            let dest_name = if name == legacy {
                format!("{new}.png")
            } else {
                format!("{new}{PROGRAM_DELIMITER}{}", &name[prefix.len()..])
            };
            let dest = dir.join(dest_name);
            if dest.exists() {
                let _ = std::fs::remove_file(&dest);
            }
            if let Err(e) = std::fs::rename(&path, &dest) {
                push_fs_err(&mut warnings, "could not rename item icon", e);
            }
        });
        crate::invalidate_icon_fs_cache_under(&dir);
        take_fs_warning(warnings)
    }

    /// Clear `{name}.png` and `{name}~*.png` from `icons_dir(program)`.
    ///
    /// Prefer moving into `images/ScreenCap/trash/{program}/`; if trash is
    /// unavailable or the move fails, remove the files so Image Search cannot
    /// keep finding them and overwrite-rename can claim the destination names.
    pub(super) fn trash_item_icon_files(&self, program: &str, name: &str) -> FsWarn {
        let dir = self.icons_dir(program);
        let trash = self.screen_cap_trash_dir(program);
        let mut warnings = Vec::new();
        let trash_ok = match std::fs::create_dir_all(&trash) {
            Ok(()) => true,
            Err(e) => {
                push_fs_err(&mut warnings, "could not create icon trash dir", e);
                false
            }
        };
        visit_item_icon_files(&dir, name, |path, file_name| {
            if trash_ok {
                let dest = unique_dest(&trash, file_name);
                if std::fs::rename(&path, &dest).is_ok() {
                    return;
                }
            }
            if let Err(e) = std::fs::remove_file(&path) {
                push_fs_err(&mut warnings, "could not clear item icon", e);
            }
        });
        crate::invalidate_icon_fs_cache_under(&dir);
        take_fs_warning(warnings)
    }

    /// Remove every point in `program` (all resolution buckets).
    /// Empty the recording program ([`TEMPORARY_PROGRAM`]) before a
    /// recording saves its points, creating it when missing. Its name is
    /// reserved, so only this creates it.
    pub fn reset_recording_program(&mut self) -> Result<()> {
        if !self.programs.contains_key(TEMPORARY_PROGRAM) {
            return self.insert_program(TEMPORARY_PROGRAM);
        }
        let p = self.program_mut(TEMPORARY_PROGRAM)?;
        for bucket in p.points.values_mut() {
            bucket.clear();
        }
        Ok(())
    }

    pub(crate) fn program_mut(&mut self, name: &str) -> Result<&mut ProgramData> {
        // Presence is checked up front so the generation is only bumped for a
        // lookup that will succeed; `get_mut` then borrows `self.programs` for
        // the returned reference, which rules out calling `&mut self` methods.
        if !self.programs.contains_key(name) {
            return Err(PersistError::EntityNotFound {
                kind: EntityKind::Program,
                name: name.to_string(),
            });
        }
        self.bump_generation();
        self.programs
            .get_mut(name)
            .ok_or_else(|| PersistError::EntityNotFound {
                kind: EntityKind::Program,
                name: name.to_string(),
            })
    }

    pub(crate) fn default_resolution_key(&self) -> String {
        let key = self.resolution_key();
        if key.is_empty() {
            "1920x1080".into()
        } else {
            key.to_string()
        }
    }

    /// Union catalogs; on name clashes, prefer `imported` (scalars and nested entities).
    pub fn merge_prefer_imported(&self, imported: &Self) -> Self {
        let mut out = Self {
            images_root: self.images_root.clone(),
            resolution_key: self.resolution_key.clone(),
            runtime_scale: self.runtime_scale,
            monitor_rects: self.monitor_rects.clone(),
            ..Default::default()
        };
        for (name, data) in &self.programs {
            out.programs.insert(name.clone(), data.clone());
        }
        for (name, imported_data) in &imported.programs {
            match out.programs.get_mut(name) {
                Some(live) => merge_program_data_prefer_imported(live, imported_data),
                None => {
                    out.programs.insert(name.clone(), imported_data.clone());
                }
            }
        }
        out.bump_generation();
        out
    }
}

fn visit_item_icon_files(dir: &Path, item: &str, mut visit: impl FnMut(PathBuf, &str)) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let prefix = format!("{item}{PROGRAM_DELIMITER}");
    let legacy = format!("{item}.png");
    for entry in rd.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name == legacy || (name.starts_with(&prefix) && name.ends_with(".png")) {
            visit(entry.path(), name);
        }
    }
}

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
    let mut n = 2u32;
    loop {
        let candidate = dir.join(format!("{stem}_{n}.{ext}"));
        if !candidate.exists() {
            return candidate;
        }
        if n == u32::MAX {
            return candidate;
        }
        n += 1;
    }
}

fn merge_map_prefer_imported<V: Clone>(
    live: &mut BTreeMap<String, V>,
    imported: &BTreeMap<String, V>,
) {
    for (k, v) in imported {
        live.insert(k.clone(), v.clone());
    }
}

fn merge_nested_maps_prefer_imported<V: Clone>(
    live: &mut BTreeMap<String, BTreeMap<String, V>>,
    imported: &BTreeMap<String, BTreeMap<String, V>>,
) {
    for (outer_key, imported_inner) in imported {
        let entry = live.entry(outer_key.clone()).or_default();
        merge_map_prefer_imported(entry, imported_inner);
    }
}

fn merge_program_data_prefer_imported(live: &mut ProgramData, imported: &ProgramData) {
    live.process_path = imported.process_path.clone();
    live.window_title = imported.window_title.clone();
    live.tags = imported.tags.clone();
    super::name_tag::strip(&mut live.tags, &live.name);
    merge_nested_maps_prefer_imported(&mut live.points, &imported.points);
    merge_nested_maps_prefer_imported(&mut live.search_areas, &imported.search_areas);
    merge_map_prefer_imported(&mut live.coord_scales, &imported.coord_scales);
    merge_map_prefer_imported(&mut live.items, &imported.items);
    merge_map_prefer_imported(&mut live.masks, &imported.masks);
    merge_map_prefer_imported(&mut live.atlases, &imported.atlases);
}
