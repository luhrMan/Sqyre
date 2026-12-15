//! Text entry, single- and multi-line. The label is the AccessKit
//! name, so headless queries find the field exactly as a screen
//! reader does.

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

/// [`singleline`] returning its response: the palette's search
/// takes focus when it appears (surfaces.md), which needs the
/// response, not just the changed flag.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn singleline_response(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
) -> egui::Response {
    let response = ui.add(egui::TextEdit::singleline(value));
    super::labeled(&response, egui::WidgetType::TextEdit, true, label);
    response
}

/// [`singleline`] bounded so a trailing widget of `reserve` width
/// still fits in the row: the editor takes the available width minus
/// the reserve (floored at the theme's smallest editor pane), never
/// the whole row over the widget that follows it.
pub(crate) fn singleline_bounded(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    reserve: f32,
) -> bool {
    singleline_bounded_response(ui, label, value, reserve).changed()
}

/// [`singleline_bounded`] returning its response, for the search
/// row's `/`-focuses-search (surfaces.md).
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn singleline_bounded_response(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    reserve: f32,
) -> egui::Response {
    let desired = (ui.available_width() - reserve).max(sqyre_next_theme::Size::ScrollMin.points());
    let response = ui.add(egui::TextEdit::singleline(value).desired_width(desired));
    super::labeled(&response, egui::WidgetType::TextEdit, true, label);
    response
}

/// Edit `value` over about `rows` lines, monospace. Returns whether
/// the text changed.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn multiline(ui: &mut egui::Ui, label: &str, value: &mut String, rows: usize) -> bool {
    let response = ui.add(
        egui::TextEdit::multiline(value)
            .desired_rows(rows)
            .font(egui::TextStyle::Monospace),
    );
    super::labeled(&response, egui::WidgetType::TextEdit, true, label);
    response.changed()
}

/// Show `value` read-only over about `rows` lines, monospace.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn multiline_view(ui: &mut egui::Ui, label: &str, value: &str, rows: usize) {
    let mut owned = value.to_string();
    let response = ui.add(
        egui::TextEdit::multiline(&mut owned)
            .desired_rows(rows)
            .interactive(false)
            .font(egui::TextStyle::Monospace),
    );
    super::labeled(&response, egui::WidgetType::TextEdit, false, label);
}
