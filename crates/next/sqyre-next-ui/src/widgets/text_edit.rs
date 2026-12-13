//! Single-line text entry. The label is the AccessKit name, so
//! headless queries find the field exactly as a screen reader does.

/// Edit `value` in one line. `label` names the field for assistive
/// tech; the visible label is drawn by the caller. Returns whether
/// the text changed.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn singleline(ui: &mut egui::Ui, label: &str, value: &mut String) -> bool {
    let response = ui.add(egui::TextEdit::singleline(value));
    super::labeled(&response, egui::WidgetType::TextEdit, true, label);
    response.changed()
}
