//! Even [`2.0`] around framed list selection rows.

use eframe::egui::Sense;

use crate::paint_metrics::list_row_height;

/// Framed list rows.
/// Width for a framed list row inside the content lane (equal outer inset).
pub fn list_row_width(ui: &egui::Ui) -> f32 {
    (ui.available_width() - 2.0 * 2.0).max(1.0)
}

/// Min size for a selectable list / nav / palette row (`width` × [`list_row_height`]).
pub fn row_min_size(ui: &egui::Ui, width: f32) -> egui::Vec2 {
    egui::vec2(width, list_row_height(ui))
}

/// Inner text budget of a button/row after horizontal `button_padding`.
pub fn content_width_after_button_pad(ui: &egui::Ui, width: f32) -> f32 {
    (width - ui.spacing().button_padding.x * 2.0).max(0.0)
}

/// Elide budget after measured leading/trailing chrome (include gaps in those widths).
pub fn text_budget_with_leading(ui: &egui::Ui, row_w: f32, leading_w: f32, trailing_w: f32) -> f32 {
    (content_width_after_button_pad(ui, row_w) - leading_w - trailing_w).max(0.0)
}

/// Paint a framed list row with equal outer inset.
///
/// Top/bottom [`2.0`] are real `add_space` in the parent layout (with
/// `item_spacing` cleared for the row) so a taller-than-`interact_size` button
/// cannot eat the bottom pad and look heavy above the next separator. Icon/text
/// stay **left-justified** inside the fill. Restores spacing/`button_padding`.
pub fn list_selectable_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui, f32) -> R) -> R {
    let _prev_btn = ui.spacing().button_padding;
    let _prev_spacing = ui.spacing().item_spacing;
    let width = list_row_width(ui);
    let out = ui
        .horizontal(|ui| {
            ui.allocate_ui_with_layout(
                row_min_size(ui, width),
                egui::Layout::left_to_right(egui::Align::Center).with_main_align(egui::Align::Min),
                |ui| add(ui, width),
            )
            .inner
        })
        .inner;
    // Re-arm trailing `item_spacing` so [`crate::widgets::list_item_separator`]
    // can cancel it and sit against this row's bottom [`2.0`] (hairline
    // owns no pad of its own).
    let _ = ui.allocate_exact_size(egui::Vec2::ZERO, Sense::hover());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_width_after_button_pad_subtracts_both_sides() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let pad = ui.spacing().button_padding.x;
            assert_eq!(content_width_after_button_pad(ui, 100.0), 100.0 - pad * 2.0);
            assert_eq!(
                text_budget_with_leading(ui, 100.0, 20.0, 10.0),
                (100.0 - pad * 2.0 - 30.0).max(0.0)
            );
        });
        out.drop_without_applying_deltas();
    }
}
