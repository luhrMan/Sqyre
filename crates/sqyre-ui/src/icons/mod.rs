//! Icons: the canonical Phosphor glyph per entity kind (this module), action
//! icons, the texture cache, item variants, overlay button glyphs, and test
//! placeholders.
//!
//! Entity kind glyphs below are one icon per entity kind, app-wide.
//!
//! Field labels, picker buttons, Data Editor tab combo choices, and list rows
//! must all use these consts so the same model reads as the same icon everywhere.

pub(crate) mod action;
pub mod cache;
pub(crate) mod demo;
pub mod overlay;
pub(crate) mod variants;

use egui_phosphor::regular;

/// Catalog program (and the default stand-in for a bound app).
pub(crate) const PROGRAM: &str = regular::APP_WINDOW;
/// Running OS window (window picker, Focus Window target).
pub(crate) const WINDOW: &str = regular::APP_WINDOW;
/// Catalog item (image-search target).
pub(crate) const ITEM: &str = regular::IMAGE;
/// Image mask (shape or PNG that excludes part of a search area).
pub(crate) const MASK: &str = regular::SELECTION_INVERSE;
/// Catalog point (monitor + X/Y).
pub const POINT: &str = regular::MAP_PIN;
/// Catalog search area (monitor + LTRB rect).
pub(crate) const SEARCH_AREA: &str = regular::SELECTION;
/// Collection (rows × cols grid over a search area).
pub(crate) const COLLECTION: &str = regular::GRID_FOUR;
/// Atlas (ordered set of collections for navigation) — the world the
/// collections map out.
pub(crate) const ATLAS: &str = regular::GLOBE;
/// Floating overlay button.
pub(crate) const OVERLAY: &str = regular::CURSOR_CLICK;
/// Macro (run-macro target, macro pickers).
pub(crate) const MACRO: &str = regular::MAGIC_WAND;
/// An item's icon variant (one of its images).
pub(crate) const VARIANT: &str = regular::IMAGES;
/// The glyph for an entity kind.
pub(crate) fn entity_kind(kind: impl Into<sqyre_domain::EntityKind>) -> &'static str {
    use sqyre_domain::{EntityKind, ProgramEntityKind as K};
    match kind.into() {
        EntityKind::Macro => MACRO,
        EntityKind::Program => PROGRAM,
        EntityKind::Of(K::Item) => ITEM,
        EntityKind::Of(K::Point) => POINT,
        EntityKind::Of(K::SearchArea) => SEARCH_AREA,
        EntityKind::Of(K::Mask) => MASK,
        EntityKind::Of(K::Atlas) => ATLAS,
        EntityKind::Of(K::OverlayButton) => OVERLAY,
        EntityKind::Variant => VARIANT,
    }
}

/// Browse affordance when a field has **no** kind glyph (Settings Choose, …).
/// Catalog ref rows use the kind glyph itself via `entity_pick_button` — do not
/// twin [`POINT`] / [`SEARCH_AREA`] / … with this trailing icon.
pub const PICK: &str = regular::LIST_MAGNIFYING_GLASS;
