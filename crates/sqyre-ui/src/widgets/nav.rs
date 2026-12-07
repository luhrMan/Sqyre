//! Frameless navigation buttons (sqyre-lite nav style, shared).
//!
//! No background; hover text + accessible name. Panel nav lists are
//! [`crate::layout::ListView`]s.

use egui::{Response, Ui};

/// Frameless icon button (no background); `tip` is hover text + accessible name.
pub(crate) fn sqyre_frameless_button(ui: &mut Ui, glyph: &str, tip: &str) -> Response {
    let response = ui.add(egui::Button::new(glyph).frame(false));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    response.on_hover_text(tip)
}

/// Frameless icon button with selectable (active) state; `tip` is hover text +
/// accessible name. `selected` paints the active state + announces selection.
pub(crate) fn sqyre_frameless_button_selected(
    ui: &mut Ui,
    glyph: &str,
    tip: &str,
    selected: bool,
) -> Response {
    let response = ui.add(
        egui::Button::new(glyph)
            .frame(true)
            .selected(selected)
            // No chrome when inactive + unselected; paint active state when selected.
            .frame_when_inactive(selected),
    );
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, selected, tip)
    });
    response.on_hover_text(tip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frameless_button_selected_paints_active_state() {
        fn filled_rect_count(selected: bool) -> usize {
            let ctx = egui::Context::default();
            let output = ctx.run_ui(egui::RawInput::default(), |ui| {
                sqyre_frameless_button_selected(ui, "X", "Macros", selected);
            });
            let n = output
                .shapes
                .iter()
                .filter(|clipped| {
                    matches!(
                        &clipped.shape,
                        egui::Shape::Rect(rect) if rect.fill != egui::Color32::TRANSPARENT
                    )
                })
                .count();
            output.drop_without_applying_deltas();
            n
        }
        assert!(
            filled_rect_count(true) > filled_rect_count(false),
            "selected frameless button must paint active state"
        );
    }
}
