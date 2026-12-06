//! Frameless navigation buttons (sqyre-lite nav style, shared).
//!
//! No background; hover text + accessible name. [`sqyre_nav_button`] is the
//! full-width, justified-left panel-nav row (icon + appended name).

use egui::{Align, Layout, Response, Ui};

/// Frameless icon button (no background); `tip` is hover text + accessible name.
pub fn sqyre_frameless_button(ui: &mut Ui, glyph: &str, tip: &str) -> Response {
    let response = ui.add(egui::Button::new(glyph).frame(false));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    response.on_hover_text(tip)
}

/// Frameless icon button with selectable (active) state; `tip` is hover text +
/// accessible name. `selected` paints the active state + announces selection.
pub fn sqyre_frameless_button_selected(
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

/// Frameless nav button: single icon + appended name, full width, justified
/// left, no background; `name` is hover text + accessible name.
pub fn sqyre_nav_button(ui: &mut Ui, icon: &str, name: &str) -> Response {
    let width = ui.available_width();
    ui.with_layout(
        Layout::left_to_right(Align::Center)
            .with_main_align(Align::Min)
            .with_main_justify(true),
        |ui| {
            let response = ui.add(
                egui::Button::new(format!("{icon} {name}"))
                    .frame(false)
                    .min_size(egui::vec2(width, ui.spacing().interact_size.y)),
            );
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
            response.on_hover_text(name)
        },
    )
    .inner
}

/// Frameless full-width nav button with selectable (active) state.
pub fn sqyre_nav_button_selected(ui: &mut Ui, icon: &str, name: &str, selected: bool) -> Response {
    let width = ui.available_width();
    ui.with_layout(
        Layout::left_to_right(Align::Center)
            .with_main_align(Align::Min)
            .with_main_justify(true),
        |ui| {
            let response = ui.add(
                egui::Button::new(format!("{icon} {name}"))
                    .frame(false)
                    .selected(selected)
                    .min_size(egui::vec2(width, ui.spacing().interact_size.y)),
            );
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
            response.on_hover_text(name)
        },
    )
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nav_button_is_full_width() {
        let mut observed = None;
        egui::__run_test_ui(|ui| {
            let available = ui.available_width();
            let response = sqyre_nav_button(ui, "X", "Home");
            observed = Some((available, response.rect.width()));
        });
        let (available, width) = observed.expect("button rendered");
        assert!(
            (width - available).abs() < 1.0,
            "button width {width} should fill available {available}"
        );
    }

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

    #[test]
    fn nav_button_has_no_background() {
        let ctx = egui::Context::default();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            sqyre_nav_button(ui, "X", "Home");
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
