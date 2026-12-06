//! Sqyre brand color theme + egui `Visuals` (sqyre-lite).
//!
//! Sqyre color tokens (gold `#dc9d2e` accent + semantic colors) copied into
//! sqyre-lite (standalone); `sqyre_dark_visuals` builds Sqyre dark + accent
//! borders. All numeric values are named consts (no magic numbers).

pub mod brand;

use eframe::egui::{self, Color32, Stroke};
use std::sync::atomic::{AtomicU32, Ordering};

/// Whether egui paints a button frame/background. `false` = no button
/// background app-wide; constructors also pass `.frame(false)` explicitly.
pub const BUTTON_FRAME: bool = false;

/// Sqyre brand theme: dark visuals + Sqyre accent borders/accents.
/// Sqyre color tokens live in sqyre-lite (copied; no external theme crate).
pub fn sqyre_dark_visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    let accent = accent();
    let accent_with_alpha = |a: u8| rgba([accent.r(), accent.g(), accent.b(), a]);

    visuals.hyperlink_color = accent;
    visuals.error_fg_color = error_fg();
    visuals.warn_fg_color = warn_fg();
    visuals.selection.bg_fill = accent_dim();
    visuals.selection.stroke = egui::Stroke::new(SELECTION_STROKE_W, SELECTION_FG);

    // Separators + panel split lines (structural stroke, not dim inner cards).
    visuals.widgets.noninteractive.bg_stroke = panel_split_stroke();

    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(BORDER_W, accent);
    visuals.widgets.hovered.weak_bg_fill = chip_fill();
    visuals.widgets.hovered.bg_fill = accent_with_alpha(HOVER_FILL_ALPHA);

    visuals.widgets.active.bg_stroke = egui::Stroke::new(BORDER_W, accent);
    visuals.widgets.active.weak_bg_fill = accent_with_alpha(ACTIVE_FILL_ALPHA);

    visuals.widgets.open.bg_stroke =
        egui::Stroke::new(BORDER_W, accent_with_alpha(OPEN_STROKE_ALPHA));

    visuals.window_stroke = egui::Stroke::new(BORDER_W, accent);
    visuals.text_cursor.stroke = egui::Stroke::new(CURSOR_STROKE_W, accent);

    visuals.button_frame = BUTTON_FRAME;
    visuals
}

// --- Sqyre color tokens ---------------------------------------------------

/// Sqyre gold/yellow primary (`#dc9d2e`) — default accent.
pub const PRIMARY: Color32 = Color32::from_rgb(PRIMARY_R, PRIMARY_G, PRIMARY_B);
const PRIMARY_R: u8 = 0xdc;
const PRIMARY_G: u8 = 0x9d;
const PRIMARY_B: u8 = 0x2e;

/// Packed `r<<24|g<<16|b<<8|a` default accent (`PRIMARY`, opaque).
const ACCENT_DEFAULT_PACKED: u32 = 0xdc9d_2eff;
/// Opaque alpha byte.
const ALPHA_OPAQUE: u8 = 0xff;
/// Bit shift for the red channel in packed RGBA.
const SHIFT_R: u32 = 24;
/// Bit shift for the green channel in packed RGBA.
const SHIFT_G: u32 = 16;
/// Bit shift for the blue channel in packed RGBA.
const SHIFT_B: u32 = 8;

/// Packed `r<<24|g<<16|b<<8|a` of the active accent (starts as `PRIMARY`).
static ACCENT: AtomicU32 = AtomicU32::new(ACCENT_DEFAULT_PACKED);

/// Active UI accent color — `PRIMARY` until `set_accent`. Read every frame.
pub fn accent() -> Color32 {
    let p = ACCENT.load(Ordering::Relaxed);
    Color32::from_rgba_unmultiplied(
        (p >> SHIFT_R) as u8,
        (p >> SHIFT_G) as u8,
        (p >> SHIFT_B) as u8,
        p as u8,
    )
}

/// Set active accent RGB. `None` restores `PRIMARY`.
pub fn set_accent(rgb: Option<[u8; RGB_CHANNELS]>) {
    let p = match rgb {
        Some([r, g, b]) => {
            ((u32::from(r)) << SHIFT_R)
                | ((u32::from(g)) << SHIFT_G)
                | ((u32::from(b)) << SHIFT_B)
                | u32::from(ALPHA_OPAQUE)
        }
        None => ACCENT_DEFAULT_PACKED,
    };
    ACCENT.store(p, Ordering::Relaxed);
}

/// Number of RGB channels.
const RGB_CHANNELS: usize = 3;

/// Convert `[r,g,b,a]` to `Color32` (unmultiplied).
pub fn rgba(c: [u8; RGBA_CHANNELS]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[RGBA_R], c[RGBA_G], c[RGBA_B], c[RGBA_A])
}

/// Number of RGBA channels.
const RGBA_CHANNELS: usize = 4;
/// RGBA channel indices.
const RGBA_R: usize = 0;
const RGBA_G: usize = 1;
const RGBA_B: usize = 2;
const RGBA_A: usize = 3;

/// Dim accent for selection / hover (`0x40` alpha).
const ACCENT_DIM_ALPHA: u8 = 0x40;
/// Half-opacity accent stroke alpha.
const PANEL_SPLIT_ALPHA: u8 = 0x80;
/// Soft tag-chip fill alpha (~11%).
const CHIP_FILL_ALPHA: u8 = 28;

/// Dim accent (`accent` at `ACCENT_DIM_ALPHA`).
pub fn accent_dim() -> Color32 {
    let c = accent();
    rgba([c.r(), c.g(), c.b(), ACCENT_DIM_ALPHA])
}

/// Soft tag-chip fill (accent, low alpha).
pub fn chip_fill() -> Color32 {
    let c = accent();
    rgba([c.r(), c.g(), c.b(), CHIP_FILL_ALPHA])
}

/// Half-opacity accent stroke for panel separators / splits.
pub fn panel_split_stroke() -> Stroke {
    let c = accent();
    Stroke::new(BORDER_W, rgba([c.r(), c.g(), c.b(), PANEL_SPLIT_ALPHA]))
}

/// Soft error / failure text.
pub fn error_fg() -> Color32 {
    Color32::from_rgb(ERROR_R, ERROR_G, ERROR_B)
}
const ERROR_R: u8 = 220;
const ERROR_G: u8 = 80;
const ERROR_B: u8 = 80;

/// Soft warning text.
pub fn warn_fg() -> Color32 {
    Color32::from_rgb(WARN_R, WARN_G, WARN_B)
}
const WARN_R: u8 = 220;
const WARN_G: u8 = 160;
const WARN_B: u8 = 60;

/// Selected-text stroke color — light cream readable on dim gold fill.
const SELECTION_FG: egui::Color32 = egui::Color32::from_rgb(0xf5, 0xe6, 0xc0);
/// Structural border stroke width.
const BORDER_W: f32 = 1.0;
/// Text-cursor stroke width.
const CURSOR_STROKE_W: f32 = 2.0;
/// Selected-text stroke width.
const SELECTION_STROKE_W: f32 = 1.0;
/// Hovered fill alpha (Sqyre accent).
const HOVER_FILL_ALPHA: u8 = 0x35;
/// Active (pressed) fill alpha (Sqyre accent).
const ACTIVE_FILL_ALPHA: u8 = 0x50;
/// Open (dropdown) stroke alpha (Sqyre accent).
const OPEN_STROKE_ALPHA: u8 = 0x80;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqyre_dark_visuals_use_sqyre_accent_borders() {
        let v = sqyre_dark_visuals();
        let accent = accent();
        assert!(v.dark_mode);
        assert_eq!(v.hyperlink_color, accent);
        assert_eq!(v.widgets.hovered.bg_stroke.color, accent);
        assert_eq!(v.widgets.active.bg_stroke.color, accent);
        assert_eq!(v.window_stroke.color, accent);
        assert_eq!(v.text_cursor.stroke.color, accent);
        assert_eq!(v.widgets.noninteractive.bg_stroke, panel_split_stroke());
        assert_eq!(v.selection.bg_fill, accent_dim());
        assert_eq!(v.widgets.hovered.weak_bg_fill, chip_fill());
        assert!(!v.button_frame);
    }
}
