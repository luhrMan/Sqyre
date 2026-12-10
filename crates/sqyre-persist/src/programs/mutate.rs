//! Program catalog mutations (YAML encode, disk side effects).

use super::{encode_program, ProgramCatalog, ProgramData};
use crate::error::{PersistError, Result};
use crate::fs_name::is_safe_fs_entity_name;
use serde_yaml::{Mapping, Value};
use sqyre_domain::{EntityKind, TEMPORARY_PROGRAM};
use std::collections::BTreeMap;

/// Successful map mutation; `Some` means an expected `images/` side effect failed
/// (best-effort — memory still updated).
pub type FsWarn = Option<String>;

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
        self.rename_program_record(old, new)?;
        if old == new {
            return Ok(None);
        }
        Ok(self.rename_program_files(old, new))
    }

    /// [`Self::rename_program`] without its files.
    pub(crate) fn rename_program_record(&mut self, old: &str, new: &str) -> Result<()> {
        sqyre_validate::validate_name(EntityKind::Program, new)?;
        if old == new {
            return Ok(());
        }
        super::entity::check_not_fixed(EntityKind::Program, old)?;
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
        self.bump_generation();
        Ok(())
    }

    pub fn delete_program(&mut self, name: &str) -> Result<FsWarn> {
        self.delete_program_record(name)?;
        Ok(self.delete_program_files(name))
    }

    /// [`Self::delete_program`] without its files.
    pub(crate) fn delete_program_record(&mut self, name: &str) -> Result<()> {
        super::entity::check_not_fixed(EntityKind::Program, name)?;
        if self.programs.remove(name).is_none() {
            return Err(PersistError::EntityNotFound {
                kind: EntityKind::Program,
                name: name.to_string(),
            });
        }
        self.bump_generation();
        Ok(())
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
