//! Shared row / pill sizing for tree chrome, lists, and var pills.
//!
//! Kept free of `tree_chrome` / `var_pills` imports so those modules can both
//! depend on this leaf without forming a cycle.

use eframe::egui::{self, Color32};

use crate::theme::{LIST_ROW_HEIGHT, SPACE_2, SPACE_8};

/// List / chrome / process icon side — aligned with [`LIST_ROW_HEIGHT`].
pub(crate) const ICON_SIZE: f32 = LIST_ROW_HEIGHT;

/// Outer summary / var-pill corner radius (between [`SPACE_4`] and [`SPACE_8`]).
pub(crate) const PILL_OUTER_RADIUS: f32 = 5.0;
/// Nested chip radius inside an outer pill.
pub(crate) const PILL_NESTED_RADIUS: f32 = PILL_OUTER_RADIUS - 1.0;

/// Soft floor for scrollable list / body panes (points).
pub const MIN_SCROLL_BODY_H: f32 = SPACE_8 * 5.0;
/// Soft floor for editor panes that need more than a short scroll strip.
pub const MIN_EDITOR_BODY_H: f32 = SPACE_8 * 10.0;

/// Selectable list / nav / palette / chooser row height (density via `interact_size`).
///
/// Canonical source for every non-tree list row. Tree action rows use
/// [`row_height`], which grows from this base.
pub fn list_row_height(ui: &egui::Ui) -> f32 {
    ui.spacing().interact_size.y
}

/// Height left in `ui` after reserving `reserve`, floored at [`MIN_SCROLL_BODY_H`].
///
/// Panel recipe: measure footer chrome → `let body_h = remaining_height(ui, footer_h)` →
/// scroll/list body → paint footer. Prefer sequential paint over a dual-closure shell
/// when body and footer share mutable state (common for dialog drafts).
pub fn remaining_height(ui: &egui::Ui, reserve: f32) -> f32 {
    (ui.available_height() - reserve).max(MIN_SCROLL_BODY_H)
}

/// Outer display padding Y for summary pills (matches var-pill chrome).
const OUTER_MARGIN_Y: f32 = SPACE_2;
/// Nested chip padding Y inside a summary pill.
const NESTED_MARGIN_Y: f32 = 1.0;

/// Tallest summary pill (outer chrome around a nested chip) at the current Small font.
///
/// Measured from a laid-out galley, not `text_style_height`, so pixel-snapped
/// glyph bounds at fractional/HiDPI scales are included. Rounded up to a whole
/// physical pixel so it can serve as a layout band height.
pub fn summary_pill_height(ui: &egui::Ui) -> f32 {
    let font = egui::TextStyle::Small.resolve(ui.style());
    let text_h = ui
        .painter()
        .layout_no_wrap("Ag".to_owned(), font, Color32::WHITE)
        .size()
        .y;
    let h = text_h + (OUTER_MARGIN_Y + NESTED_MARGIN_Y) * 2.0;
    let ppp = ui.ctx().pixels_per_point();
    (h * ppp).ceil() / ppp
}

/// Default tree-row height (icon column + chrome).
pub fn default_row_height(interact_y: f32) -> f32 {
    interact_y.max(ICON_SIZE)
}

fn type_badge_side(ui: &egui::Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Small).max(ICON_SIZE)
}

/// Row height including type-badge, summary pills, and icon-button glyphs that track Font size.
pub fn row_height(ui: &egui::Ui) -> f32 {
    let btn_h = crate::widgets::icon_btn_side(ui);
    default_row_height(ui.spacing().interact_size.y)
        .max(type_badge_side(ui))
        .max(btn_h)
        .max(summary_pill_height(ui))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_row_height_is_at_least_icon() {
        assert_eq!(default_row_height(10.0), ICON_SIZE);
        assert_eq!(default_row_height(24.0), 24.0);
    }

    #[test]
    fn compact_metrics_share_list_row_and_space_scale() {
        assert_eq!(ICON_SIZE, LIST_ROW_HEIGHT);
        assert_eq!(PILL_NESTED_RADIUS, PILL_OUTER_RADIUS - 1.0);
        assert_eq!(MIN_SCROLL_BODY_H, 40.0);
        assert_eq!(MIN_EDITOR_BODY_H, 80.0);
        assert_eq!(remaining_height_floor(), MIN_SCROLL_BODY_H);
    }

    fn remaining_height_floor() -> f32 {
        // Pure arithmetic stand-in: available 100, reserve 70 → 30 → floor 40.
        (100.0_f32 - 70.0).max(MIN_SCROLL_BODY_H)
    }

    #[test]
    fn list_row_height_tracks_interact_size() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut got = f32::NAN;
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            got = list_row_height(ui);
            assert_eq!(got, ui.spacing().interact_size.y);
            assert_eq!(got, crate::theme::LIST_ROW_HEIGHT);
        });
        out.drop_without_applying_deltas();
        assert_eq!(got, crate::theme::LIST_ROW_HEIGHT);
    }
}
