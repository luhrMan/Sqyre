//! The named entities a program holds (items, points, search areas, masks,
//! atlases) and the catalog operations they share: upsert, rename, delete.
//!
//! Rename and delete take a [`ProgramEntityKind`] so callers that only know which
//! tab or list they are on can dispatch without naming the entity type; the
//! kind-specific file follow-ups (image files) run after the map change and
//! report failures as an [`FsWarn`]. References inside the catalog (atlas
//! members, item masks) follow through [`RefHolder::follow`].

use super::mutate::FsWarn;
use super::util::ensure_resolution;
use super::{
    ProgramAtlas, ProgramCatalog, ProgramData, ProgramItem, ProgramMask, ProgramPoint,
    ProgramSearchArea,
};
use crate::error::{PersistError, Result};
use crate::fs_name::is_safe_fs_entity_name;
use crate::settings::OverlayButtonConfig;
use sqyre_domain::RefHolder;
use sqyre_domain::{CoordKind, EntityChange, EntityTarget, ProgramEntityKind, RefEdit};
use std::collections::BTreeMap;

/// A named entity stored in a [`ProgramData`] map keyed by its name.
pub trait ProgramEntity: Sized + Default {
    const KIND: ProgramEntityKind;

    fn name(&self) -> &str;
    fn set_name(&mut self, name: String);
    /// This kind's map in `p`; per-resolution kinds read the `res` bucket.
    fn map<'p>(p: &'p ProgramData, res: &str) -> Option<&'p BTreeMap<String, Self>>;
    /// Like [`Self::map`], creating the `res` bucket when missing.
    fn map_mut<'p>(p: &'p mut ProgramData, res: &str) -> &'p mut BTreeMap<String, Self>;
    /// What listings show: [`Self::map`], except per-resolution kinds fall
    /// back to the first stored bucket when `res` has none.
    fn listed<'p>(p: &'p ProgramData, res: &str) -> Option<&'p BTreeMap<String, Self>>;
    /// Fix up a value before it is stored.
    fn normalize(&mut self) {}
    /// Record the program the entity is stored in (overlay buttons keep it).
    fn set_program(&mut self, _program: &str) {}
    /// Check a name before storing or renaming onto it: the kind's rule.
    fn validate_name(name: &str) -> Result<()> {
        sqyre_validate::validate_name(Self::KIND.into(), name)?;
        Ok(())
    }

    /// A new entity called `name`: what the Data Editor's New creates.
    fn named(name: String) -> Self {
        let mut entity = Self::default();
        entity.set_name(name);
        entity
    }
}

/// A [`ProgramEntity`] stored per monitor resolution (points, search areas).
pub trait CoordEntity: ProgramEntity {
    /// Every resolution bucket of this kind in `p`.
    fn buckets(p: &ProgramData) -> &BTreeMap<String, BTreeMap<String, Self>>;
}

macro_rules! named_entity {
    ($T:ty, $kind:ident, $field:ident) => {
        impl ProgramEntity for $T {
            const KIND: ProgramEntityKind = ProgramEntityKind::$kind;
            fn name(&self) -> &str {
                &self.name
            }
            fn set_name(&mut self, name: String) {
                self.name = name;
            }
            fn map<'p>(p: &'p ProgramData, _res: &str) -> Option<&'p BTreeMap<String, Self>> {
                Some(&p.$field)
            }
            fn listed<'p>(p: &'p ProgramData, res: &str) -> Option<&'p BTreeMap<String, Self>> {
                Self::map(p, res)
            }
            fn map_mut<'p>(p: &'p mut ProgramData, _res: &str) -> &'p mut BTreeMap<String, Self> {
                &mut p.$field
            }
        }
    };
}

macro_rules! resolution_entity {
    ($T:ty, $kind:ident, $field:ident $(, normalize: $norm:expr)?) => {
        impl ProgramEntity for $T {
            const KIND: ProgramEntityKind = ProgramEntityKind::$kind;
            fn name(&self) -> &str {
                &self.name
            }
            fn set_name(&mut self, name: String) {
                self.name = name;
            }
            fn map<'p>(p: &'p ProgramData, res: &str) -> Option<&'p BTreeMap<String, Self>> {
                p.$field.get(res)
            }
            fn listed<'p>(p: &'p ProgramData, res: &str) -> Option<&'p BTreeMap<String, Self>> {
                super::types::bucket_or_first(&p.$field, res)
            }
            fn map_mut<'p>(p: &'p mut ProgramData, res: &str) -> &'p mut BTreeMap<String, Self> {
                p.$field.entry(res.to_string()).or_default()
            }
            $(fn normalize(&mut self) {
                ($norm)(self)
            })?
        }

        impl CoordEntity for $T {
            fn buckets(p: &ProgramData) -> &BTreeMap<String, BTreeMap<String, Self>> {
                &p.$field
            }
        }
    };
}

impl ProgramEntity for OverlayButtonConfig {
    const KIND: ProgramEntityKind = ProgramEntityKind::OverlayButton;
    /// Placed like any new button ([`OverlayButtonConfig::new`]), not at the
    /// origin `Default` leaves for fields missing from YAML.
    fn named(name: String) -> Self {
        Self::new(name, "")
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn set_name(&mut self, name: String) {
        let program = std::mem::take(&mut self.program);
        self.set_identity(&program, &name);
    }
    fn map<'p>(p: &'p ProgramData, _res: &str) -> Option<&'p BTreeMap<String, Self>> {
        Some(&p.overlay_buttons)
    }
    fn listed<'p>(p: &'p ProgramData, res: &str) -> Option<&'p BTreeMap<String, Self>> {
        Self::map(p, res)
    }
    fn map_mut<'p>(p: &'p mut ProgramData, _res: &str) -> &'p mut BTreeMap<String, Self> {
        &mut p.overlay_buttons
    }
    fn normalize(&mut self) {
        self.clamp();
        if self.is_quick_access_hub() {
            crate::settings::repair_quick_access_hub(self);
        }
    }
    fn set_program(&mut self, program: &str) {
        let name = std::mem::take(&mut self.name);
        self.set_identity(program, &name);
    }
}

named_entity!(ProgramItem, Item, items);
named_entity!(ProgramMask, Mask, masks);
named_entity!(ProgramAtlas, Atlas, atlases);
resolution_entity!(ProgramPoint, Point, points);
resolution_entity!(ProgramSearchArea, SearchArea, search_areas, normalize: |a: &mut ProgramSearchArea| {
    a.rows = a.rows.max(1);
    a.cols = a.cols.max(1);
});

/// Run `$body` with `$T` bound to the entity type of `$kind`.
macro_rules! with_entity_type {
    ($kind:expr, |$T:ident| $body:expr) => {
        match $kind {
            ProgramEntityKind::Item => {
                type $T = ProgramItem;
                $body
            }
            ProgramEntityKind::Point => {
                type $T = ProgramPoint;
                $body
            }
            ProgramEntityKind::SearchArea => {
                type $T = ProgramSearchArea;
                $body
            }
            ProgramEntityKind::Mask => {
                type $T = ProgramMask;
                $body
            }
            ProgramEntityKind::Atlas => {
                type $T = ProgramAtlas;
                $body
            }
            ProgramEntityKind::OverlayButton => {
                type $T = OverlayButtonConfig;
                $body
            }
        }
    };
}

impl ProgramData {
    /// This program's `T` entities as listings show them ([`ProgramEntity::listed`]).
    pub fn listed<T: ProgramEntity>(&self, res: &str) -> Option<&BTreeMap<String, T>> {
        T::listed(self, res)
    }

    /// This program's `kind` entities as `(key, name)` in key order, from
    /// [`ProgramEntity::listed`].
    pub fn entity_names(&self, kind: ProgramEntityKind, res: &str) -> Vec<(&str, &str)> {
        with_entity_type!(kind, |T| T::listed(self, res)
            .into_iter()
            .flatten()
            .map(|(key, e)| (key.as_str(), e.name()))
            .collect())
    }
}

impl ProgramAtlas {
    /// Member `old` of `kind` becomes `new`; `true` when it was a member.
    /// When `new` is already a member (it took over a replaced entity's
    /// name), the renamed one folds into it.
    fn rename_member(&mut self, kind: CoordKind, old: &str, new: &str) -> bool {
        let mut renamed = false;
        for list in [&mut self.members, &mut self.disabled] {
            let had_new = list.iter().any(|m| m.kind == kind && m.name == new);
            let before = list.len();
            if had_new {
                list.retain(|m| !(m.kind == kind && m.name == old));
            } else {
                for m in list.iter_mut().filter(|m| m.kind == kind && m.name == old) {
                    m.name = new.to_string();
                }
            }
            renamed |= list.len() != before
                || (!had_new && list.iter().any(|m| m.kind == kind && m.name == new));
        }
        renamed
    }

    /// Drop member `name` of `kind`; `true` when it was a member.
    fn drop_member(&mut self, kind: CoordKind, name: &str) -> bool {
        let before = self.members.len() + self.disabled.len();
        let keep = |m: &sqyre_domain::AtlasMemberId| !(m.kind == kind && m.name == name);
        self.members.retain(keep);
        self.disabled.retain(keep);
        self.members.len() + self.disabled.len() != before
    }
}

impl ProgramData {
    /// Point what in this program refers to its `kind` entity `old` at `new`:
    /// atlas members and item masks.
    fn rename_refs_to(&mut self, kind: ProgramEntityKind, old: &str, new: &str) -> Vec<RefEdit> {
        let mut edits = Vec::new();
        if let Some(member) = kind.spec().coord_kind {
            for atlas in self.atlases.values_mut() {
                if atlas.rename_member(member, old, new) {
                    edits.push(RefEdit {
                        holder: format!("atlas “{}” in {}", atlas.name, self.name),
                        site: format!("member {} “{old}”", kind.spec().noun),
                    });
                }
            }
        }
        if kind == ProgramEntityKind::Mask {
            for item in self.items.values_mut().filter(|i| i.mask == old) {
                item.mask = new.to_string();
                edits.push(RefEdit {
                    holder: format!("item “{}” in {}", item.name, self.name),
                    site: "mask".into(),
                });
            }
        }
        edits
    }

    /// Clear what in this program refers to its `kind` entity `name`, which is
    /// being deleted: atlas members and item masks.
    fn drop_refs_to(&mut self, kind: ProgramEntityKind, name: &str) -> Vec<RefEdit> {
        let mut edits = Vec::new();
        if let Some(member) = kind.spec().coord_kind {
            for atlas in self.atlases.values_mut() {
                if atlas.drop_member(member, name) {
                    edits.push(RefEdit {
                        holder: format!("atlas “{}” in {}", atlas.name, self.name),
                        site: format!("member {} “{name}”", kind.spec().noun),
                    });
                }
            }
        }
        if kind == ProgramEntityKind::Mask {
            for item in self.items.values_mut().filter(|i| i.mask == name) {
                item.mask.clear();
                edits.push(RefEdit {
                    holder: format!("item “{}” in {}", item.name, self.name),
                    site: "mask".into(),
                });
            }
        }
        edits
    }
}

impl ProgramCatalog {
    /// Store a new `T` in `program`, built by `build` from `preferred` (or
    /// "New <Kind>" when blank) made unique with a counter. Returns its name.
    pub fn create_entity<T: ProgramEntity>(
        &mut self,
        program: &str,
        preferred: &str,
        build: impl FnOnce(String) -> T,
    ) -> Result<String> {
        let base = match preferred.trim() {
            "" => format!("New {}", T::KIND.spec().title),
            name => name.to_string(),
        };
        let name = sqyre_validate::unique_name(&base, |n| self.has_entity(T::KIND, program, n));
        self.upsert_entity(program, build(name.clone()))?;
        Ok(name)
    }

    /// Insert or replace `entity` under its name in `program`.
    pub fn upsert_entity<T: ProgramEntity>(&mut self, program: &str, mut entity: T) -> Result<()> {
        T::validate_name(entity.name().trim())?;
        entity.set_program(program);
        entity.normalize();
        let key = entity.name().to_string();
        self.entity_map_mut::<T>(program)?.insert(key, entity);
        Ok(())
    }

    /// `program`'s `T` called `name`, from the listing for `res`
    /// ([`ProgramEntity::listed`]).
    pub fn entity<T: ProgramEntity>(
        &self,
        program: &str,
        res: &str,
        name: &str,
    ) -> std::result::Result<&T, sqyre_ports::PortError> {
        let p = self.programs.get(program).ok_or_else(|| {
            sqyre_ports::PortError::not_found(format!("program {program:?} not found"))
        })?;
        T::listed(p, res).and_then(|m| m.get(name)).ok_or_else(|| {
            sqyre_ports::PortError::not_found(format!(
                "{} {name:?} not in {program}",
                T::KIND.spec().noun
            ))
        })
    }

    /// Whether `program` holds a `kind` entity called `name` (in the current
    /// resolution bucket for per-resolution kinds).
    pub fn has_entity(&self, kind: ProgramEntityKind, program: &str, name: &str) -> bool {
        let res = self.default_resolution_key();
        let Some(p) = self.get(program) else {
            return false;
        };
        with_entity_type!(kind, |T| T::map(p, &res)
            .is_some_and(|m| m.contains_key(name)))
    }

    /// Rename a `kind` entity and its image files under `images/`; what
    /// refers to it follows through [`RefHolder::follow`].
    pub fn rename_entity(
        &mut self,
        kind: ProgramEntityKind,
        program: &str,
        old: &str,
        new: &str,
    ) -> Result<FsWarn> {
        let new = new.trim();
        with_entity_type!(kind, |T| {
            T::validate_name(new)?;
            self.rename_in_map::<T>(program, old, new)
        })?;
        if old == new {
            return Ok(None);
        }
        if !(is_safe_fs_entity_name(program) && is_safe_fs_entity_name(old)) {
            return Ok(None);
        }
        Ok(match kind {
            ProgramEntityKind::Item => self.rename_item_icon_files(program, old, new),
            ProgramEntityKind::SearchArea => move_image_file(
                &self.search_area_image_path(program, old),
                &self.search_area_image_path(program, new),
                "search area",
            ),
            ProgramEntityKind::Mask => move_image_file(
                &self.mask_image_path(program, old),
                &self.mask_image_path(program, new),
                "mask",
            ),
            ProgramEntityKind::Point
            | ProgramEntityKind::Atlas
            | ProgramEntityKind::OverlayButton => None,
        })
    }

    /// What deleting `change`'s target clears inside the catalog (atlas
    /// members, item masks, overlay button refs), without deleting it:
    /// the same edits run on a copy.
    pub fn delete_preview(&self, change: &EntityChange) -> Vec<RefEdit> {
        self.clone().follow(change)
    }

    /// What `change` does to references inside its own program (atlas
    /// members, item masks).
    pub(super) fn follow_own_refs(&mut self, change: &EntityChange) -> Vec<RefEdit> {
        let EntityTarget::Of {
            kind,
            program,
            name,
        } = change.target()
        else {
            return Vec::new();
        };
        let Some(p) = self.programs.get_mut(program) else {
            return Vec::new();
        };
        match change {
            EntityChange::Renamed { new_name, .. } => p.rename_refs_to(*kind, name, new_name),
            EntityChange::Deleted(_) => p.drop_refs_to(*kind, name),
        }
    }

    /// Delete a `kind` entity and its image files under `images/`; what
    /// refers to it follows through [`RefHolder::follow`].
    pub fn delete_entity(
        &mut self,
        kind: ProgramEntityKind,
        program: &str,
        name: &str,
    ) -> Result<FsWarn> {
        if kind == ProgramEntityKind::OverlayButton
            && crate::settings::is_quick_access_hub(program, name)
        {
            return Err(PersistError::Fixed {
                kind: kind.into(),
                name: name.to_string(),
            });
        }
        let res = self.default_resolution_key();
        let p = self.program_mut(program)?;
        let removed = with_entity_type!(kind, |T| {
            T::map(p, &res).is_some_and(|m| m.contains_key(name))
                && T::map_mut(p, &res).remove(name).is_some()
        });
        if !removed {
            return Err(PersistError::EntityNotFound {
                kind: kind.into(),
                name: name.to_string(),
            });
        }
        if !(is_safe_fs_entity_name(program) && is_safe_fs_entity_name(name)) {
            return Ok(None);
        }
        Ok(match kind {
            ProgramEntityKind::Item => self.trash_item_icon_files(program, name),
            ProgramEntityKind::SearchArea => {
                remove_image_file(&self.search_area_image_path(program, name), "search area")
            }
            ProgramEntityKind::Mask => {
                remove_image_file(&self.mask_image_path(program, name), "mask")
            }
            ProgramEntityKind::Point
            | ProgramEntityKind::Atlas
            | ProgramEntityKind::OverlayButton => None,
        })
    }

    /// `T`'s map in `program`, creating the current resolution bucket for
    /// per-resolution kinds.
    fn entity_map_mut<T: ProgramEntity>(
        &mut self,
        program: &str,
    ) -> Result<&mut BTreeMap<String, T>> {
        let res = self.default_resolution_key();
        let scale = self.runtime_scale();
        let p = self.program_mut(program)?;
        if T::KIND.spec().per_resolution {
            ensure_resolution(p, &res, scale);
        }
        Ok(T::map_mut(p, &res))
    }

    fn rename_in_map<T: ProgramEntity>(
        &mut self,
        program: &str,
        old: &str,
        new: &str,
    ) -> Result<()> {
        let map = self.entity_map_mut::<T>(program)?;
        if old != new && map.contains_key(new) {
            return Err(PersistError::EntityExists {
                kind: T::KIND.into(),
                name: new.to_string(),
            });
        }
        let mut entity = map
            .remove(old)
            .ok_or_else(|| PersistError::EntityNotFound {
                kind: T::KIND.into(),
                name: old.to_string(),
            })?;
        entity.set_name(new.to_string());
        entity.set_program(program);
        map.insert(new.to_string(), entity);
        Ok(())
    }
}

/// Move an entity's image to its new name; a missing image is not an error.
fn move_image_file(old_path: &std::path::Path, new_path: &std::path::Path, label: &str) -> FsWarn {
    if !old_path.is_file() {
        return None;
    }
    let mut warnings = Vec::new();
    if let Some(parent) = new_path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            warnings.push(format!("could not create {label} dir: {e}"));
        }
    }
    if let Err(e) = std::fs::rename(old_path, new_path) {
        warnings.push(format!("could not rename {label} image: {e}"));
    }
    crate::invalidate_icon_fs_cache_under(old_path);
    crate::invalidate_icon_fs_cache_under(new_path);
    (!warnings.is_empty()).then(|| warnings.join("; "))
}

/// Remove an entity's image; a missing image is not an error.
fn remove_image_file(path: &std::path::Path, label: &str) -> FsWarn {
    crate::invalidate_icon_fs_cache_under(path);
    if !path.is_file() {
        return None;
    }
    std::fs::remove_file(path)
        .err()
        .map(|e| format!("could not remove {label} image: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::ScalarValue;

    #[test]
    fn a_new_overlay_button_is_placed_like_new_not_at_the_origin() {
        let named = OverlayButtonConfig::named("Farm".into());
        let new = OverlayButtonConfig::new("Farm", "");
        assert_eq!(named, new);
        assert_ne!((named.x, named.y), (0.0, 0.0));
    }

    #[test]
    fn create_entity_names_blank_new_and_counts_past_collisions() {
        let mut cat = ProgramCatalog::default();
        cat.create_program("Game").unwrap();
        let first = cat.create_entity("Game", " ", ProgramItem::named).unwrap();
        let second = cat.create_entity("Game", "", ProgramItem::named).unwrap();
        let chosen = cat
            .create_entity("Game", "Potion", ProgramItem::named)
            .unwrap();
        assert_eq!(
            (first.as_str(), second.as_str()),
            ("New Item", "New Item 2")
        );
        assert_eq!(chosen, "Potion");
        assert!(cat.has_entity(ProgramEntityKind::Item, "Game", "New Item 2"));
    }

    #[test]
    fn named_search_area_is_a_usable_unit_area() {
        let area = ProgramSearchArea::named("Bag".into());
        assert_eq!(area.name, "Bag");
        assert_eq!(area.monitor, 1);
        assert_eq!(area.right_x, ScalarValue::Int(100));
        assert_eq!(area.bottom_y, ScalarValue::Int(100));
        assert_eq!((area.rows, area.cols), (1, 1));
    }

    #[test]
    fn entity_names_fall_back_to_the_first_resolution_bucket() {
        let mut p = ProgramData::default();
        p.points
            .entry("800x600".into())
            .or_default()
            .insert("door".into(), ProgramPoint::named("Door".into()));
        p.items
            .insert("potion".into(), ProgramItem::named("Potion".into()));
        assert_eq!(
            p.entity_names(ProgramEntityKind::Point, "1920x1080"),
            vec![("door", "Door")]
        );
        assert_eq!(
            p.entity_names(ProgramEntityKind::Item, "1920x1080"),
            vec![("potion", "Potion")]
        );
        assert!(p
            .entity_names(ProgramEntityKind::Mask, "1920x1080")
            .is_empty());
    }
}
