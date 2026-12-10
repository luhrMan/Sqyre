//! Sqyre design system for egui: the [`Tokens`] palette, radius and stroke
//! scales, the dark [`Visuals`](egui::Visuals) mapping, and small paint helpers.
//!
//! Token names match the published Sqyre design system (`tokens.json`). Colors
//! derive from the active accent (Settings → Appearance → Accent color), so
//! read [`tokens`] each frame instead of caching it.
//!
//! Spacing is intentionally left to egui defaults; re-introduce spacing per
//! role explicitly where needed (see `docs/examples/ui/spacing-roles.md`).

mod action_colors;
pub mod brand_s;
mod fonts;
mod tokens;
mod visuals;

pub(crate) use action_colors::{action_color, category_color, set_action_colors, warning_color};
pub use fonts::*;
pub use tokens::*;
pub use visuals::*;

use egui::{self, Color32};

/// Sqyre gold (`#dc9d2e`): the brand color and the default accent.
pub(crate) const BRAND_GOLD: Color32 = Color32::from_rgb(0xdc, 0x9d, 0x2e);

/// `c` packed as `r<<24|g<<16|b<<8|a`.
const fn pack(c: Color32) -> u32 {
    u32::from_be_bytes(c.to_array())
}

/// Packed ([`pack`]) active accent; starts as [`BRAND_GOLD`].
static ACCENT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(pack(BRAND_GOLD));

fn live_accent() -> Color32 {
    let p = ACCENT.load(std::sync::atomic::Ordering::Relaxed);
    Color32::from_rgba_unmultiplied((p >> 24) as u8, (p >> 16) as u8, (p >> 8) as u8, p as u8)
}

/// Set the active accent. `None` restores the [`BRAND_GOLD`] default.
pub(crate) fn set_accent(rgb: Option<[u8; 3]>) {
    let p = match rgb {
        Some([r, g, b]) => ((r as u32) << 24) | ((g as u32) << 16) | ((b as u32) << 8) | 0xff,
        None => pack(BRAND_GOLD),
    };
    ACCENT.store(p, std::sync::atomic::Ordering::Relaxed);
}

/// Convert `[r,g,b,a]` to egui [`Color32`] (unmultiplied).
pub fn rgba(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

/// Foreground that contrasts with a pastel/solid fill (Rec.601 luminance).
pub(crate) fn contrast_fg(bg: Color32) -> Color32 {
    let lum = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if lum > 140.0 {
        TEXT_ON_LIGHT
    } else {
        TEXT_STRONG
    }
}

/// Place galley so its ink (mesh bounds) is centered in `rect`.
pub(crate) fn paint_galley_centered(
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
pub(crate) fn paint_text_centered(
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
    fn brand_gold_is_sqyre_yellow() {
        assert_eq!(BRAND_GOLD.to_array(), [0xdc, 0x9d, 0x2e, 0xff]);
    }

    #[test]
    fn set_accent_none_restores_brand_gold() {
        set_accent(None);
        assert_eq!(tokens().accent, BRAND_GOLD);
    }

    #[test]
    fn contrast_fg_switches_at_luminance_140() {
        assert_eq!(contrast_fg(Color32::from_gray(200)), tokens().text_on_light);
        assert_eq!(contrast_fg(Color32::from_gray(20)), tokens().text_strong);
    }
}
