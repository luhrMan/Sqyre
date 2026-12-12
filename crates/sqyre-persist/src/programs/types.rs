//! Program catalog entity types.

use sqyre_domain::{AtlasMemberId, MaskShape, ScalarValue};
use sqyre_ports::DesktopRect;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub struct ProgramPoint {
    pub name: String,
    /// 1-based logical monitor slot; coords are relative to that monitor's origin.
    pub monitor: u32,
    pub x: ScalarValue,
    pub y: ScalarValue,
}

impl Default for ProgramPoint {
    fn default() -> Self {
        Self {
            name: String::new(),
            monitor: 1,
            x: ScalarValue::Int(0),
            y: ScalarValue::Int(0),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProgramSearchArea {
    pub name: String,
    /// 1-based logical monitor slot; corners are relative to that monitor's origin.
    pub monitor: u32,
    pub left_x: ScalarValue,
    pub top_y: ScalarValue,
    pub right_x: ScalarValue,
    pub bottom_y: ScalarValue,
    /// Grid rows. At least 1. A 1×1 area is a single cell.
    pub rows: i32,
    /// Grid columns. At least 1.
    pub cols: i32,
}

impl Default for ProgramSearchArea {
    fn default() -> Self {
        Self {
            name: String::new(),
            monitor: 1,
            left_x: ScalarValue::Int(0),
            top_y: ScalarValue::Int(0),
            right_x: ScalarValue::Int(100),
            bottom_y: ScalarValue::Int(100),
            rows: 1,
            cols: 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProgramItem {
    pub name: String,
    pub mask: String,
    pub stack_max: i32,
    pub grid_cols: i32,
    pub grid_rows: i32,
    pub tags: Vec<String>,
}

impl Default for ProgramItem {
    fn default() -> Self {
        Self {
            name: String::new(),
            mask: String::new(),
            stack_max: 0,
            grid_cols: 1,
            grid_rows: 1,
            tags: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProgramMask {
    pub name: String,
    /// Rectangle or circle overlay geometry.
    pub shape: MaskShape,
    /// Percent of template width (literal or `{var}` expression).
    pub center_x: String,
    pub center_y: String,
    pub base: String,
    pub height: String,
    pub radius: String,
    pub inverse: bool,
}

impl Default for ProgramMask {
    fn default() -> Self {
        Self {
            name: String::new(),
            shape: MaskShape::Rectangle,
            center_x: "50".into(),
            center_y: "50".into(),
            base: String::new(),
            height: String::new(),
            radius: String::new(),
            inverse: false,
        }
    }
}

impl ProgramMask {
    /// The geometry key `key` (`base`, `height`, `radius`) is one this
    /// mask's shape does not use: it is unread, unchecked and hidden, and
    /// kept as written.
    pub fn ignores(&self, key: &str) -> bool {
        match self.shape {
            MaskShape::Rectangle => key == "radius",
            MaskShape::Circle => matches!(key, "base" | "height"),
        }
    }
}

/// Named group of search areas and points navigated together by Navigate Select.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProgramAtlas {
    pub name: String,
    /// Members in walk order. A point and a search area may share a name.
    pub members: Vec<AtlasMemberId>,
    /// Members of `members` that stay in the atlas but are skipped by Navigate Select.
    pub disabled: Vec<AtlasMemberId>,
}

impl ProgramAtlas {
    /// Members Navigate Select will walk. Disabled ids stay on `members`.
    pub fn enabled_members(&self) -> Vec<AtlasMemberId> {
        self.members
            .iter()
            .filter(|id| !self.disabled.iter().any(|disabled| disabled == *id))
            .cloned()
            .collect()
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProgramData {
    pub name: String,
    /// Absolute executable path of the bound OS process (from a running-window pick).
    /// Empty = no binding; overlay falls back to fuzzy name match.
    pub process_path: String,
    /// Window title captured with the process pick.
    /// With `process_path`, overlay + Focus Window require both (disambiguates shared exes).
    pub window_title: String,
    /// Extra macro tags auto-selected for hotkeys when this program owns focus
    /// (same string space as [`sqyre_domain::Macro::tags`]).
    ///
    /// The program name is always included as well and is not stored here.
    /// See [`ProgramCatalog::program_macro_tags`].
    pub tags: Vec<String>,
    /// resolution key → points
    pub points: BTreeMap<String, BTreeMap<String, ProgramPoint>>,
    pub search_areas: BTreeMap<String, BTreeMap<String, ProgramSearchArea>>,
    /// resolution key → DPI scale (`dpi/96`) stamped when the bucket was first written.
    pub coord_scales: BTreeMap<String, f32>,
    pub items: BTreeMap<String, ProgramItem>,
    pub masks: BTreeMap<String, ProgramMask>,
    pub atlases: BTreeMap<String, ProgramAtlas>,
    /// Overlay buttons keyed by the macro each starts.
    pub overlay_buttons: BTreeMap<String, crate::settings::OverlayButtonConfig>,
}

pub(super) fn bucket_or_first<'a, T>(buckets: &'a BTreeMap<String, T>, res: &str) -> Option<&'a T> {
    buckets.get(res).or_else(|| buckets.values().next())
}

#[derive(Debug, Clone)]
pub struct ProgramCatalog {
    pub(super) programs: BTreeMap<String, ProgramData>,
    /// Program entries that do not parse, by name; never also in `programs`.
    pub(super) broken: BTreeMap<String, crate::BrokenEntry>,
    /// Override for tests; empty → `images_path()`.
    pub(super) images_root: Option<PathBuf>,
    /// Main monitor resolution key. Empty → first key found.
    pub(super) resolution_key: String,
    /// Live primary-monitor DPI scale (`dpi/96`). Used when remapping stored coords.
    pub(super) runtime_scale: f32,
    /// Live monitor layout for resolving slot-relative coords to absolute desktop pixels.
    /// Empty → treat as a single `(0,0,1920,1080)` slot for headless / unset layouts.
    pub(super) monitor_rects: Vec<DesktopRect>,
    /// Bumped on structural mutations; UI caches key off this.
    pub(super) generation: u64,
}

impl Default for ProgramCatalog {
    fn default() -> Self {
        Self {
            programs: BTreeMap::new(),
            broken: BTreeMap::new(),
            images_root: None,
            resolution_key: String::new(),
            runtime_scale: 1.0,
            monitor_rects: Vec::new(),
            generation: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(name: &str) -> ProgramPoint {
        ProgramPoint {
            name: name.into(),
            ..ProgramPoint::default()
        }
    }

    #[test]
    fn points_for_prefers_the_bucket_then_falls_back_to_the_first() {
        let mut p = ProgramData::default();
        assert!(p.listed::<ProgramPoint>("1920x1080").is_none());
        for (res, name) in [("1280x720", "small"), ("2560x1440", "large")] {
            p.points
                .entry(res.into())
                .or_default()
                .insert(name.into(), point(name));
        }
        assert!(p
            .listed::<ProgramPoint>("2560x1440")
            .unwrap()
            .contains_key("large"));
        assert!(p
            .listed::<ProgramPoint>("1920x1080")
            .unwrap()
            .contains_key("small"));
        assert!(p.listed::<ProgramSearchArea>("2560x1440").is_none());
    }
}
