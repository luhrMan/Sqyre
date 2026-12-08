//! Full-width selectable rows: dropdown options, suggestion popups, tag
//! completions. Every pick-one-from-a-list row goes through [`list_choice`]
//! instead of `Ui::selectable_label` or a hand-painted row.

use crate::widgets::image_view::PROCESS_ICON_SIDE;
use crate::widgets::pill::{paint_pill_icon, PILL_ICON_GAP};
use egui::{self, Sense};

/// One row the width of the list: fill on hover / focus / `selected`, an
/// optional leading `icon`, then `text` (rich text keeps its font, e.g.
/// monospace), truncated to the row. Announced as a selectable label.
pub(crate) fn list_choice(
    ui: &mut egui::Ui,
    selected: bool,
    text: impl Into<egui::WidgetText>,
    icon: Option<&egui::TextureHandle>,
) -> egui::Response {
    let text: egui::WidgetText = text.into();
    crate::layout::list_selectable_row(ui, |ui, width| {
        let (rect, response) =
            ui.allocate_exact_size(crate::layout::row_min_size(ui, width), Sense::click());
        if ui.is_rect_visible(rect) {
            let visuals = ui.style().interact_selectable(&response, selected);
            if selected || response.hovered() || response.has_focus() {
                ui.painter()
                    .rect_filled(rect, visuals.corner_radius, visuals.bg_fill);
            }
            let pad = ui.spacing().button_padding.x;
            let mut left = rect.left() + pad;
            if let Some(tex) = icon {
                let side = PROCESS_ICON_SIDE;
                paint_pill_icon(
                    ui,
                    tex,
                    egui::pos2(left + side * 0.5, rect.center().y),
                    side,
                );
                left += side + PILL_ICON_GAP;
            }
            let galley = text.clone().into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                (rect.right() - pad - left).max(0.0),
                egui::TextStyle::Button,
            );
            let text_rect = egui::Rect::from_min_size(
                egui::pos2(left, rect.center().y - galley.size().y * 0.5),
                galley.size(),
            );
            crate::theme::paint_galley_centered(ui, text_rect, galley, visuals.text_color());
        }
        let label = text.text().to_owned();
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                selected,
                label.clone(),
            )
        });
        response
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANE_W: f32 = 240.0;

    fn rows(ctx: &egui::Context) -> Vec<egui::Response> {
        let mut out = Vec::new();
        crate::widgets::test_util::paint(ctx, egui::RawInput::default(), |ui| {
            let pane = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(PANE_W, 300.0));
            let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
            out.push(list_choice(&mut pane_ui, true, "apple", None));
            out.push(list_choice(
                &mut pane_ui,
                false,
                "a very long option name that cannot possibly fit in the pane at all",
                None,
            ));
        });
        out
    }

    #[test]
    fn rows_span_the_list_and_long_text_does_not_widen_it() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let rows = rows(&ctx);
        for r in &rows {
            assert!(
                (r.rect.width() - PANE_W).abs() < 0.5,
                "row {:?} is not the list width {PANE_W}",
                r.rect
            );
        }
        assert!(
            rows[0].rect.bottom() <= rows[1].rect.top() + 0.5,
            "rows overlap"
        );
    }

    #[test]
    fn row_announces_selected_state_and_label() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut harness = egui_kittest::Harness::new_ui(|ui| {
            list_choice(ui, true, "apple", None);
            list_choice(ui, false, "banana", None);
        });
        harness.run();
        use egui::accesskit::Toggled;
        use egui_kittest::kittest::{NodeT, Queryable};
        let apple = harness.get_by_label("apple");
        assert_eq!(apple.accesskit_node().toggled(), Some(Toggled::True));
        let banana = harness.get_by_label("banana");
        assert_eq!(banana.accesskit_node().toggled(), Some(Toggled::False));
    }
}
