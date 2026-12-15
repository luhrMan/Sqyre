//! Text entry, single- and multi-line. The label is the AccessKit
//! name, so headless queries find the field exactly as a screen
//! reader does.

/// Edit `value` in one line. `label` names the field for assistive
/// tech; the visible label is drawn by the caller. Returns whether
/// the text changed.
pub(crate) fn singleline(ui: &mut egui::Ui, label: &str, value: &mut String) -> bool {
    singleline_sized(ui, label, value, None, None, None).changed()
}

/// [`singleline`] returning its response: completion anchors its
/// popup to the editor, which needs the response (`fields.md`).
pub(crate) fn singleline_response(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
) -> egui::Response {
    singleline_sized(ui, label, value, None, None, None)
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
    singleline_sized(ui, label, value, Some(reserve), None, None).changed()
}

/// [`singleline_bounded`] returning its response and carrying a
/// visible hint: `hint` is the placeholder shown while the field
/// is empty and its accessible name (`surfaces.md`), for the
/// search row's `/`-focuses-search.
pub(crate) fn singleline_bounded_hinted_response(
    ui: &mut egui::Ui,
    hint: &str,
    value: &mut String,
    reserve: f32,
) -> egui::Response {
    singleline_sized(ui, hint, value, Some(reserve), Some(hint), None)
}

/// A single-line field returning its response (the palette's
/// search takes focus when it appears, which needs the response),
/// with a visible hint: `hint` is the placeholder shown while the
/// field is empty and its accessible name (`surfaces.md`).
pub(crate) fn singleline_hinted_response(
    ui: &mut egui::Ui,
    hint: &str,
    value: &mut String,
) -> egui::Response {
    singleline_sized(ui, hint, value, None, Some(hint), None)
}

#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
fn singleline_sized(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    reserve: Option<f32>,
    hint: Option<&str>,
    text_color: Option<egui::Color32>,
) -> egui::Response {
    let mut edit = egui::TextEdit::singleline(value);
    if let Some(reserve) = reserve {
        let desired =
            (ui.available_width() - reserve).max(sqyre_next_theme::Size::ScrollMin.points());
        edit = edit.desired_width(desired);
    }
    if let Some(hint) = hint {
        edit = edit.hint_text(hint);
    }
    if let Some(color) = text_color {
        edit = edit.text_color(color);
    }
    let response = ui.add(edit);
    super::labeled(&response, egui::WidgetType::TextEdit, true, label);
    response
}

/// Edit `value` over about `rows` lines, monospace. Returns whether
/// the text changed.
pub(crate) fn multiline(ui: &mut egui::Ui, label: &str, value: &mut String, rows: usize) -> bool {
    multiline_response(ui, label, value, rows).changed()
}

/// [`multiline`] returning its response: completion anchors its
/// popup to the editor, which needs the response (`fields.md`).
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn multiline_response(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    rows: usize,
) -> egui::Response {
    let response = ui.add(
        egui::TextEdit::multiline(value)
            .desired_rows(rows)
            .font(egui::TextStyle::Monospace),
    );
    super::labeled(&response, egui::WidgetType::TextEdit, true, label);
    response
}

/// [`singleline_bounded`] with `{variable}` completion
/// (`fields.md`): bounded for a trailing widget, completing as
/// [`singleline_with_var_completion`]. Returns whether the text
/// changed (typed or picked).
pub(crate) fn singleline_bounded_with_var_completion(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    reserve: f32,
    known: &[String],
) -> bool {
    let response = singleline_sized(ui, label, value, Some(reserve), None, None);
    let completed = super::var_completion_menu(ui, &response, value, known);
    response.changed() || completed
}

/// [`singleline_bounded`] with its text tinted (an Image Search
/// target row's include/exclude tint, `action-tree.md`).
/// Returns whether the text changed.
pub(crate) fn singleline_bounded_tinted(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    reserve: f32,
    text_color: egui::Color32,
) -> bool {
    singleline_sized(ui, label, value, Some(reserve), None, Some(text_color)).changed()
}

/// [`singleline_response`] with `{variable}` completion
/// (`fields.md`): while the value ends in an unfinished `{…`,
/// its matching known names hang below the editor as a menu;
/// picking one replaces just that token. Returns whether the
/// text changed (typed or picked).
pub(crate) fn singleline_with_var_completion(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    known: &[String],
) -> bool {
    let response = singleline_response(ui, label, value);
    let completed = super::var_completion_menu(ui, &response, value, known);
    response.changed() || completed
}

/// [`multiline_response`] with `@` completion (`fields.md`):
/// while the value ends in an unfinished `@…`, its matching
/// known names hang below the editor; picking one replaces just
/// that token with `@name`. Returns whether it changed.
pub(crate) fn multiline_with_at_completion(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    rows: usize,
    known: &[String],
) -> bool {
    let response = multiline_response(ui, label, value, rows);
    let completed = super::at_completion_menu(ui, &response, value, known);
    response.changed() || completed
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
