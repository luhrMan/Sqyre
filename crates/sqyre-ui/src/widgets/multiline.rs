//! Text boxes of several lines, as wide as what holds them
//! (`layout.md`). A line too long for one is broken to fit, or, with line
//! wrapping off, the box scrolls sideways.

use std::ops::Range;
use std::sync::Arc;

use egui::text::{ByteIndex, CCursor, LayoutJob};
use egui::text_selection::text_cursor_state::{
    byte_index_from_char_index, char_index_from_byte_index, is_word_char,
};
use sqyre_theme::{Line, Size, Space, Theme};

use super::combo::{
    brace_token, braced, suggestion_menu, unfinished_at_token, CompletionKeys, Offer,
};
use super::drawn::{Pen, Points};
use super::problem_mark::{mark_kind, small_mark};
use super::temp::{set_temp_state, temp_state};
use super::text_edit::{editor_text_color, keep_in_view, select, selection};
use crate::problem::ProblemMark;

/// What is wrong with one line of a text, counted from 0.
pub(crate) struct LineMark {
    pub(crate) line: usize,
    pub(crate) mark: ProblemMark,
}

/// What is wrong with the lines of a text.
#[derive(Clone, Copy, Default)]
pub(crate) struct LineMarks<'a> {
    pub(crate) marks: &'a [LineMark],
    /// The line the user is taken to in this frame.
    pub(crate) goes_to: Option<usize>,
}

/// How a text is laid out: its fonts and colours, not where its lines
/// break.
type Job<'a> = &'a dyn Fn(&egui::Ui, &str) -> LayoutJob;

/// How a box shows its text.
pub(super) struct Look<'a> {
    pub(super) theme: &'a Theme,
    /// How many lines it shows at least.
    pub(super) rows: usize,
    /// Whether it takes all the height left and scrolls its lines in it. If
    /// not, it is as tall as they are.
    pub(super) fills: bool,
    /// Whether its lines are numbered.
    pub(super) numbered: bool,
    /// Its colours, when it has any.
    pub(super) job: Option<Job<'a>>,
    /// The lines with a problem, in a box whose lines are numbered.
    pub(super) lines: LineMarks<'a>,
}

impl<'a> Look<'a> {
    pub(super) fn new(theme: &'a Theme, rows: usize) -> Self {
        Self {
            theme,
            rows,
            fills: false,
            numbered: false,
            job: None,
            lines: LineMarks::default(),
        }
    }

    /// `text` with its lines broken at `width`, or not at all.
    fn galley(&self, ui: &egui::Ui, text: &str, width: f32) -> Arc<egui::Galley> {
        let mut job = match self.job {
            Some(job) => job(ui, text),
            None => {
                let font = egui::TextStyle::Monospace.resolve(ui.style());
                let color = editor_text_color(ui);
                LayoutJob::simple(text.to_owned(), font, color, width)
            }
        };
        job.wrap.max_width = if self.theme.line_wrap() {
            width
        } else {
            f32::INFINITY
        };
        job.keep_trailing_whitespace = true;
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    }
}

/// The `known` names for an unfinished `@…` before byte `cursor`
/// (`fields.md`).
pub(super) fn at_offer(text: &str, cursor: usize, known: &[String]) -> Option<Offer> {
    let token = unfinished_at_token(&text[..cursor]);
    let token = token.map(|(start, query)| (start..cursor, query));
    Offer::names(token, known, |name| format!("@{name}"))
}

/// The `known` variables for an unfinished `{…` before byte `cursor`
/// (`fields.md`).
pub(super) fn brace_offer(text: &str, cursor: usize, known: &[String]) -> Option<Offer> {
    Offer::names(brace_token(text, cursor), known, braced)
}

/// Presses a box handles before its editor does, given its text and what is
/// selected. Returns what is selected after one was pressed.
type Keys<'a> = &'a dyn Fn(&egui::Ui, &mut String, Range<usize>) -> Option<Range<usize>>;

/// How a box helps with typing.
pub(super) struct Completes<'a> {
    /// What to offer in a text with the cursor at a byte.
    pub(super) offer: &'a dyn Fn(&str, usize) -> Option<Offer>,
    pub(super) keys: Option<Keys<'a>>,
}

/// What a box that completes keeps between frames.
#[derive(Clone, Copy, Default)]
struct Completing {
    /// Where the cursor was after the last key that typed: suggestions show
    /// only there, never for moving through the text.
    typed_at: Option<CCursor>,
    /// They showed in the last frame, so the arrows, Enter, Tab and Esc are
    /// theirs.
    open: bool,
    /// The suggestion Enter picks.
    selected: usize,
}

/// The presses of a frame that are for the suggestions.
#[derive(Default)]
struct MenuKeys {
    step: Option<i32>,
    pick: bool,
    close: bool,
}

impl MenuKeys {
    /// Take them before the editor sees them.
    fn take(ui: &egui::Ui) -> Self {
        let take = |key| ui.input_mut(|i| crate::view::take_key(&mut i.events, key));
        let CompletionKeys { step, pick } = CompletionKeys::take(ui);
        Self {
            step,
            pick: pick || take(egui::Key::Tab),
            close: take(egui::Key::Escape),
        }
    }
}

/// The box as it was shown.
struct Shown {
    response: egui::Response,
    galley: Arc<egui::Galley>,
    /// Where the text's corner is.
    corner: egui::Pos2,
    /// The text cursor, with nothing selected or at the end moved last.
    cursor: Option<CCursor>,
    /// Whether some of the text is selected.
    selects: bool,
    /// What shows of the box's inside.
    view: egui::Rect,
}

impl Shown {
    /// Where the text cursor is.
    fn cursor_rect(&self) -> Option<egui::Rect> {
        Some(self.rect_at(self.cursor?))
    }

    /// Where the first row of line `line` is, at the left of what shows.
    fn line_rect(&self, line: usize) -> Option<egui::Rect> {
        let row = &lines_of(&self.galley).nth(line)?[0];
        let corner = egui::pos2(self.view.left(), self.corner.y + row.pos.y);
        Some(egui::Rect::from_min_size(
            corner,
            egui::vec2(0.0, row.size.y),
        ))
    }

    /// Where a text cursor at `cursor` is.
    fn rect_at(&self, cursor: CCursor) -> egui::Rect {
        let at = self.galley.pos_from_cursor(cursor);
        at.translate(self.corner.to_vec2())
    }
}

/// The rows each line of a text is broken into.
fn lines_of(galley: &egui::Galley) -> impl Iterator<Item = &[egui::epaint::text::PlacedRow]> {
    galley.rows.split_inclusive(|row| row.ends_with_newline)
}

/// Shows the editor it is given in some way, such as with suggestions.
type ShowEditor<'a> =
    &'a mut dyn FnMut(&mut egui::Ui, egui::TextEdit<'_>) -> egui::text_edit::TextEditOutput;

/// Edit `value` over about `rows` lines, monospace. Returns whether
/// the text changed.
pub(crate) fn multiline(
    ui: &mut egui::Ui,
    theme: &Theme,
    label: &str,
    value: &mut String,
    rows: usize,
) -> bool {
    let shown = show_box(
        ui,
        label,
        value,
        &Look::new(theme, rows),
        &mut |ui, edit| edit.show(ui),
    );
    shown.response.changed()
}

/// Show `value` read-only over about `rows` lines, monospace.
pub(crate) fn multiline_view(
    ui: &mut egui::Ui,
    theme: &Theme,
    label: &str,
    value: &str,
    rows: usize,
) {
    let mut owned = value.to_string();
    let look = Look::new(theme, rows);
    show_box(ui, label, &mut owned, &look, &mut |ui, edit| {
        edit.interactive(false).show(ui)
    });
}

/// [`multiline`] with `@` completion (`fields.md`): while an unfinished
/// `@…` is typed, the known names it matches show by the box; picking one
/// replaces just that token with `@name`.
pub(crate) fn multiline_with_at_completion(
    ui: &mut egui::Ui,
    theme: &Theme,
    label: &str,
    value: &mut String,
    rows: usize,
    known: &[String],
) -> bool {
    let completes = Completes {
        offer: &|text, cursor| at_offer(text, cursor, known),
        keys: None,
    };
    completing(ui, label, value, &Look::new(theme, rows), &completes)
}

/// Edit `value` in a box that looks as `look` says and helps as `completes`
/// says. Returns whether it changed.
pub(super) fn completing(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    look: &Look<'_>,
    completes: &Completes<'_>,
) -> bool {
    let id = ui.next_auto_id().with("multiline");
    let key = id.with("completing");
    let mut state: Completing = temp_state(ui.ctx(), key);
    let pressed = if state.open {
        MenuKeys::take(ui)
    } else {
        MenuKeys::default()
    };
    let mut changed = false;
    if let (Some(keys), false) = (completes.keys, state.open) {
        if ui.memory(|memory| memory.has_focus(id)) {
            let selected = selection(ui.ctx(), id, value);
            if let Some(selected) = selected.and_then(|selected| keys(ui, value, selected)) {
                select(ui.ctx(), id, value, selected);
                changed = true;
            }
        }
    }

    if let Some(line) = look.lines.goes_to {
        let start = value.split_inclusive('\n').take(line).map(str::len).sum();
        select(ui.ctx(), id, value, start..start);
        ui.memory_mut(|memory| memory.request_focus(id));
    }

    let takes = |open: bool| egui::EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        tab: completes.keys.is_some() || open,
        escape: open,
    };
    let shown = show_box(ui, label, value, look, &mut |ui, edit| {
        edit.id(id).event_filter(takes(state.open)).show(ui)
    });
    let response = &shown.response;
    if response.changed() {
        state.typed_at = shown.cursor;
        state.selected = 0;
        changed = true;
    }
    let stays = if response.has_focus() {
        shown.cursor == state.typed_at && !shown.selects
    } else {
        // A click on a suggestion takes the keyboard in the frame it ends.
        state.open && response.lost_focus()
    };
    if pressed.close || !stays {
        state.typed_at = None;
    }

    let offer = state.typed_at.and_then(|cursor| {
        let cursor = byte_index_from_char_index(value, cursor.index).0;
        // Nothing inside a word.
        let next = value[cursor..].chars().next();
        let inside = next.is_some_and(is_word_char);
        let offer = (!inside).then(|| (completes.offer)(value, cursor));
        offer.flatten()
    });
    state.open = false;
    if let (Some(offer), Some(cursor)) = (offer, state.typed_at) {
        let len = offer.list.len();
        state.selected = super::list::kept_step(state.selected, pressed.step, len);
        let mut picked = pressed.pick.then_some(state.selected);
        if picked.is_none() {
            state.open = true;
            // One typed out of sight is scrolled to in the next frame.
            let at = shown.rect_at(cursor);
            let by = egui::Rect::from_min_max(shown.view.clamp(at.min), shown.view.clamp(at.max));
            let names = offer.list.iter().map(|one| one.label.as_str());
            let selected = (state.selected, pressed.step.is_some());
            picked = suggestion_menu(ui, key.with("menu"), response, by, names, selected);
        }
        if let Some(picked) = picked {
            let after = offer.put(value, picked);
            select(ui.ctx(), id, value, after..after);
            response.request_focus();
            let after = CCursor::new(char_index_from_byte_index(value, ByteIndex(after)));
            state = Completing {
                typed_at: offer.list[picked].goes_on.then_some(after),
                ..Completing::default()
            };
            changed = true;
            // The new text shows in the next frame.
            ui.ctx().request_repaint();
        }
    }
    // The keys of the next frame are the menu's from its start.
    ui.memory_mut(|memory| memory.set_focus_lock_filter(id, takes(state.open)));
    set_temp_state(ui.ctx(), key, state);
    changed
}

/// A text box in its frame, over the whole width there is. `show` shows its
/// editor.
fn show_box(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    look: &Look<'_>,
    show: ShowEditor<'_>,
) -> Shown {
    let theme = look.theme;
    let pad = theme.space(Space::Sm);
    let numbers = if look.numbered {
        numbers_width(ui, value) + pad * 2.0
    } else {
        0.0
    };
    let visuals = &ui.visuals().widgets.inactive;
    let mut margin = egui::Margin::same(pad as i8);
    if look.numbered {
        margin.left = 0;
    }
    let mut frame = egui::Frame::new()
        .inner_margin(margin)
        .fill(ui.visuals().text_edit_bg_color())
        .stroke(visuals.bg_stroke)
        .corner_radius(visuals.corner_radius)
        .begin(ui);
    let shown = {
        let ui = &mut frame.content_ui;
        let mut room = ui.available_rect_before_wrap();
        room.min.x += numbers;
        let mut beside = ui.new_child(egui::UiBuilder::new().max_rect(room));
        let shown = scrolled_editor(&mut beside, value, look, show);
        let mut used = beside.min_rect();
        used.min.x -= numbers;
        ui.advance_cursor_after_rect(used);
        if look.numbered {
            paint_numbers(ui, look, &shown, used, numbers);
        }
        shown
    };
    let response = &shown.response;
    let interactive = response.sense.interactive();
    // A thicker line while it is typed in takes no more room.
    let at_rest = frame.frame;
    frame.frame.stroke = if response.has_focus() {
        ui.visuals().selection.stroke
    } else if interactive {
        ui.style().interact(response).bg_stroke
    } else {
        ui.visuals().widgets.inactive.bg_stroke
    };
    frame.paint(ui);
    frame.frame = at_rest;
    frame.allocate_space(ui);
    super::labeled(response, egui::Role::TextInput, interactive, label);
    if !look.fills {
        // What holds the box scrolls to it; one that fills its room scrolls
        // itself.
        keep_in_view(ui, response);
    }
    shown
}

/// The editor of a box, in the scroll area it needs: down in one that fills
/// its room, sideways in one whose lines are not broken.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
fn scrolled_editor(
    ui: &mut egui::Ui,
    value: &mut String,
    look: &Look<'_>,
    show: ShowEditor<'_>,
) -> Shown {
    let wraps = look.theme.line_wrap();
    let line = ui.text_style_height(&egui::TextStyle::Monospace);
    let mut rows = look.rows;
    if look.fills {
        let bar = if wraps {
            0.0
        } else {
            ui.spacing().scroll.allocated_width()
        };
        let fit = ((ui.available_height() - bar) / line).floor();
        rows = rows.max(fit.max(0.0) as usize);
    }
    let mut edit = |ui: &mut egui::Ui| {
        let mut width = ui.available_width();
        if !wraps {
            // With room for the cursor after the longest line.
            width = width.max(look.galley(ui, value, width).size().x + line);
        }
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, width: f32| {
            look.galley(ui, text.as_str(), width)
        };
        let editor = egui::TextEdit::multiline(value)
            .font(egui::TextStyle::Monospace)
            .frame(egui::Frame::NONE)
            .desired_width(width)
            .min_size(egui::vec2(width, 0.0))
            .desired_rows(rows)
            .layouter(&mut layouter);
        let output = show(ui, editor);
        let shown = Shown {
            response: output.response.response,
            galley: output.galley,
            corner: output.galley_pos,
            cursor: output.cursor_range.map(|range| range.primary),
            selects: output.cursor_range.is_some_and(|range| !range.is_empty()),
            view: ui.clip_rect(),
        };
        if look.fills {
            keep_in_view(ui, &shown.response);
        }
        // The editor scrolls to the cursor only for what it did itself.
        let key = shown.response.id.with("cursor");
        let last_cursor: Option<usize> = temp_state(ui.ctx(), key);
        let now = shown.cursor.map(|cursor| cursor.index.0);
        set_temp_state(ui.ctx(), key, now);
        // A new problem is scrolled to once, and again when asked for.
        let key = shown.response.id.with("marked");
        let last: Option<u64> = temp_state(ui.ctx(), key);
        let first = look.lines.marks.first();
        let now_marked = first.map(|marked| marked.mark.since());
        set_temp_state(ui.ctx(), key, now_marked);
        let new = first.filter(|_| last != now_marked);
        let goes_to = look.lines.goes_to.or(new.map(|marked| marked.line));
        if let Some(line) = goes_to.and_then(|line| shown.line_rect(line)) {
            ui.scroll_to_rect(line, Some(egui::Align::Center));
        }
        (shown, now.is_some() && last_cursor != now)
    };
    if wraps && !look.fills {
        return edit(ui).0;
    }
    let area = egui::ScrollArea::new([!wraps, look.fills]).auto_shrink([false, !look.fills]);
    let (shown, moved) = super::list::scroll_at_edge(ui, area, |ui, area| {
        area.show(ui, |ui| {
            super::list::fit_to_viewport(ui);
            let (shown, moved) = edit(ui);
            if let Some(cursor) = shown.cursor_rect().filter(|_| moved) {
                ui.scroll_to_rect(cursor, None);
            }
            (shown, moved)
        })
    })
    .inner;
    if let Some(cursor) = shown.cursor_rect().filter(|_| moved && !look.fills) {
        // The area took it for itself, and it scrolls only sideways.
        ui.scroll_to_rect(cursor, None);
    }
    shown
}

/// How wide the numbers of the lines of `text` are.
fn numbers_width(ui: &egui::Ui, text: &str) -> f32 {
    let last = text.matches('\n').count() + 1;
    let digits = last.to_string().len().max(2);
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    ui.fonts_mut(|fonts| fonts.glyph_width(&font, '0')) * digits as f32
}

/// Number the lines of the text `shown` at the left of `inside`, `width`
/// wide, each at the first of the rows it is broken into. The one with the
/// text cursor is brighter. One with a problem has its mark for a number.
fn paint_numbers(
    ui: &mut egui::Ui,
    look: &Look<'_>,
    shown: &Shown,
    inside: egui::Rect,
    width: f32,
) {
    let theme = look.theme;
    let painter = ui
        .painter()
        .with_clip_rect(inside.intersect(ui.clip_rect()));
    let pen = Pen::new(&painter);
    let gap = theme.space(Space::Sm);
    let edge = inside.left() + width - gap;
    let stroke = pen.stroke(
        Points::from(Line::Hairline),
        ui.visuals().widgets.noninteractive.bg_stroke.color,
    );
    let ends = [inside.top(), inside.bottom()].map(|y| egui::pos2(edge, y));
    pen.segment(ends, stroke);

    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let palette = theme.palette();
    let cursor = shown.cursor.filter(|_| shown.response.has_focus());
    let cursor_row = cursor.map(|cursor| shown.galley.layout_from_cursor(cursor).row);
    let mut first = 0;
    for (number, line) in (1..).zip(lines_of(&shown.galley)) {
        let of_line = first..first + line.len();
        first = of_line.end;
        let top = shown.corner.y + line[0].pos.y;
        if top > painter.clip_rect().bottom() {
            break;
        }
        if top + line[0].size.y < painter.clip_rect().top() {
            continue;
        }
        let mut marks = look.lines.marks.iter();
        if let Some(marked) = marks.find(|marked| marked.line + 1 == number) {
            let size = egui::Vec2::splat(Size::IconMark.points());
            let middle = top + line[0].size.y / 2.0;
            let center = egui::pos2(edge - gap - size.x / 2.0, middle);
            let at = egui::Rect::from_center_size(center, size);
            show_line_mark(ui, theme, marked, at, &painter);
            paint_message(ui, theme, marked, shown, line);
            continue;
        }
        let here = cursor_row.is_some_and(|row| of_line.contains(&row));
        let color = if here {
            palette.text_strong
        } else {
            palette.text_muted
        };
        let color = crate::shell::to_egui_color(color);
        let text = pen.layout_no_wrap(number.to_string(), font.clone(), color);
        let left = edge - gap - text.size().x;
        pen.galley(egui::pos2(left, top), text, color);
    }
}

/// Show the mark of a line at `at`, where its number would be.
fn show_line_mark(
    ui: &mut egui::Ui,
    theme: &Theme,
    marked: &LineMark,
    at: egui::Rect,
    painter: &egui::Painter,
) {
    let id = ui.make_persistent_id(("line-mark", marked.line));
    let seen = at.intersect(painter.clip_rect());
    let response = ui.interact(seen, id, egui::Sense::hover());
    super::labeled(&response, egui::Role::Label, true, marked.mark.text());
    small_mark(ui, theme, &marked.mark, at, &response, painter.clone());
}

/// Say what is wrong with a line after the last of its `rows`, cut short to
/// the room there is.
fn paint_message(
    ui: &egui::Ui,
    theme: &Theme,
    marked: &LineMark,
    shown: &Shown,
    rows: &[egui::epaint::text::PlacedRow],
) {
    let Some(last) = rows.last() else { return };
    let end = shown.corner + last.pos.to_vec2() + egui::vec2(last.size.x, 0.0);
    let at = end + egui::vec2(theme.space(Space::Lg) * 2.0, 0.0);
    let room = shown.view.right() - at.x;
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let message = marked.mark.text().lines().next().unwrap_or_default();
    let message = super::elide::elided_shown(ui, message, &font, room);
    if message == "…" {
        return;
    }
    let painter = ui.painter().with_clip_rect(shown.view);
    let pen = Pen::new(&painter);
    let color = mark_kind(&marked.mark).color(ui, theme);
    let text = pen.layout_no_wrap(message, font, color);
    pen.galley(at, text, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How wide a box is, and whether its text got more than one row, in
    /// room `width` wide.
    fn measured(theme: &Theme, text: &str, width: f32) -> (f32, bool) {
        let ctx = egui::Context::default();
        crate::shell::install(&ctx, theme);
        let mut measured = (0.0, false);
        for _ in 0..3 {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_max_width(width);
                let mut value = text.to_string();
                let look = Look::new(theme, 3);
                let show: ShowEditor<'_> = &mut |ui, edit| edit.show(ui);
                let shown = show_box(ui, "Notes", &mut value, &look, show);
                measured = (ui.min_rect().width(), shown.galley.rows.len() > 1);
            })
            .drop_without_applying_deltas();
        }
        measured
    }

    /// A box is as wide as what holds it, whatever it holds, and a long
    /// line is broken only with line wrapping on (`layout.md`).
    #[test]
    fn a_box_of_several_lines_is_as_wide_as_its_container() {
        let wraps = Theme::brand();
        let scrolls = wraps.with_line_wrap(false);
        for width in [300.0, 1500.0] {
            for text in ["", "short", &"long ".repeat(500)] {
                for theme in [&wraps, &scrolls] {
                    let (wide, broken) = measured(theme, text, width);
                    assert!((wide - width).abs() < 2.0, "{wide} in {width}: {text:.9}");
                    assert_eq!(broken, theme.line_wrap() && text.len() > 5);
                }
            }
        }
    }

    #[test]
    fn a_token_is_completed_at_the_cursor() {
        let known = ["score", "Spare", "my var"].map(String::from);
        let picks = |offer: Option<Offer>| -> Vec<String> {
            let list = offer.map(|offer| offer.list).unwrap_or_default();
            list.into_iter().map(|one| one.insert).collect()
        };
        assert_eq!(picks(at_offer("a @s\nb", 4, &known)), ["@score", "@Spare"]);
        assert_eq!(picks(at_offer("a @spare", 8, &known)), [""; 0]);
        let picked = |text: &str, cursor| {
            let mut text = text.to_string();
            let end = brace_offer(&text, cursor, &known)?.put(&mut text, 0);
            Some((text, end))
        };
        let closed = Some(("a {score} b".to_string(), 9));
        assert_eq!(picked("a {sc} b", 5), closed, "after its brace");
        assert_eq!(picked("a {my var} b", 5), None);
        assert_eq!(
            picks(brace_offer("a {re", 5, &known)),
            ["{score}", "{Spare}"]
        );
    }
}
