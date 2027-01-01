//! Text entry on one line; [`super::multiline`] has the boxes of several.
//! The label is the AccessKit name, so headless queries find the field
//! exactly as a screen reader does.

use std::ops::Range;

use egui::text::{ByteIndex, CCursor, CCursorRange, TextFormat};
use egui::text_selection::text_cursor_state::{
    byte_index_from_char_index, char_index_from_byte_index,
};
use sqyre_domain::{varref, NameKey, TagName};
use sqyre_theme::{Color, Radius, Theme};

use super::combo::{completion_menu, var_completion, CompletionKeys};
use super::drawn::{Pen, Points};
use super::pill::chip_fill;
use super::temp::{set_temp_state, temp_state};
use crate::shell::to_egui_color;

/// Edit `value` in one line, in a box of its own. `label` names the
/// entry for assistive tech; the visible label is drawn by the
/// caller. A field's editor stands frameless in its pair instead
/// ([`singleline_bounded_frameless_response`]).
pub(crate) fn singleline_response(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
) -> egui::Response {
    singleline_sized(ui, label, value, 0.0, None, None, true)
}

/// A bounded frameless editor, for an editor inside a bordered
/// pair ([`super::pair_frame`]): it fills its
/// allocation minus the `reserve` for its trailing icons, and
/// the pair's frame owns the fill and stroke, so the editor paints
/// none of its own. Returns the response so a GoTo can put the
/// keyboard in it.
pub(crate) fn singleline_bounded_frameless_response(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    reserve: f32,
) -> egui::Response {
    singleline_sized(ui, label, value, reserve, None, None, false)
}

/// What happened to a one-line entry this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextEntry {
    /// The text changed.
    pub changed: bool,
    /// Enter was pressed in the box, which gives up the keyboard.
    pub submitted: bool,
}

/// [`singleline_bounded_frameless_response`] for a name, with the button that
/// adds an emoji after it, also telling when Enter
/// submits the text. With `take_keys` it takes the keyboard, all its text
/// selected, and scrolls into view.
pub(crate) fn name_entry(
    ui: &mut egui::Ui,
    theme: &Theme,
    label: &str,
    value: &mut String,
    take_keys: bool,
) -> TextEntry {
    let reserve = super::bare_icon_width(ui);
    let mut response = singleline_sized(ui, label, value, reserve, None, None, false);
    if take_keys {
        response.request_focus();
        response.scroll_to_me(None);
        select_all(ui.ctx(), &response, value);
    }
    super::emoji_button(ui, theme, &mut response, value);
    TextEntry {
        changed: response.changed(),
        submitted: response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)),
    }
}

/// The variables an editor knows, whose references it shows as chips
/// (`fields.md`).
#[derive(Clone, Copy)]
pub(crate) struct Variables<'a> {
    pub names: &'a [String],
    pub theme: &'a Theme,
}

/// [`singleline_bounded_frameless_response`] whose `{variable}` references are
/// chips, offering the known ones for an unfinished `{…` at the text cursor,
/// or at the end while there is none. Picking one changes it.
pub(crate) fn singleline_bounded_frameless_with_var_completion(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    reserve: f32,
    variables: Variables<'_>,
) -> egui::Response {
    let open = ui.next_auto_id().with("var-completion-open");
    // Taken before the editor, where they would move the text cursor or
    // give up the keyboard.
    let keys = if temp_state(ui.ctx(), open) {
        CompletionKeys::take(ui)
    } else {
        CompletionKeys::default()
    };
    let mut response = singleline_sized(ui, label, value, reserve, None, Some(variables), false);
    let selected = selection_or_end(ui.ctx(), response.id, value);
    let offer = selected
        .is_empty()
        .then(|| var_completion(value, selected.end, variables.names))
        .flatten();
    set_temp_state(ui.ctx(), open, offer.is_some());
    if let Some(offer) = offer {
        let tag = "var-completion";
        if let Some(end) = completion_menu(ui, &response, value, &offer, keys, tag) {
            picked_into(&mut response, value, end);
        }
    }
    response
}

/// What the entry box of a list offers while an entry is typed.
#[derive(Clone, Copy)]
pub(crate) enum Offers<'a> {
    /// Known tags the list does not hold yet.
    Tags(&'a [String]),
    /// Known tags, after a filter's sign.
    TagFilters(&'a [String]),
}

/// The entry box of a list shown as pills (`fields.md`): Enter, a
/// comma or leaving the box adds what was typed to `value`; `parse`
/// reads one trimmed entry (`None` for a blank one). An entry takes the
/// place of one that is the `same`. Returns whether `value` changed.
pub(crate) fn list_entry<T: PartialEq>(
    (ui, rest): (&mut egui::Ui, &mut crate::view::Rest<'_>),
    label: &str,
    hint: &str,
    value: &mut Vec<T>,
    offers: Offers<'_>,
    parse: impl Fn(&str) -> Option<T>,
    same: impl Fn(&T, &T) -> bool,
) -> (bool, egui::Response) {
    let id = ui.next_auto_id().with("list-entry");
    let mut text: String = temp_state(ui.ctx(), id);
    let response = singleline_sized(ui, label, &mut text, 0.0, Some(hint), None, false);
    let missing = |name: &str| {
        let new = parse(name);
        !new.is_some_and(|new| value.iter().any(|held| same(held, &new)))
    };
    let tag = |name: &str| TagName::new(name);
    let picked = match offers {
        Offers::Tags(known) => {
            let known = crate::RefOption::named(known);
            super::name_completion_menu(ui, rest, &response, &mut text, (0, &known), tag, missing)
        }
        Offers::TagFilters(known) => {
            let start = super::filter_tag_start(&text);
            let known = crate::RefOption::named(known);
            super::name_completion_menu(
                ui,
                rest,
                &response,
                &mut text,
                (start, &known),
                tag,
                |_| true,
            )
        }
    };
    let whole = picked || !response.has_focus();
    let unfinished = match text.rfind(',') {
        _ if whole => String::new(),
        Some(comma) => text[comma + 1..].to_string(),
        None => text.clone(),
    };
    let finished = &text[..text.len() - unfinished.len()];
    let mut changed = false;
    for entry in finished.split(',').filter_map(|part| parse(part.trim())) {
        match value.iter().position(|held| same(held, &entry)) {
            Some(at) if value[at] == entry => continue,
            Some(at) => value[at] = entry,
            None => value.push(entry),
        }
        changed = true;
    }
    if picked || (response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
        response.request_focus();
    }
    set_temp_state(ui.ctx(), id, unfinished);
    (changed, response)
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
    singleline_sized(ui, hint, value, reserve, Some(hint), None, false)
}

/// Select all of `value`, the text of the one-line `editor`.
pub(crate) fn select_all(ctx: &egui::Context, editor: &egui::Response, value: &str) {
    select(ctx, editor.id, value, 0..value.len());
}

/// What is selected in the editor `id` of `text`, in bytes.
pub(super) fn selection(ctx: &egui::Context, id: egui::Id, text: &str) -> Option<Range<usize>> {
    let state = egui::TextEdit::load_state(ctx, id)?;
    let [start, end] = state.cursor.char_range()?.sorted_cursors();
    let byte = |cursor: CCursor| byte_index_from_char_index(text, cursor.index).0;
    Some(byte(start)..byte(end))
}

/// [`selection`], or the end of `text` while the editor has no text cursor.
pub(super) fn selection_or_end(ctx: &egui::Context, id: egui::Id, text: &str) -> Range<usize> {
    selection(ctx, id, text).unwrap_or(text.len()..text.len())
}

/// What was picked in a popup of the one-line `editor` went into its text,
/// now `value`, and ends at byte `end`: the text cursor goes there, and the
/// editor has the keyboard again, which a click in the popup took.
pub(super) fn picked_into(editor: &mut egui::Response, value: &str, end: usize) {
    select(&editor.ctx, editor.id, value, end..end);
    editor.request_focus();
    editor.mark_changed();
}

/// Select `range`, in bytes, in the editor `id` of `text`.
pub(super) fn select(ctx: &egui::Context, id: egui::Id, text: &str, range: Range<usize>) {
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let cursor = |byte| CCursor::new(char_index_from_byte_index(text, ByteIndex(byte)));
    let range = CCursorRange::two(cursor(range.start), cursor(range.end));
    state.cursor.set_char_range(Some(range));
    state.store(ctx, id);
}

/// How wide a one-line editor is (`layout.md`): its allocation, less
/// `reserve` for what follows it. That is a pair's
/// ([`super::pair_frame`]) or a panel's width, both stable, never an
/// auto-sized container's alone. egui keeps the least an editor takes.
fn editor_width(ui: &egui::Ui, reserve: f32) -> f32 {
    ui.available_width() - reserve
}

/// The fill of the chip a run of an editor's text is, if it is one.
fn run_fill(run: &varref::Segment, variables: &Variables<'_>) -> Option<Color> {
    let name = NameKey::of(&run.name);
    let known = || variables.names.iter().any(|held| NameKey::of(held) == name);
    run.is_ref.then(|| chip_fill(variables.theme, known()))
}

/// The colour of an editor's text.
pub(super) fn editor_text_color(ui: &egui::Ui) -> egui::Color32 {
    let visuals = ui.visuals();
    let own = visuals.widgets.inactive.text_color();
    visuals.override_text_color.unwrap_or(own)
}

/// Who paints the chips behind an editor's text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Chips {
    /// The text does, itself.
    Filled,
    /// The editor does, under the text ([`chip_rects`]).
    Under,
}

/// Add `text` to `job` in the `plain` format, each reference in its chip's
/// colour.
pub(super) fn append_runs(
    job: &mut egui::text::LayoutJob,
    text: &str,
    plain: &TextFormat,
    variables: Option<&Variables<'_>>,
    chips: Chips,
) {
    for run in varref::segments(text) {
        let mut format = plain.clone();
        if let Some(fill) = variables.and_then(|variables| run_fill(&run, variables)) {
            format.color = to_egui_color(fill.readable_on());
            if chips == Chips::Filled {
                format.background = to_egui_color(fill);
            }
        }
        job.append(&run.text, 0.0, format);
    }
}

/// An editor's `text` on one line, each reference in its chip's colour.
fn chip_job(ui: &egui::Ui, text: &str, variables: Option<&Variables<'_>>) -> egui::text::LayoutJob {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let plain = TextFormat::simple(font, editor_text_color(ui));
    let mut job = egui::text::LayoutJob {
        break_on_newline: false,
        ..Default::default()
    };
    append_runs(&mut job, text, &plain, variables, Chips::Under);
    job
}

/// Where the chips of the references in `galley`, painted at `at`, lie.
fn chip_rects(
    galley: &egui::Galley,
    at: egui::Pos2,
    variables: &Variables<'_>,
) -> Vec<(egui::Rect, egui::Color32)> {
    let mut end = 0;
    let mut rects = Vec::new();
    for run in varref::segments(galley.text()) {
        let start = end;
        end += run.text.chars().count();
        if let Some(fill) = run_fill(&run, variables) {
            let edge = |index: usize| galley.pos_from_cursor(egui::text::CCursor::new(index));
            let rect = edge(start).union(edge(end)).translate(at.to_vec2());
            rects.push((rect, to_egui_color(fill)));
        }
    }
    rects
}

/// The editor being typed in, as it was last shown.
#[derive(Clone, Copy)]
struct TypedIn {
    editor: egui::Id,
    /// What it scrolls in.
    room: egui::Rect,
    /// The text cursor, from the editor's corner.
    cursor: egui::Rect,
}

/// Keep the editor being typed in in view when the room it scrolls in
/// changes, as when Android's keyboard opens (`layout.md`).
pub(super) fn keep_in_view(ui: &egui::Ui, response: &egui::Response) {
    if !response.has_focus() {
        return;
    }
    let key = egui::Id::unique("typed-in-editor");
    let last: Option<TypedIn> = temp_state(ui.ctx(), key);
    let last = last.filter(|last| last.editor == response.id);
    let corner = response.rect.min.to_vec2();
    let whole = response.rect.translate(-corner);
    let cursor = match ui.output(|output| output.ime) {
        Some(shown) => shown.cursor_rect.translate(-corner),
        None => {
            // egui reports no editor for one scrolled out of sight, and
            // the window layer then closes the keyboard being typed on.
            let editor = egui::output::IMEOutput {
                purpose: egui::IMEPurpose::Normal,
                rect: response.rect,
                cursor_rect: response.rect,
                should_interrupt_composition: false,
            };
            ui.output_mut(|output| output.ime = Some(editor));
            last.map_or(whole, |last| last.cursor)
        }
    };
    let now = TypedIn {
        editor: response.id,
        room: ui.clip_rect(),
        cursor,
    };
    set_temp_state(ui.ctx(), key, Some(now));
    if last.is_some_and(|last| last.room != now.room) {
        // In one too tall for the room, the cursor is what is typed at.
        let too_tall = whole.height() > now.room.height();
        let shown = if too_tall { cursor } else { whole };
        ui.scroll_to_rect(shown.translate(corner), None);
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
fn singleline_sized(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    reserve: f32,
    hint: Option<&str>,
    variables: Option<Variables<'_>>,
    framed: bool,
) -> egui::Response {
    let desired = editor_width(ui, reserve);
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
    let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _: f32| {
        let job = chip_job(ui, text.as_str(), variables.as_ref());
        ui.ctx().fonts_mut(|fonts| fonts.layout_job(job))
    };
    let chips = variables.is_some();
    if chips {
        edit = edit.layouter(&mut layouter);
    }
    // The chips lie under the text, whose place the editor decides.
    let held = chips.then(|| Pen::new(ui.painter()).hold_place());
    let output = edit.show(ui);
    if let (Some(held), Some(variables)) = (held, &variables) {
        let clipped = ui.painter().with_clip_rect(output.text_clip_rect);
        let rects = chip_rects(&output.galley, output.galley_pos, variables);
        Pen::new(&clipped).fill_behind(held, rects, Points::from(Radius::Xs));
    }
    let response = output.response.response;
    super::labeled(&response, egui::Role::TextInput, true, label);
    keep_in_view(ui, &response);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each reference typed in an editor has a chip behind it, in the
    /// colour of a known or an unknown variable (`fields.md`).
    #[test]
    fn an_editors_references_have_chips() {
        let theme = Theme::brand();
        let names = ["score".to_string()];
        let variables = Variables {
            names: &names,
            theme: &theme,
        };
        let mut rects = Vec::new();
        egui::Context::default()
            .run_ui(egui::RawInput::default(), |ui| {
                let job = chip_job(ui, "{SCORE} + {gone}", Some(&variables));
                let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
                rects = chip_rects(&galley, egui::Pos2::ZERO, &variables);
            })
            .drop_without_applying_deltas();
        let [(score, known), (gone, unknown)] = rects.as_slice() else {
            panic!("a chip for each reference, got {rects:?}");
        };
        assert_eq!(*known, to_egui_color(chip_fill(&theme, true)));
        assert_eq!(*unknown, to_egui_color(chip_fill(&theme, false)));
        assert!(score.is_positive() && score.right() < gone.left());
    }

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
                    super::super::singleline_bounded_frameless_response(ui, "paired", v, 30.0);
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
                                super::super::singleline_bounded_frameless_response(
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

    /// A one-line entry box fills its pair but for its buttons' room,
    /// whatever it holds (`layout.md`).
    #[test]
    fn an_entry_box_fills_its_pair() {
        let theme = sqyre_theme::Theme::brand();
        let ctx = egui::Context::default();
        crate::shell::install(&ctx, &theme);
        let measure = |text: &str| {
            let mut value = text.to_string();
            let mut widths = (0.0, 0.0);
            ctx.run_ui(egui::RawInput::default(), |ui| {
                let reserve = super::super::bare_icon_width(ui) * 2.0;
                widths = super::super::pair_frame(ui, &theme, |ui| {
                    let room = ui.available_width() - reserve;
                    let editor =
                        singleline_sized(ui, "box", &mut value, reserve, None, None, false);
                    (editor.rect.width(), room)
                })
                .inner;
            })
            .drop_without_applying_deltas();
            widths
        };
        let empty = measure("");
        assert!((empty.0 - empty.1).abs() < 1.0, "{empty:?}");
        for text in ["ab", "Game~Inventory~Slots", &"long text ".repeat(40)] {
            assert_eq!(measure(text), empty, "{text:?}");
        }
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

    /// A pair is as tall as a control and its frame's two lines, at
    /// every density: the frame adds no padding above or below
    /// (`layout.md`).
    #[test]
    fn a_pair_is_a_control_and_its_frame_lines_tall() {
        use sqyre_theme::{Density, Palette, Theme};

        for (density, tall) in [
            (Density::Compact, 24.0),
            (Density::Normal, 28.0),
            (Density::Spacious, 32.0),
        ] {
            let theme = Theme::new(Palette::brand(), 14.0, 0.0, density);
            let ctx = egui::Context::default();
            crate::shell::install(&ctx, &theme);
            let mut value = "some text".to_string();
            let mut heights = (0.0, 0.0);
            for _ in 0..2 {
                ctx.run_ui(egui::RawInput::default(), |ui| {
                    let pair = super::super::pair_frame(ui, &theme, |ui| {
                        crate::layout::centred_row(ui, |ui| {
                            super::super::row_separator(ui, &theme);
                            super::singleline_frameless_hinted_response(
                                ui, "paired", &mut value, 0.0,
                            );
                        });
                    });
                    heights = (pair.response.rect.height(), super::super::pair_height(ui));
                })
                .drop_without_applying_deltas();
            }
            assert_eq!(heights, (tall, tall), "{density:?}: drawn, reserved");
        }
    }
}
