//! Shared Sqyre brand and semantic color tokens.
//!
//! Single source of truth for `sqyre-app` and `sqyre-overlay`. Widgets stay in
//! the app; this crate holds colors, strokes, and minimal paint helpers both
//! surfaces need.
//!
//! Spacing is intentionally left to egui defaults; re-introduce spacing per
//! role explicitly where needed (see `docs/examples/ui/spacing-roles.md`).

pub mod brand_s;
mod tokens;
mod visuals;

pub use tokens::*;
pub use visuals::*;

use egui::{self, Color32, Stroke};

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
}
