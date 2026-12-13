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

/// [`singleline`] bounded so a trailing widget of `reserve` width
/// still fits in the row: the editor takes the available width minus
/// the reserve (floored at the theme's smallest editor pane), never
/// the whole row over the widget that follows it.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn singleline_bounded(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    reserve: f32,
) -> bool {
    let desired = (ui.available_width() - reserve).max(sqyre_next_theme::Size::ScrollMin.points());
    let response = ui.add(egui::TextEdit::singleline(value).desired_width(desired));
    super::labeled(&response, egui::WidgetType::TextEdit, true, label);
    response.changed()
}
