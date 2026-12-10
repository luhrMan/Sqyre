//! Read-only view of [`ProgramCatalog`] for UI / paint / resolve paths.
//!
//! Does not expose mutate APIs (`upsert_*`, `delete_*`, `programs_mut`, …) or
//! side-effecting helpers like `clear_process_icon`.

use super::{ProgramCatalog, ProgramData};
use sqyre_domain::{CoordinateRef, Macro};
use sqyre_ports::DesktopRect;
use sqyre_ports::{CollectionArea, ItemMeta, PortError};
use std::path::PathBuf;

/// Immutable borrow of a [`ProgramCatalog`] with only read/resolve methods.
#[derive(Clone, Copy, Debug)]
pub struct CatalogView<'a>(pub &'a ProgramCatalog);

impl<'a> CatalogView<'a> {
    #[inline]
    pub fn new(catalog: &'a ProgramCatalog) -> Self {
        Self(catalog)
    }

    #[inline]
    pub fn inner(self) -> &'a ProgramCatalog {
        self.0
    }

    pub fn get(self, name: &str) -> Option<&'a ProgramData> {
        self.0.get(name)
    }

    /// Every program's overlay buttons ([`ProgramCatalog::overlay_buttons`]).
    pub fn overlay_buttons(self) -> impl Iterator<Item = &'a crate::OverlayButtonConfig> {
        self.0.overlay_buttons()
    }

    pub fn program_names(self) -> impl Iterator<Item = &'a String> {
        self.0.program_names()
    }

    pub fn program_macro_tags(self, program: &str) -> Vec<String> {
        self.0.program_macro_tags(program)
    }

    pub fn generation(self) -> u64 {
        self.0.generation()
    }

    pub fn resolution_key(self) -> &'a str {
        self.0.resolution_key()
    }

    pub fn runtime_scale(self) -> f32 {
        self.0.runtime_scale()
    }

    pub fn monitor_rects(self) -> &'a [DesktopRect] {
        self.0.monitor_rects()
    }

    /// See [`ProgramCatalog::entity_image`].
    pub fn entity_image(self, target: &sqyre_domain::EntityTarget) -> PathBuf {
        self.0.entity_image(target)
    }

    pub fn icons_dir(self, program: &str) -> PathBuf {
        self.0.icons_dir(program)
    }

    pub fn process_icons_dir(self) -> PathBuf {
        self.0.process_icons_dir()
    }

    pub fn process_icon_path(self, program: &str) -> PathBuf {
        self.0.process_icon_path(program)
    }

    pub fn masks_dir(self, program: &str) -> PathBuf {
        self.0.masks_dir(program)
    }

    pub fn search_areas_dir(self, program: &str) -> PathBuf {
        self.0.search_areas_dir(program)
    }

    pub fn search_area_image_path(self, program: &str, name: &str) -> PathBuf {
        self.0.search_area_image_path(program, name)
    }

    pub fn mask_image_path(self, program: &str, mask: &str) -> PathBuf {
        self.0.mask_image_path(program, mask)
    }

    pub fn lookup<T: super::CoordEntity>(
        self,
        r: &CoordinateRef,
        resolution_key: &str,
    ) -> Result<&'a T, PortError> {
        self.0.lookup(r, resolution_key)
    }

    pub fn entity<T: super::ProgramEntity>(
        self,
        program: &str,
        res: &str,
        name: &str,
    ) -> Result<&'a T, PortError> {
        self.0.entity(program, res, name)
    }

    pub fn resolve_overlay_xy(self, point: &str, fallback: (f32, f32)) -> (f32, f32) {
        self.0.resolve_overlay_xy(point, fallback)
    }

    pub fn resolve_point(self, r: &CoordinateRef, macro_: &Macro) -> Result<(i32, i32), PortError> {
        self.0.resolve_point(r, macro_)
    }

    pub fn resolve_search_area(
        self,
        r: &CoordinateRef,
        macro_: &Macro,
    ) -> Result<(i32, i32, i32, i32), PortError> {
        self.0.resolve_search_area(r, macro_)
    }

    pub fn resolve_collection_area(
        self,
        r: &CoordinateRef,
        macro_: &Macro,
    ) -> Result<CollectionArea, PortError> {
        self.0.resolve_collection_area(r, macro_)
    }

    pub fn variant_paths(self, target: &str) -> Vec<PathBuf> {
        self.0.variant_paths(target)
    }

    pub fn mask_path(self, target: &str) -> Option<PathBuf> {
        self.0.mask_path(target)
    }

    pub fn item_meta(self, target: &str) -> Option<ItemMeta> {
        self.0.item_meta(target)
    }
}

impl<'a> From<&'a ProgramCatalog> for CatalogView<'a> {
    fn from(catalog: &'a ProgramCatalog) -> Self {
        Self::new(catalog)
    }
}
