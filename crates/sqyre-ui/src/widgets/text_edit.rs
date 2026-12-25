//! Text entry, single- and multi-line. The label is the AccessKit
//! name, so headless queries find the field exactly as a screen
//! reader does.

use sqyre_theme::{Line, Size};

use super::temp::{set_temp_state, temp_state};

/// How wide a one-line editor stands (`layout.md`).
#[derive(Clone, Copy)]
enum Width {
    /// The theme's widest editor.
    Widest,
    /// Its allocation, less this much for what follows it.
    Fill(f32),
    /// Its text, up to what [`Width::Fill`] would take.
    Hug(f32),
}

/// Edit `value` in one line, in a box of its own. `label` names the
/// entry for assistive tech; the visible label is drawn by the
/// caller. A field's editor stands frameless in its pair instead
/// ([`singleline_bounded_frameless`]).
pub(crate) fn singleline_response(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
) -> egui::Response {
    singleline_sized(ui, label, value, Width::Widest, None, None, true)
}

/// A bounded frameless editor, for an editor inside a bordered
/// pair ([`super::pair_frame`]): it is as wide as its text, up to
/// its allocation minus the `reserve` for its trailing icons, and
/// the pair's frame owns the fill and stroke, so the editor paints
/// none of its own.
pub(crate) fn singleline_bounded_frameless(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    reserve: f32,
) -> bool {
    singleline_sized(ui, label, value, Width::Hug(reserve), None, None, false).changed()
}

/// What happened to a one-line entry this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextEntry {
    /// The text changed.
    pub changed: bool,
    /// Enter was pressed in the box, which gives up the keyboard.
    pub submitted: bool,
}

/// [`singleline_bounded_frameless`], also telling when Enter
/// submits the text.
pub(crate) fn singleline_bounded_frameless_entry(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    reserve: f32,
) -> TextEntry {
    let response = singleline_sized(ui, label, value, Width::Hug(reserve), None, None, false);
    TextEntry {
        changed: response.changed(),
        submitted: response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)),
    }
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
    let response = singleline_sized(ui, label, value, Width::Hug(reserve), None, None, false);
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
        Width::Hug(reserve),
        None,
        Some(text_color),
        false,
    )
    .changed()
}

/// The entry box of a list shown as pills (`fields.md`): Enter, a
/// comma or leaving the box adds what was typed to `value`; `parse`
/// reads one trimmed entry (`None` for a blank one). Returns whether
/// one was added.
pub(crate) fn list_entry<T: PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Vec<T>,
    parse: impl Fn(&str) -> Option<T>,
) -> bool {
    let before = value.len();
    let id = ui.next_auto_id().with("list-entry");
    let mut text: String = temp_state(ui.ctx(), id);
    let hint = Some("Add tag\u{2026}");
    let response = singleline_sized(ui, label, &mut text, Width::Hug(0.0), hint, None, false);
    let left = response.lost_focus();
    let unfinished = if response.has_focus() {
        text.rsplit(',').next().unwrap_or_default().to_string()
    } else {
        String::new()
    };
    if left || text.contains(',') {
        let finished = &text[..text.len() - unfinished.len()];
        for entry in finished.split(',').filter_map(|part| parse(part.trim())) {
            if !value.contains(&entry) {
                value.push(entry);
            }
        }
    }
    if left && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        response.request_focus();
    }
    set_temp_state(ui.ctx(), id, unfinished);
    value.len() != before
}

/// A frameless single-line editor returning its response, for a
/// search field inside its bordered pair: `hint` shows while
/// empty and stays the accessible name (`surfaces.md`). It fills
/// its pair, so typing never resizes the field (`layout.md`).
pub(crate) fn singleline_frameless_hinted_response(
    ui: &mut egui::Ui,
    hint: &str,
    value: &mut String,
    reserve: f32,
) -> egui::Response {
    singleline_sized(
        ui,
        hint,
        value,
        Width::Fill(reserve),
        Some(hint),
        None,
        false,
    )
}

/// The width `width` gives a one-line editor holding `value`.
fn editor_width(ui: &egui::Ui, width: Width, value: &str, hint: Option<&str>) -> f32 {
    let (Width::Fill(reserve) | Width::Hug(reserve)) = width else {
        return ui.spacing().text_edit_width;
    };
    // The room derives from this editor's allocation — a pair's
    // capped allocation ([`super::pair_frame`]) or a panel's width,
    // both stable — never from an auto-sized container alone
    // (`layout.md`).
    let room = (ui.available_width() - reserve).max(Size::ScrollMin.points());
    if matches!(width, Width::Fill(_)) {
        return room;
    }
    let shown = if value.is_empty() {
        hint.unwrap_or_default()
    } else {
        value
    };
    let font = egui::TextStyle::Body.resolve(ui.style());
    let text = super::drawn::Measured::text(ui, shown, font, ui.visuals().text_color());
    // The box's own padding, and the cursor after the last letter.
    let around = ui.spacing().button_padding.x * 2.0 + Line::Focus.width();
    (text.width().get() + around)
        .max(Size::EditorMin.points())
        .max(crate::layout::fill_width(ui) - reserve)
        .min(room)
}

#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
fn singleline_sized(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    width: Width,
    hint: Option<&str>,
    text_color: Option<egui::Color32>,
    framed: bool,
) -> egui::Response {
    let desired = editor_width(ui, width, value, hint);
    // The text sits at the editor's vertical centre (`layout.md`).
    let mut edit = egui::TextEdit::singleline(value)
        .align(egui::Align2::LEFT_CENTER)
        .desired_width(desired);
    if !framed {
        // The pair's frame owns the chrome.
        edit = edit.frame(egui::Frame::NONE);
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
    /// (`layout.md`). An editor's width comes from its text, capped
    /// at the theme's widest editor, so its container settles.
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

    /// A one-line entry box is as wide as its text, between the
    /// theme's smallest and widest editors, inside its pair
    /// (`layout.md`).
    #[test]
    fn an_entry_box_is_as_wide_as_its_text() {
        let theme = sqyre_theme::Theme::brand();
        let ctx = egui::Context::default();
        crate::shell::install(&ctx, &theme);
        let measure = |text: &str| {
            let mut value = text.to_string();
            let mut widths = (0.0, 0.0, 0.0);
            ctx.run_ui(egui::RawInput::default(), |ui| {
                let font = egui::TextStyle::Body.resolve(ui.style());
                let color = ui.visuals().text_color();
                let text = crate::widgets::drawn::Measured::text(ui, text, font, color);
                // The pair's own room for its two icon buttons.
                let reserve = super::super::bare_icon_width(ui) * 2.0;
                let width = super::Width::Hug(reserve);
                let editor = super::super::pair_frame(ui, &theme, |ui| {
                    super::singleline_sized(ui, "box", &mut value, width, None, None, false)
                })
                .inner;
                widths = (
                    editor.rect.width(),
                    text.width().get(),
                    ui.spacing().text_edit_width,
                );
            })
            .drop_without_applying_deltas();
            widths
        };
        let smallest = sqyre_theme::Size::EditorMin.points();
        let (empty, ..) = measure("");
        assert!((empty - smallest).abs() < 1.0, "empty: {empty}");
        let (short, ..) = measure("ab");
        assert!((short - smallest).abs() < 1.0, "short: {short}");
        let (fits, text, widest) = measure("Game~Inventory~Slots");
        assert!(
            fits > text && fits < text + smallest / 2.0 && fits < widest,
            "the box hugs its text: {fits} vs {text}"
        );
        // The widest box gives up only the pair's own padding.
        let edge = theme.space(sqyre_theme::Space::Sm) + sqyre_theme::Line::Hairline.width();
        let (long, _, widest) = measure(&"long text ".repeat(40));
        assert!(
            (long - (widest - edge * 2.0)).abs() < 1.0,
            "long: {long} vs {widest}"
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
