//! Text entry, single- and multi-line. The label is the AccessKit
//! name, so headless queries find the field exactly as a screen
//! reader does.

use sqyre_domain::{varref, NameKey, TagName};
use sqyre_theme::{Color, Line, Radius, Size, Theme};

use super::drawn::{Pen, Points};
use super::pill::chip_fill;
use super::temp::{set_temp_state, temp_state};
use crate::shell::to_egui_color;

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
/// submits the text. With `take_keys` it takes the keyboard, all its text
/// selected, and scrolls into view.
pub(crate) fn singleline_bounded_frameless_entry(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    take_keys: bool,
) -> TextEntry {
    let response = singleline_sized(ui, label, value, Width::Hug(0.0), None, None, false);
    if take_keys {
        response.request_focus();
        response.scroll_to_me(None);
        select_all(ui.ctx(), &response, value);
    }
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

/// [`singleline_bounded_frameless`] whose `{variable}` references are
/// chips, offering the known ones after a `{`. Picking one changes it.
pub(crate) fn singleline_bounded_frameless_with_var_completion(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    reserve: f32,
    variables: Variables<'_>,
) -> egui::Response {
    let width = Width::Hug(reserve);
    let mut response = singleline_sized(ui, label, value, width, None, Some(variables), false);
    let picked = super::var_completion_menu(ui, &response, value, variables.names);
    if picked {
        response.mark_changed();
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
    /// The known variables after a `{`, else the known items the list does
    /// not hold yet. A comma is part of the entry.
    Items(Variables<'a>, &'a [String]),
}

/// The entry box of a list shown as pills (`fields.md`): Enter, a
/// comma or leaving the box adds what was typed to `value`; `parse`
/// reads one trimmed entry (`None` for a blank one). An entry takes the
/// place of one that is the `same`. Returns whether `value` changed.
pub(crate) fn list_entry<T: PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    value: &mut Vec<T>,
    offers: Offers<'_>,
    parse: impl Fn(&str) -> Option<T>,
    same: impl Fn(&T, &T) -> bool,
) -> bool {
    let id = ui.next_auto_id().with("list-entry");
    let mut text: String = temp_state(ui.ctx(), id);
    let (variables, commas) = match offers {
        Offers::Items(variables, _) => (Some(variables), false),
        Offers::Tags(_) | Offers::TagFilters(_) => (None, true),
    };
    let width = Width::Hug(0.0);
    let response = singleline_sized(ui, label, &mut text, width, Some(hint), variables, false);
    let missing = |name: &str| {
        let new = parse(name);
        !new.is_some_and(|new| value.iter().any(|held| same(held, &new)))
    };
    let tag = |name: &str| TagName::new(name);
    let picked = match offers {
        Offers::Tags(known) => {
            super::name_completion_menu(ui, &response, &mut text, 0, known, tag, missing)
        }
        Offers::TagFilters(known) => {
            let start = super::filter_tag_start(&text);
            super::name_completion_menu(ui, &response, &mut text, start, known, tag, |_| true)
        }
        Offers::Items(variables, items) => {
            let key = NameKey::of;
            super::name_completion_menu(ui, &response, &mut text, 0, items, key, missing)
                || super::var_completion_menu(ui, &response, &mut text, variables.names)
        }
    };
    let whole = picked || !response.has_focus();
    let unfinished = match text.rfind(',').filter(|_| commas) {
        _ if whole => String::new(),
        Some(comma) => text[comma + 1..].to_string(),
        None => text.clone(),
    };
    let finished = &text[..text.len() - unfinished.len()];
    let parts: Vec<&str> = if commas {
        finished.split(',').collect()
    } else {
        vec![finished]
    };
    let mut changed = false;
    for entry in parts.into_iter().filter_map(|part| parse(part.trim())) {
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
    changed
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

/// Select all of `value`, the text of the one-line `editor`.
pub(crate) fn select_all(ctx: &egui::Context, editor: &egui::Response, value: &str) {
    use egui::text::CCursorRange;
    let mut state = egui::TextEdit::load_state(ctx, editor.id).unwrap_or_default();
    let all = CCursorRange::select_all_str(value);
    state.cursor.set_char_range(Some(all));
    state.store(ctx, editor.id);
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
        .min(ui.spacing().text_edit_width)
        .max(crate::layout::fill_width(ui) - reserve)
        .min(room)
}

/// The fill of the chip a run of an editor's text is, if it is one.
fn run_fill(run: &varref::Segment, variables: &Variables<'_>) -> Option<Color> {
    let name = NameKey::of(&run.name);
    let known = || variables.names.iter().any(|held| NameKey::of(held) == name);
    run.is_ref.then(|| chip_fill(variables.theme, known()))
}

/// An editor's `text` on one line, each reference in its chip's colour.
fn chip_job(ui: &egui::Ui, text: &str, variables: Option<&Variables<'_>>) -> egui::text::LayoutJob {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let plain = ui.visuals().widgets.inactive.text_color();
    let plain = ui.visuals().override_text_color.unwrap_or(plain);
    let mut job = egui::text::LayoutJob {
        break_on_newline: false,
        ..Default::default()
    };
    for run in varref::segments(text) {
        let fill = variables.and_then(|variables| run_fill(&run, variables));
        let color = fill.map_or(plain, |fill| to_egui_color(fill.readable_on()));
        job.append(
            &run.text,
            0.0,
            egui::TextFormat::simple(font.clone(), color),
        );
    }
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
    width: Width,
    hint: Option<&str>,
    variables: Option<Variables<'_>>,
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
    keep_in_view(ui, &response);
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
    let picked = super::at_completion_menu(ui, &response, value, known);
    response.changed() || picked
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
        let (long, _, widest) = measure(&"long text ".repeat(40));
        assert!((long - widest).abs() < 1.0, "long: {long} vs {widest}");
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
