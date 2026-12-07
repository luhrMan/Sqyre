//! Minimal stateless-rendered toggle base widget.
//!
//! The caller owns [`MinimalToggleModel`]; this module does not read/write egui
//! persisted/temp data, app state, platform state, capture, hotkeys, or overlays.

/// Pure view-model for [`minimal_toggle`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MinimalToggleModel {
    label: String,
    selected: bool,
}

impl MinimalToggleModel {
    /// Construct a toggle with a stable label and caller-provided selection.
    pub fn new(label: impl Into<String>, selected: bool) -> Self {
        Self {
            label: label.into(),
            selected,
        }
    }

    /// Stable visible + AccessKit label.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Whether the toggle is selected.
    pub fn is_selected(&self) -> bool {
        self.selected
    }

    /// Flip selection once; label is unchanged.
    pub fn toggle(&mut self) {
        self.selected = !self.selected;
    }
}

/// Render a minimal toggle; only `Response::clicked()` toggles `model`.
pub fn minimal_toggle(ui: &mut egui::Ui, model: &mut MinimalToggleModel) -> egui::Response {
    let response = ui.add(crate::widgets::Button::chip(
        model.label(),
        model.is_selected(),
    ));
    if response.clicked() {
        model.toggle();
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_defaults_to_unselected_and_preserves_label() {
        let default = MinimalToggleModel::default();
        assert!(!default.is_selected());
        assert_eq!(default.label(), "");

        let named = MinimalToggleModel::new("Wi-Fi", true);
        assert!(named.is_selected());
        assert_eq!(named.label(), "Wi-Fi");

        let unselected = MinimalToggleModel::new("Wi-Fi", false);
        assert!(!unselected.is_selected());
        assert_eq!(unselected.label(), "Wi-Fi");
    }

    #[test]
    fn toggle_flips_selected_without_changing_label() {
        let mut model = MinimalToggleModel::new("Wi-Fi", false);
        model.toggle();
        assert!(model.is_selected());
        assert_eq!(model.label(), "Wi-Fi");

        model.toggle();
        assert!(!model.is_selected());
        assert_eq!(model.label(), "Wi-Fi");
    }

    #[test]
    fn widget_renders_without_toggling_on_passive_frame() {
        let ctx = egui::Context::default();
        let mut model = MinimalToggleModel::new("Enable", false);

        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _response = minimal_toggle(ui, &mut model);
        });

        let painted_label = output.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => text.galley.text().contains("Enable"),
            _ => false,
        });
        assert!(painted_label, "stable label should be painted");
        assert!(!model.is_selected(), "passive frame must not toggle");
        assert_eq!(model.label(), "Enable");

        output.drop_without_applying_deltas();
    }
}
