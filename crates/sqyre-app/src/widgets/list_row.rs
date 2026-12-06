//! Framed list selection rows; spacing uses egui defaults.

use crate::paint_metrics::list_row_height;

/// Width for a framed list row inside the content lane.
pub fn list_row_width(ui: &egui::Ui) -> f32 {
    ui.available_width().max(1.0)
}

/// Min size for a selectable list / nav / palette row (`width` × [`list_row_height`]).
pub fn row_min_size(ui: &egui::Ui, width: f32) -> egui::Vec2 {
    egui::vec2(width, list_row_height(ui))
}

/// Inner text budget of a button/row after horizontal `button_padding`.
pub fn content_width_after_button_pad(ui: &egui::Ui, width: f32) -> f32 {
    let pad = ui.spacing().button_padding.x;
    (width - pad - pad).max(0.0)
}

/// Elide budget after measured leading/trailing chrome (include gaps in those widths).
pub fn text_budget_with_leading(ui: &egui::Ui, row_w: f32, leading_w: f32, trailing_w: f32) -> f32 {
    (content_width_after_button_pad(ui, row_w) - leading_w - trailing_w).max(0.0)
}

/// Paint a framed list row. Spacing uses egui defaults; icon/text stay
/// left-justified inside the fill.
pub fn list_selectable_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui, f32) -> R) -> R {
    let width = list_row_width(ui);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            row_min_size(ui, width),
            egui::Layout::left_to_right(egui::Align::Center).with_main_align(egui::Align::Min),
            |ui| add(ui, width),
        )
        .inner
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_selectable_row_uses_egui_spacing_and_full_width() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut content = egui::Rect::NOTHING;
        let mut fill = egui::Rect::NOTHING;
        let mut spacing_before = egui::Vec2::ZERO;
        let mut spacing_after = egui::Vec2::ZERO;
        let mut padding_before = egui::Vec2::ZERO;
        let mut padding_after = egui::Vec2::ZERO;
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            content = ui.max_rect();
            spacing_before = ui.spacing().item_spacing;
            padding_before = ui.spacing().button_padding;
            list_selectable_row(ui, |ui, width| {
                let resp = ui.add(
                    egui::Button::selectable(true, "Demo Program")
                        .frame(true)
                        .min_size(row_min_size(ui, width)),
                );
                fill = resp.rect;
            });
            spacing_after = ui.spacing().item_spacing;
            padding_after = ui.spacing().button_padding;
        });
        out.drop_without_applying_deltas();

        assert!(
            (fill.width() - content.width()).abs() < 0.5,
            "row should fill available width: fill={fill:?} content={content:?}"
        );
        assert_eq!(
            spacing_before, spacing_after,
            "item_spacing must not be mutated"
        );
        assert_eq!(
            padding_before, padding_after,
            "button_padding must not be mutated"
        );
    }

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
