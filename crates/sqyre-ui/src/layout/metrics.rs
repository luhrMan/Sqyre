//! Shared row / pill sizing for tree chrome, lists, and var pills.
//!
//! Kept free of `tree_chrome` / `var_pills` imports so those modules can both
//! depend on this leaf without forming a cycle.

use egui::{self, Color32};

/// List / chrome / process icon side — aligned with [`18.0`].
pub(crate) const ICON_SIZE: f32 = 18.0;

/// Soft floor for scrollable list / body panes (points).
pub(crate) const MIN_SCROLL_BODY_H: f32 = 8.0 * 5.0;
/// Soft floor for editor panes that need more than a short scroll strip.
pub(crate) const MIN_EDITOR_BODY_H: f32 = 8.0 * 10.0;

/// Selectable list / nav / palette / chooser row height (density via `interact_size`).
///
/// Canonical source for every non-tree list row. Tree action rows use
/// [`row_height`], which grows from this base.
pub(crate) fn list_row_height(ui: &egui::Ui) -> f32 {
    ui.spacing().interact_size.y
}

/// Height a button row (Save / Confirm) takes below a body: the row plus the
/// item gap before it. Reserve it when sizing the body above.
pub(crate) fn button_row_reserve(ui: &egui::Ui) -> f32 {
    ui.spacing().interact_size.y + ui.spacing().item_spacing.y
}

/// Height reserved below a body for content painted after it (footer, edit
/// form, status line): what [`remember_below`] measured last frame, or
/// `fallback` before the first measurement.
pub(crate) fn reserve_below(ui: &egui::Ui, id: egui::Id, fallback: f32) -> f32 {
    ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(fallback)
}

/// Record the height painted since `top` (a `ui.cursor().min.y` taken right
/// after the body) for [`reserve_below`]; repaints when it changed so the body
/// resizes on the next frame instead of overflowing.
pub(crate) fn remember_below(ui: &egui::Ui, id: egui::Id, top: f32) {
    let h = (ui.cursor().min.y - top).max(0.0);
    let prev = ui.ctx().data(|d| d.get_temp::<f32>(id));
    if prev.is_none_or(|p| (p - h).abs() > 0.5) {
        ui.ctx().data_mut(|d| d.insert_temp(id, h));
        ui.ctx().request_repaint();
    }
}

/// Tallest summary pill (outer chrome around a nested chip) at the current Small font.
///
/// Measured from a laid-out galley, not `text_style_height`, so pixel-snapped
/// glyph bounds at fractional/HiDPI scales are included. Rounded up to a whole
/// physical pixel so it can serve as a layout band height.
pub(crate) fn summary_pill_height(ui: &egui::Ui) -> f32 {
    let font = egui::TextStyle::Small.resolve(ui.style());
    let text_h = ui
        .painter()
        .layout_no_wrap("Ag".to_owned(), font, Color32::WHITE)
        .size()
        .y;
    let h = text_h + (crate::widgets::pill::PILL_PAD.y + crate::widgets::pill::NESTED_PAD.y) * 2.0;
    let ppp = ui.ctx().pixels_per_point();
    (h * ppp).ceil() / ppp
}

/// Default tree-row height (icon column + chrome).
pub(crate) fn default_row_height(interact_y: f32) -> f32 {
    interact_y.max(ICON_SIZE)
}

fn type_badge_side(ui: &egui::Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Small).max(ICON_SIZE)
}

/// Row height including type-badge, summary pills, and icon-button glyphs that track Font size.
pub(crate) fn row_height(ui: &egui::Ui) -> f32 {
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
        assert_eq!(ICON_SIZE, 18.0);
        assert_eq!(MIN_SCROLL_BODY_H, 40.0);
        assert_eq!(MIN_EDITOR_BODY_H, 80.0);
        // available 100, reserve 70 → 30 → floor at MIN_SCROLL_BODY_H.
        assert_eq!((100.0_f32 - 70.0).max(MIN_SCROLL_BODY_H), MIN_SCROLL_BODY_H);
    }

    #[test]
    fn list_row_height_tracks_interact_size() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        crate::widgets::test_util::paint(&ctx, egui::RawInput::default(), |ui| {
            let got = list_row_height(ui);
            assert_eq!(got, ui.spacing().interact_size.y);
            // `theme::apply` keeps the control row as tall as a button.
            assert_eq!(got, crate::widgets::icon_btn_side(ui));
        });
    }
}
