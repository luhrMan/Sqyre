//! The one checkbox, with its help as a hover tip.

/// Toggle `value`. With a non-empty `label` the checkbox carries it;
/// otherwise the label is the AccessKit name and `tip` is the hover
/// text. Returns whether the value changed.
pub(crate) fn checkbox(ui: &mut egui::Ui, label: &str, value: &mut bool, tip: &str) -> bool {
    checkbox_response(ui, label, value, tip).changed()
}

/// [`checkbox`], returning the response so a GoTo can put the keyboard in it.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn checkbox_response(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut bool,
    tip: &str,
) -> egui::Response {
    let response = ui.add(egui::Checkbox::new(value, label));
    if label.is_empty() {
        super::selected(&response, egui::Role::CheckBox, true, *value, tip);
    } else if !tip.is_empty() {
        crate::surface::tip(ui, &response, tip);
    }
    response
}
