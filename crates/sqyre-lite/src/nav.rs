//! Left-panel navigation scaffolding (egui-native + egui-phosphor icons).
//!
//! Buttons are a single icon with the name appended, justified left, with no
//! background (frameless).
//! A back button appears when navigation data has changed; back restores the
//! previously shown nav view.
//!
//! What a button *leads to* (middle vs right pane) is intentionally left open
//! pending navigation discussion; buttons emit `on_navigate` for now.

use eframe::egui::{self, Align, Layout, Response, Ui};

/// egui-phosphor back icon.
pub const BACK_ICON: &str = egui_phosphor::regular::ARROW_LEFT;
/// Default nav-button icon.
pub const NAV_ICON: &str = egui_phosphor::regular::CIRCLE;

/// A single navigation button.
pub struct NavItem {
    /// egui-phosphor icon glyph (`egui_phosphor::regular::*`).
    pub icon: &'static str,
    /// Appended name shown next to the icon.
    pub name: String,
}

impl NavItem {
    pub fn new(icon: &'static str, name: impl Into<String>) -> Self {
        Self {
            icon,
            name: name.into(),
        }
    }
}

/// Scaffolded navigation state for a Main page's left panel.
#[derive(Default)]
pub struct NavModel {
    /// Currently shown nav buttons.
    items: Vec<NavItem>,
    /// Previously shown nav views; back restores the last. Empty at root.
    history: Vec<Vec<NavItem>>,
}

impl NavModel {
    pub fn new(items: Vec<NavItem>) -> Self {
        Self {
            items,
            history: Vec::new(),
        }
    }

    pub fn items(&self) -> &[NavItem] {
        &self.items
    }

    /// Whether back is shown: navigation data has changed from the root view.
    pub fn can_go_back(&self) -> bool {
        !self.history.is_empty()
    }

    /// Replace the current nav view, remembering it for back.
    pub fn replace_items(&mut self, items: Vec<NavItem>) {
        let previous = std::mem::replace(&mut self.items, items);
        self.history.push(previous);
    }

    /// Restore the previous nav view. No-op at root.
    pub fn go_back(&mut self) {
        if let Some(previous) = self.history.pop() {
            self.items = previous;
        }
    }
}

/// Only-`egui` full-width nav button: single icon + appended name, justified left.
/// No background: frameless button.
pub fn sqyre_nav_button(ui: &mut Ui, icon: &str, name: &str) -> Response {
    let width = ui.available_width();
    ui.with_layout(
        Layout::left_to_right(Align::Center)
            .with_main_align(Align::Min)
            .with_main_justify(true),
        |ui| {
            ui.add(
                egui::Button::new(format!("{icon} {name}"))
                    .frame(false)
                    .min_size(egui::vec2(width, ui.spacing().interact_size.y)),
            )
        },
    )
    .inner
}

/// Only-`egui` back button (`BACK_ICON` + "Back"), justified left.
pub fn sqyre_back_button(ui: &mut Ui) -> Response {
    sqyre_nav_button(ui, BACK_ICON, "Back")
}

/// Render the left-panel nav: optional back button + nav buttons.
/// Scaffolding only; `on_navigate` receives the clicked item.
pub fn sqyre_nav_panel(ui: &mut Ui, model: &mut NavModel, mut on_navigate: impl FnMut(&NavItem)) {
    // Back only when navigation data has changed.
    if model.can_go_back() && sqyre_back_button(ui).clicked() {
        model.go_back();
        return; // re-render restored view next frame
    }

    for item in model.items() {
        if sqyre_nav_button(ui, item.icon, &item.name).clicked() {
            on_navigate(item);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nav_data_change_shows_back_and_restores_previous() {
        let mut model = NavModel::new(vec![NavItem::new(NAV_ICON, "Home")]);
        assert!(!model.can_go_back());

        model.replace_items(vec![NavItem::new(NAV_ICON, "Settings")]);
        assert!(model.can_go_back());
        assert_eq!(model.items()[0].name, "Settings");

        model.go_back();
        assert!(!model.can_go_back());
        assert_eq!(model.items()[0].name, "Home");
    }

    #[test]
    fn nav_button_is_full_width() {
        let mut observed = None;
        egui::__run_test_ui(|ui| {
            let available = ui.available_width();
            let response = sqyre_nav_button(ui, NAV_ICON, "Home");
            observed = Some((available, response.rect.width()));
        });
        let (available, width) = observed.expect("button rendered");
        assert!(
            (width - available).abs() < 1.0,
            "button width {width} should fill available {available}"
        );
    }

    #[test]
    fn nav_button_has_no_background() {
        let ctx = egui::Context::default();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            sqyre_nav_button(ui, NAV_ICON, "Home");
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
