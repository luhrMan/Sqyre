//! Shared Sqyre brand and semantic color tokens.
//!
//! Single source of truth for `sqyre-app` and `sqyre-overlay`. Widgets stay in
//! the app; this crate holds colors, strokes, spacing, and minimal paint helpers
//! both surfaces need.

use egui::{self, Color32, Stroke};

/// Dense chrome gap (pill segments, chip remove inset, tree thumb gaps).
pub const SPACE_2: f32 = 2.0;
/// Compact control gap (toolbar icons, help affix, nested list rhythm).
pub const SPACE_4: f32 = 4.0;
/// Default section / separator breathing room.
pub const SPACE_8: f32 = 8.0;
/// Nest indent and CTA separation.
pub const SPACE_12: f32 = 12.0;

/// Dense control gap between [`SPACE_4`] and [`SPACE_8`] (picker grids, tip offset).
///
/// Prefer a single scale step when snapping is fine; use this only when the
/// 6px rhythm is intentional (preserves existing dense layouts).
pub const DENSE_GAP: f32 = SPACE_4 + SPACE_2;

/// Hierarchical list / tree nest indent ([`SPACE_12`]).
pub const NEST_INDENT: f32 = SPACE_12;

/// Horizontal inner pad for chip / pill / pair chrome ([`SPACE_4`]).
pub const CHIP_PAD_X: f32 = SPACE_4;
/// Vertical inner pad for chip / pill / pair chrome ([`SPACE_2`]).
pub const CHIP_PAD_Y: f32 = SPACE_2;

/// [`CHIP_PAD_X`] × [`CHIP_PAD_Y`] frame margin for chips, pills, and paired controls.
pub fn chip_inner_margin() -> egui::Margin {
    egui::Margin::symmetric(CHIP_PAD_X as i8, CHIP_PAD_Y as i8)
}

/// Selectable list / button row height (points).
///
/// Matches egui's default `Spacing::interact_size.y`. App theme locks
/// `interact_size.y` to this; overlay raster menus use it directly (no egui `Ui`).
pub const LIST_ROW_HEIGHT: f32 = 18.0;

/// Hit width for structural panel splitters (Data Editor, Settings).
///
/// Not part of the spacing scale — kept fixed so drag targets stay usable.
pub const PANEL_SPLITTER_W: f32 = 6.0;

/// Painted size of the `///` corner grip on resizable `egui::Window`s.
///
/// egui's default is 12pt — oversized for the compact dialogs here. Smaller
/// keeps the affordance readable without covering the widget behind it; the
/// grip is paint/interact only and reserves no layout space either way.
pub const WINDOW_RESIZE_CORNER_SIZE: f32 = 8.0;

/// Drag radius of the `egui::Window` resize corner (egui default 10pt → a
/// 20×20 hit rect that swallows clicks on widgets under the corner). Sized so
/// the grab zone just covers [`WINDOW_RESIZE_CORNER_SIZE`] and widgets in the
/// window's bottom-right keep their own clicks.
pub const WINDOW_RESIZE_GRAB_RADIUS: f32 = 6.0;

/// Resolved section/element gap pair for a UI density (Settings → Appearance →
/// Spacing). `sqyre_persist::UiDensity` maps onto these values; ui-theme cannot
/// see sqyre-persist, so they live here as plain `f32`s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DensityGaps {
    /// Total gap between sections: framed cards, separator margins, subsection
    /// heads. Applied via [`add_section_gap`], which counts `item_spacing`
    /// toward the total.
    pub section: f32,
    /// Total gap between element groups inside a section (field rows, buttons,
    /// items). Also the baseline widget gap via `Spacing::item_spacing`.
    pub element: f32,
}

impl DensityGaps {
    /// `UiDensity::Normal` — default before [`set_density`] runs on the context.
    pub const NORMAL: Self = Self::new(8.0, 4.0);

    pub const fn new(section: f32, element: f32) -> Self {
        Self { section, element }
    }
}

impl Default for DensityGaps {
    fn default() -> Self {
        Self::NORMAL
    }
}

fn density_id() -> egui::Id {
    egui::Id::new("sqyre_ui_density")
}

/// Store the active density gaps on this egui context.
pub fn set_density(ctx: &egui::Context, gaps: DensityGaps) {
    ctx.data_mut(|d| d.insert_temp(density_id(), gaps));
}

/// Active density gaps ([`DensityGaps::NORMAL`] before `set_density` runs).
pub fn density(ctx: &egui::Context) -> DensityGaps {
    ctx.data(|d| d.get_temp::<DensityGaps>(density_id()))
        .unwrap_or_default()
}

/// Vertical gap between sections: framed cards, section separators, subsection
/// headings, and page-level blocks.
pub fn section_gap(ui: &egui::Ui) -> f32 {
    density(ui.ctx()).section
}

/// Gap between element groups inside a section (labeled field rows, button
/// rows, list items). Also the horizontal gap between elements.
pub fn element_gap(ui: &egui::Ui) -> f32 {
    density(ui.ctx()).element
}

/// Advance the cursor so the previous and next widgets sit [`section_gap`]
/// apart. `Ui::add_space` stacks on the `item_spacing` the layout already
/// inserts between widgets, so only the difference is requested — the token is
/// the *total* gap. Elements need no helper: `item_spacing` already separates
/// widgets by [`element_gap`].
pub fn add_section_gap(ui: &mut egui::Ui) {
    pad_to_gap(ui, section_gap(ui));
}

fn pad_to_gap(ui: &mut egui::Ui, gap: f32) {
    let auto = if ui.layout().main_dir().is_horizontal() {
        ui.spacing().item_spacing.x
    } else {
        ui.spacing().item_spacing.y
    };
    ui.add_space((gap - auto).max(0.0));
}

/// Sqyre gold/yellow primary (`#dc9d2e`) — the default [`accent`].
pub const PRIMARY: Color32 = Color32::from_rgb(0xdc, 0x9d, 0x2e);

/// Packed `r<<24|g<<16|b<<8|a` of the active accent (starts as [`PRIMARY`]).
static ACCENT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0xdc9d_2eff);

/// Active UI accent color — [`PRIMARY`] until [`set_accent`] runs (Settings →
/// Appearance → Accent color). Read on every frame, so changes repaint live.
pub fn accent() -> Color32 {
    let p = ACCENT.load(std::sync::atomic::Ordering::Relaxed);
    Color32::from_rgba_unmultiplied((p >> 24) as u8, (p >> 16) as u8, (p >> 8) as u8, p as u8)
}

/// Set the active accent. `None` restores the [`PRIMARY`] gold default.
pub fn set_accent(rgb: Option<[u8; 3]>) {
    let p = match rgb {
        Some([r, g, b]) => ((r as u32) << 24) | ((g as u32) << 16) | ((b as u32) << 8) | 0xff,
        None => 0xdc9d_2eff,
    };
    ACCENT.store(p, std::sync::atomic::Ordering::Relaxed);
}

/// Start macro / add controls (`#36a258`).
pub const MACRO_START: Color32 = Color32::from_rgb(0x36, 0xa2, 0x58);

/// Stop macro / remove controls (`#e44134`).
pub const MACRO_STOP: Color32 = Color32::from_rgb(0xe4, 0x41, 0x34);

/// Convert `[r,g,b,a]` to egui [`Color32`] (unmultiplied).
pub fn rgba(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

/// Dim floating panel fill used by macro / recording overlays.
pub fn overlay_panel_fill() -> Color32 {
    rgba([20, 18, 14, 230])
}

/// Dimmed accent for selection / hover (alpha `0x40`).
pub fn accent_dim() -> Color32 {
    let c = accent();
    rgba([c.r(), c.g(), c.b(), 0x40])
}

/// Soft error / failure text (Find Pixel dropper, status banners).
///
/// App status chrome and egui `Visuals::error_fg_color` must use this — not
/// ad-hoc RGB or `Color32::RED`. MatchCheck heatmap markers are separate viz
/// tokens in `sqyre-app::theme` (`match_*_fg`).
pub fn error_fg() -> Color32 {
    Color32::from_rgb(220, 80, 80)
}

/// Soft warning text (platform/session advisories).
pub fn warn_fg() -> Color32 {
    Color32::from_rgb(220, 160, 60)
}

/// Soft success text for status banners.
pub fn ok_fg() -> Color32 {
    Color32::from_rgb(80, 160, 80)
}

/// Soft tag-chip fill (~11% opacity).
pub fn chip_fill() -> Color32 {
    let c = accent();
    rgba([c.r(), c.g(), c.b(), 28])
}

/// Subtle frame fill (~5% opacity).
pub fn frame_fill() -> Color32 {
    let c = accent();
    rgba([c.r(), c.g(), c.b(), 13])
}

/// Dim accent stroke for inner cards and previews (weaker than window chrome).
pub fn inner_stroke() -> Stroke {
    Stroke::new(1.0, accent_dim())
}

/// Half-opacity stroke for section separators and structural panel splitters
/// (egui `Panel` separator, data-editor split). Stronger than [`inner_stroke`].
pub fn panel_split_stroke() -> Stroke {
    let c = accent();
    Stroke::new(1.0, rgba([c.r(), c.g(), c.b(), 0x80]))
}

/// Accent border painted just inside the main window edge.
pub fn window_border_stroke() -> Stroke {
    Stroke::new(1.0, accent().gamma_multiply(0.5))
}

/// Corner radius of [`window_border_stroke`].
pub const WINDOW_BORDER_RADIUS: f32 = 8.0;

/// Foreground that contrasts with a pastel/solid fill (Rec.601 luminance).
pub fn contrast_fg(bg: Color32) -> Color32 {
    let lum = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if lum > 140.0 {
        Color32::from_rgb(30, 30, 30)
    } else {
        Color32::from_rgb(240, 240, 240)
    }
}

/// Place galley so its ink (mesh bounds) is centered in `rect`.
pub fn paint_galley_centered(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    galley: std::sync::Arc<egui::Galley>,
    fallback: Color32,
) {
    let pos = if galley.mesh_bounds.is_positive() {
        // Optical center: baseline metrics make the layout box look top-heavy.
        rect.center() - galley.mesh_bounds.center().to_vec2()
    } else {
        egui::Align2::CENTER_CENTER
            .anchor_size(rect.center(), galley.size())
            .min
    };
    ui.painter().galley(pos, galley, fallback);
}

/// Layout and paint a single-line glyph/text optically centered in `rect`.
pub fn paint_text_centered(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    text: impl Into<String>,
    font_id: egui::FontId,
    color: Color32,
) {
    let galley = ui.painter().layout_no_wrap(text.into(), font_id, color);
    paint_galley_centered(ui, rect, galley, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_is_sqyre_yellow() {
        assert_eq!(PRIMARY, Color32::from_rgb(220, 157, 46));
        assert_eq!(PRIMARY.to_array(), [0xdc, 0x9d, 0x2e, 0xff]);
    }

    #[test]
    fn semantic_fg_roles_are_distinct() {
        assert_ne!(error_fg(), warn_fg());
        assert_ne!(warn_fg(), ok_fg());
        assert_ne!(error_fg(), ok_fg());
    }

    #[test]
    fn brand_fills_derive_from_primary() {
        assert_eq!(accent_dim(), rgba([0xdc, 0x9d, 0x2e, 0x40]));
        assert_eq!(chip_fill(), rgba([0xdc, 0x9d, 0x2e, 28]));
        assert_eq!(frame_fill(), rgba([0xdc, 0x9d, 0x2e, 13]));
        assert_eq!(inner_stroke().color, accent_dim());
        assert_eq!(panel_split_stroke().color, rgba([0xdc, 0x9d, 0x2e, 0x80]));
        assert_ne!(panel_split_stroke().color, inner_stroke().color);
    }

    #[test]
    fn spacing_scale_is_2_4_8_12() {
        assert_eq!(SPACE_2, 2.0);
        assert_eq!(SPACE_4, 4.0);
        assert_eq!(SPACE_8, 8.0);
        assert_eq!(SPACE_12, 12.0);
    }

    #[test]
    fn spacing_role_aliases_sit_on_the_scale() {
        assert_eq!(DENSE_GAP, SPACE_4 + SPACE_2);
        assert_eq!(NEST_INDENT, SPACE_12);
        assert_eq!(CHIP_PAD_X, SPACE_4);
        assert_eq!(CHIP_PAD_Y, SPACE_2);
        assert_eq!(
            chip_inner_margin(),
            egui::Margin::symmetric(SPACE_4 as i8, SPACE_2 as i8)
        );
    }

    #[test]
    fn list_row_height_matches_egui_interact_default() {
        // egui 0.36 Spacing::default().interact_size.y
        assert_eq!(LIST_ROW_HEIGHT, 18.0);
    }

    #[test]
    fn panel_splitter_width_is_fixed() {
        assert_eq!(PANEL_SPLITTER_W, 6.0);
    }

    #[test]
    fn window_resize_grip_is_compact_and_covers_the_glyph() {
        assert_eq!(WINDOW_RESIZE_CORNER_SIZE, 8.0);
        assert_eq!(WINDOW_RESIZE_GRAB_RADIUS, 6.0);
        // The grab zone (diameter) must still cover the painted glyph.
        const {
            assert!(WINDOW_RESIZE_GRAB_RADIUS * 2.0 >= WINDOW_RESIZE_CORNER_SIZE);
        }
    }

    #[test]
    fn density_defaults_to_normal_and_round_trips() {
        let ctx = egui::Context::default();
        assert_eq!(density(&ctx), DensityGaps::NORMAL);
        let spaced = DensityGaps::new(12.0, 8.0);
        set_density(&ctx, spaced);
        assert_eq!(density(&ctx), spaced);
    }
}
