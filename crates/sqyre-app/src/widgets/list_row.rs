//! Even [`crate::theme::RECT_PAD`] around framed list selection rows.

use eframe::egui::Sense;

use crate::paint_metrics::list_row_height;
use crate::theme::RECT_PAD;

/// Symmetric inner pad for list selection fills ([`RECT_PAD`] on every side).
pub fn list_row_button_padding() -> egui::Vec2 {
    egui::Vec2::splat(RECT_PAD)
}

/// Width for a framed list row inside the content lane (equal outer inset).
pub fn list_row_width(ui: &egui::Ui) -> f32 {
    (ui.available_width() - 2.0 * RECT_PAD).max(1.0)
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
/// Top/bottom [`RECT_PAD`] are real `add_space` in the parent layout (with
/// `item_spacing` cleared for the row) so a taller-than-`interact_size` button
/// cannot eat the bottom pad and look heavy above the next separator. Icon/text
/// stay **left-justified** inside the fill. Restores spacing/`button_padding`.
pub fn list_selectable_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui, f32) -> R) -> R {
    let pad = RECT_PAD;
    let prev_btn = ui.spacing().button_padding;
    let prev_spacing = ui.spacing().item_spacing;
    ui.spacing_mut().button_padding = list_row_button_padding();
    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;

    ui.add_space(pad);
    let width = list_row_width(ui);
    let out = ui
        .horizontal(|ui| {
            ui.add_space(pad);
            let inner = ui
                .allocate_ui_with_layout(
                    row_min_size(ui, width),
                    egui::Layout::left_to_right(egui::Align::Center)
                        .with_main_align(egui::Align::Min),
                    |ui| add(ui, width),
                )
                .inner;
            ui.add_space(pad);
            inner
        })
        .inner;
    ui.add_space(pad);

    ui.spacing_mut().button_padding = prev_btn;
    ui.spacing_mut().item_spacing = prev_spacing;
    // Re-arm trailing `item_spacing` so [`crate::widgets::list_item_separator`]
    // can cancel it and sit against this row's bottom [`RECT_PAD`] (hairline
    // owns no pad of its own).
    let _ = ui.allocate_exact_size(egui::Vec2::ZERO, Sense::hover());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::SCROLL_HOST_TRAILING;
    use eframe::egui::UiBuilder;

    #[test]
    fn rect_pad_matches_scroll_host_trailing() {
        assert_eq!(RECT_PAD, f32::from(SCROLL_HOST_TRAILING));
        assert_eq!(list_row_button_padding(), egui::Vec2::splat(RECT_PAD));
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

    #[test]
    fn list_selectable_row_insets_evenly_and_centers_fill_vertically() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut left_gap = f32::NAN;
        let mut right_gap = f32::NAN;
        let mut fill = egui::Rect::NOTHING;
        let mut band_top = f32::NAN;
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let pane = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(220.0, 100.0));
            let mut pane_ui = ui.new_child(UiBuilder::new().max_rect(pane));
            pane_ui.set_clip_rect(pane);
            let content = pane_ui.max_rect();
            band_top = pane_ui.cursor().min.y;
            list_selectable_row(&mut pane_ui, |ui, width| {
                let resp = ui.add(
                    egui::Button::selectable(true, "Demo Program")
                        .frame(true)
                        .min_size(row_min_size(ui, width)),
                );
                fill = resp.rect;
                left_gap = resp.rect.left() - content.left();
                right_gap = content.right() - resp.rect.right();
            });
        });
        let text_left = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text().contains("Demo") => Some(t.pos.x),
                _ => None,
            })
            .fold(f32::INFINITY, f32::min);
        out.drop_without_applying_deltas();

        assert!(
            (left_gap - RECT_PAD).abs() < 0.5,
            "left_gap={left_gap} want {RECT_PAD}"
        );
        assert!(
            (right_gap - RECT_PAD).abs() < 0.5,
            "right_gap={right_gap} want {RECT_PAD}"
        );
        let top_pad = fill.top() - band_top;
        assert!(
            (top_pad - RECT_PAD).abs() < 0.75,
            "top band pad={top_pad} want {RECT_PAD}"
        );
        assert!(
            text_left.is_finite(),
            "expected painted label text in the selection fill"
        );
        let inset = text_left - fill.left();
        assert!(
            inset < 12.0,
            "text should be left-justified in the fill (inset={inset})"
        );
    }

    #[test]
    fn list_selectable_row_pads_evenly_between_separators() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut style = (*ctx.global_style()).clone();
        style.spacing.item_spacing = egui::vec2(4.0, 4.0);
        ctx.set_global_style(style);
        let mut fill = egui::Rect::NOTHING;
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.label("pad");
            crate::widgets::list_item_separator(ui);
            list_selectable_row(ui, |ui, width| {
                let resp = ui.add(
                    egui::Button::selectable(true, "Mistfall Hunter")
                        .frame(true)
                        .min_size(row_min_size(ui, width)),
                );
                fill = resp.rect;
            });
            crate::widgets::list_item_separator(ui);
            ui.label("pad2");
        });
        let lines: Vec<f32> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::LineSegment { points, stroke, .. }
                    if stroke.color == crate::theme::accent().gamma_multiply(0.2) =>
                {
                    Some(0.5 * (points[0].y + points[1].y))
                }
                _ => None,
            })
            .collect();
        out.drop_without_applying_deltas();
        assert!(lines.len() >= 2, "lines={lines:?}");
        let above = fill.top() - lines[0];
        let below = lines[1] - fill.bottom();
        // Hairline has no pad; only the row's RECT_PAD separates fill ↔ line.
        let want = RECT_PAD;
        assert!(
            (above - want).abs() < 0.75,
            "gap above fill={above}, want {want}"
        );
        assert!(
            (below - want).abs() < 0.75,
            "gap below fill={below}, want {want}"
        );
        assert!(
            (above - below).abs() < 0.75,
            "uneven fill↔separator pad: above={above} below={below}"
        );
    }
}
