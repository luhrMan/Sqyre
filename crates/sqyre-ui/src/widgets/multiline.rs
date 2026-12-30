//! Text boxes of several lines, as wide as what holds them
//! (`layout.md`). A line too long for one is broken to fit, or, with line
//! wrapping off, the box scrolls sideways.

use std::ops::Range;
use std::sync::Arc;

use egui::text::{ByteIndex, CCursor, LayoutJob};
use egui::text_selection::text_cursor_state::{
    byte_index_from_char_index, char_index_from_byte_index, is_word_char,
};
use sqyre_domain::NameKey;
use sqyre_theme::{Line, Space, Theme};

use super::combo::{found, suggestion_menu, unfinished_at_token, unfinished_brace_token};
use super::drawn::{Pen, Points};
use super::temp::{set_temp_state, temp_state};
use super::text_edit::{editor_text_color, keep_in_view, select, selection};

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
}

impl<'a> Look<'a> {
    pub(super) fn new(theme: &'a Theme, rows: usize) -> Self {
        Self {
            theme,
            rows,
            fills: false,
            numbered: false,
            job: None,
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

/// Something to offer for what is typed.
pub(super) struct Suggestion {
    pub(super) label: String,
    /// What takes the place of what was typed.
    pub(super) insert: String,
    /// Whether what may follow it is offered at once.
    pub(super) goes_on: bool,
}

/// What is offered at the text cursor.
pub(super) struct Offer {
    /// What is typed, in bytes: it ends at the cursor.
    pub(super) range: Range<usize>,
    pub(super) list: Vec<Suggestion>,
}

impl Offer {
    /// Those of `all` that `query`, typed in `range`, finds as every list
    /// filter does (`lists.md`), the ones it begins first. None when it is
    /// one of them already.
    pub(super) fn matching(range: Range<usize>, query: &str, all: Vec<Suggestion>) -> Option<Self> {
        let typed = NameKey::of(query);
        if all.iter().any(|one| NameKey::of(&one.label) == typed) {
            return None;
        }
        let mut all = found(query, all, |one| &one.label)?;
        let query = query.trim().to_lowercase();
        all.sort_by_key(|one| !one.label.to_lowercase().starts_with(&query));
        Some(Self { range, list: all })
    }

    /// The `known` names for the unfinished `token` before the cursor.
    fn names(
        token: Option<(usize, String)>,
        cursor: usize,
        known: &[String],
        insert: impl Fn(&str) -> String,
    ) -> Option<Self> {
        let (start, query) = token?;
        let name = |name: &String| Suggestion {
            label: name.clone(),
            insert: insert(name),
            goes_on: false,
        };
        Self::matching(start..cursor, &query, known.iter().map(name).collect())
    }
}

/// The `known` names for an unfinished `@…` before byte `cursor`
/// (`fields.md`).
pub(super) fn at_offer(text: &str, cursor: usize, known: &[String]) -> Option<Offer> {
    let token = unfinished_at_token(&text[..cursor]);
    Offer::names(token, cursor, known, |name| format!("@{name}"))
}

/// The `known` variables for an unfinished `{…` before byte `cursor`
/// (`fields.md`).
pub(super) fn brace_offer(text: &str, cursor: usize, known: &[String]) -> Option<Offer> {
    let token = unfinished_brace_token(&text[..cursor]);
    let close = if text[cursor..].starts_with('}') {
        ""
    } else {
        "}"
    };
    Offer::names(token, cursor, known, |name| format!("{{{name}{close}"))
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
        Self {
            step: super::list::take_arrow(ui),
            pick: take(egui::Key::Enter) || take(egui::Key::Tab),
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

    /// Where a text cursor at `cursor` is.
    fn rect_at(&self, cursor: CCursor) -> egui::Rect {
        let at = self.galley.pos_from_cursor(cursor);
        at.translate(self.corner.to_vec2())
    }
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
        if let Some(one) = picked.map(|at| &offer.list[at]) {
            let after = offer.range.start + one.insert.len();
            value.replace_range(offer.range, &one.insert);
            select(ui.ctx(), id, value, after..after);
            response.request_focus();
            let after = CCursor::new(char_index_from_byte_index(value, ByteIndex(after)));
            state = Completing {
                typed_at: one.goes_on.then_some(after),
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
            paint_numbers(ui, theme, &shown, used, numbers);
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
        let last: Option<usize> = temp_state(ui.ctx(), key);
        let now = shown.cursor.map(|cursor| cursor.index.0);
        set_temp_state(ui.ctx(), key, now);
        (shown, now.is_some() && last != now)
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
/// text cursor is brighter.
fn paint_numbers(ui: &egui::Ui, theme: &Theme, shown: &Shown, inside: egui::Rect, width: f32) {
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
    let rows = &shown.galley.rows;
    let mut first = 0;
    let lines = rows.split_inclusive(|row| row.ends_with_newline);
    for (number, line) in (1..).zip(lines) {
        let of_line = first..first + line.len();
        first = of_line.end;
        let top = shown.corner.y + line[0].pos.y;
        if top > painter.clip_rect().bottom() {
            break;
        }
        if top + line[0].size.y < painter.clip_rect().top() {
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
        let known = ["score".to_string(), "Spare".to_string()];
        let picks = |offer: Option<Offer>| -> Vec<String> {
            let list = offer.map(|offer| offer.list).unwrap_or_default();
            list.into_iter().map(|one| one.insert).collect()
        };
        assert_eq!(picks(at_offer("a @s\nb", 4, &known)), ["@score", "@Spare"]);
        assert_eq!(picks(at_offer("a @spare", 8, &known)), [""; 0]);
        assert_eq!(picks(brace_offer("a {sc} b", 5, &known)), ["{score"]);
        assert_eq!(
            picks(brace_offer("a {re", 5, &known)),
            ["{score}", "{Spare}"]
        );
    }
}
