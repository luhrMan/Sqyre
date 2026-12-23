//! Text entry, single- and multi-line. The label is the AccessKit
//! name, so headless queries find the field exactly as a screen
//! reader does.

/// Edit `value` in one line. `label` names the field for assistive
/// tech; the visible label is drawn by the caller. Returns whether
/// the text changed.
pub(crate) fn singleline(ui: &mut egui::Ui, label: &str, value: &mut String) -> bool {
    singleline_sized(ui, label, value, None, None, None, true).changed()
}

/// [`singleline`] returning its response: completion anchors its
/// popup to the editor, which needs the response (`fields.md`).
pub(crate) fn singleline_response(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
) -> egui::Response {
    singleline_sized(ui, label, value, None, None, None, true)
}

/// A bounded frameless editor, for an editor inside a bordered
/// pair ([`super::pair_frame`]): it takes its allocation minus
/// the `reserve` for its trailing icons (floored at the theme's
/// smallest editor pane), and the pair's frame owns the fill
/// and stroke, so the editor paints none of its own.
pub(crate) fn singleline_bounded_frameless(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    reserve: f32,
) -> bool {
    singleline_sized(ui, label, value, Some(reserve), None, None, false).changed()
}

/// [`singleline_bounded_frameless`] with `{variable}`
/// completion, for a colour field inside its pair.
pub(crate) fn singleline_bounded_frameless_with_var_completion(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    reserve: f32,
    known: &[String],
) -> bool {
    let response = singleline_sized(ui, label, value, Some(reserve), None, None, false);
    let completed = super::var_completion_menu(ui, &response, value, known);
    response.changed() || completed
}

/// [`singleline_bounded_frameless`] with its text tinted (an
/// Image Search target row's include/exclude tint inside its
/// pair).
pub(crate) fn singleline_bounded_frameless_tinted(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    reserve: f32,
    text_color: egui::Color32,
) -> bool {
    singleline_sized(
        ui,
        label,
        value,
        Some(reserve),
        None,
        Some(text_color),
        false,
    )
    .changed()
}

/// A frameless single-line editor returning its response, for a
/// search field inside its bordered pair: `hint` shows while
/// empty and stays the accessible name (`surfaces.md`).
pub(crate) fn singleline_frameless_hinted_response(
    ui: &mut egui::Ui,
    hint: &str,
    value: &mut String,
    reserve: f32,
) -> egui::Response {
    singleline_sized(ui, hint, value, Some(reserve), Some(hint), None, false)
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
    framed: bool,
) -> egui::Response {
    let mut edit = egui::TextEdit::singleline(value);
    if !framed {
        // The pair's frame owns the chrome; the text sits at the
        // editor's vertical centre (`layout.md`).
        edit = edit
            .frame(egui::Frame::NONE)
            .align(egui::Align2::LEFT_CENTER);
    }
    if let Some(reserve) = reserve {
        // The width derives from this editor's allocation —
        // a pair's capped allocation ([`super::pair_frame`]) or
        // a panel's width, both stable — never from an
        // auto-sized container alone (`layout.md`).
        let desired = (ui.available_width() - reserve).max(sqyre_theme::Size::ScrollMin.points());
        edit = edit.desired_width(desired);
    }
    if let Some(hint) = hint {
        edit = edit.hint_text(hint);
    }
    if let Some(color) = text_color {
        edit = edit.text_color(color);
    }
    let response = ui.add(edit);
    super::labeled(&response, egui::Role::TextInput, true, label);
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
    super::labeled(&response, egui::Role::TextInput, true, label);
    response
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
    super::labeled(&response, egui::Role::TextInput, false, label);
}

#[cfg(test)]
mod tests {

    #[expect(
        clippy::disallowed_methods,
        reason = "the regression probe measures a raw auto-sized window (widgets/ is a permitted site)"
    )]
    fn window_widths(mut paint: impl FnMut(&mut egui::Ui, &mut String)) -> Vec<f32> {
        let ctx = egui::Context::default();
        let mut value = String::new();
        let mut widths = Vec::new();
        for _ in 0..15 {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                if let Some(resp) = egui::Window::new("probe").show(ui.ctx(), |ui| {
                    paint(ui, &mut value);
                }) {
                    widths.push(resp.response.rect.width());
                }
            })
            .drop_without_applying_deltas();
        }
        widths
    }

    /// An editor whose width derives from its container alone
    /// feeds back frame after frame inside auto-sized windows
    /// and modals — growing or shrinking without end
    /// (`layout.md`). Bounded and paired editors cap at the
    /// theme's widest editor, so their containers settle.
    #[expect(
        clippy::disallowed_methods,
        reason = "the regression probe measures a raw auto-sized modal (widgets/ is a permitted site)"
    )]
    #[test]
    fn bounded_editors_settle_in_auto_sized_containers() {
        let theme = sqyre_theme::Theme::brand();
        let paired = window_widths(|ui, v| {
            super::super::pair_frame(ui, &theme, |ui| {
                crate::layout::centred_row(ui, |ui| {
                    super::super::singleline_bounded_frameless(ui, "paired", v, 30.0);
                });
            });
        });
        assert!(
            paired.windows(2).all(|w| w[0] == w[1]),
            "paired editor width settled: {paired:?}"
        );

        let ctx = egui::Context::default();
        let mut value = String::new();
        let mut modal_widths = Vec::new();
        for _ in 0..15 {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                let resp =
                    egui::Modal::new(ui.make_persistent_id("probe-modal")).show(ui.ctx(), |ui| {
                        super::super::pair_frame(ui, &theme, |ui| {
                            crate::layout::centred_row(ui, |ui| {
                                super::super::singleline_bounded_frameless(
                                    ui, "paired", &mut value, 30.0,
                                );
                            });
                        });
                    });
                modal_widths.push(resp.response.rect.width());
            })
            .drop_without_applying_deltas();
        }
        let settled = &modal_widths[modal_widths.len() - 5..];
        assert!(
            settled.windows(2).all(|w| w[0] == w[1]),
            "modal width settled: {modal_widths:?}"
        );
    }

    /// A pair's frameless editor centres its text in the editor
    /// box (`layout.md`).
    #[test]
    fn a_pair_editors_text_sits_at_its_vertical_centre() {
        let theme = sqyre_theme::Theme::brand();
        let ctx = egui::Context::default();
        crate::shell::install(&ctx, &theme);
        let mut value = "some text".to_string();
        let mut editor = egui::Rect::NOTHING;
        let mut text = None;
        for _ in 0..2 {
            let output = ctx.run_ui(egui::RawInput::default(), |ui| {
                super::super::pair_frame(ui, &theme, |ui| {
                    crate::layout::centred_row(ui, |ui| {
                        let response = super::singleline_frameless_hinted_response(
                            ui, "paired", &mut value, 0.0,
                        );
                        editor = response.rect;
                    });
                });
            });
            text = output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(shape) if shape.galley.text() == "some text" => {
                        Some(shape.visual_bounding_rect())
                    }
                    _ => None,
                });
            output.drop_without_applying_deltas();
        }
        let text = text.expect("the editor paints its text");
        let text_centre = text.center().y;
        let editor_centre = editor.center().y;
        assert!(
            (text_centre - editor_centre).abs() < 2.0,
            "the text sits at the editor's vertical centre: text {text:?} vs editor {editor:?}"
        );
    }
}
