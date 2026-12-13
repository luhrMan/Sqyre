//! The one checkbox, with its help as a hover tip.

/// Toggle `value`. With a non-empty `label` the checkbox carries it;
/// otherwise the label is the AccessKit name and `tip` is the hover
/// text. Returns whether the value changed.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn checkbox(ui: &mut egui::Ui, label: &str, value: &mut bool, tip: &str) -> bool {
    let response = ui.add(egui::Checkbox::new(value, label));
    if label.is_empty() {
        super::selected(&response, egui::WidgetType::Checkbox, true, *value, tip);
    } else if !tip.is_empty() {
        crate::surface::Surface::tooltip(&response).show(ui, |ui| {
            ui.label(tip);
        });
    }
    response.changed()
}
