//! [`sqyre_frameless_button`]: icon button with no background.

use eframe::egui;
use egui::Ui;

/// Frameless icon button (no background); `tip` is hover text + accessibility name.
pub fn sqyre_frameless_button(ui: &mut Ui, glyph: &str, tip: &str) -> egui::Response {
    let response = ui.add(egui::Button::new(glyph).frame(false));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    response.on_hover_text(tip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::ui_vars::{COLLAPSE_LEFT_ICON, COLLAPSE_LEFT_TIP};

    #[test]
    fn panel_toggle_buttons_have_no_background() {
        let ctx = egui::Context::default();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            sqyre_frameless_button(ui, COLLAPSE_LEFT_ICON, COLLAPSE_LEFT_TIP);
        });
        let has_filled_rect = output.shapes.iter().any(|clipped| {
            matches!(
                &clipped.shape,
                egui::Shape::Rect(rect) if rect.fill != egui::Color32::TRANSPARENT
            )
        });
        output.drop_without_applying_deltas();
        assert!(
            !has_filled_rect,
            "frameless button must paint no background"
        );
    }
}
