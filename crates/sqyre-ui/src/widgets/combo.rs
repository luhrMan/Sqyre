//! Choice and reference pickers: a button naming the current value
//! opening the one searchable popup of options ([`searched`]). Option
//! lists come from the enum's `ALL` table or the app's reference
//! options, never from call-site literals. And the completion menus
//! under an entry box.

use std::cell::Cell;
use std::ops::Range;

use egui::text_selection::text_cursor_state::is_word_char;
use sqyre_domain::{NameKey, OwnSort};
use sqyre_theme::{Line, Radius, Theme};

use super::drawn::{Pen, Points};
use super::icon_grid;
use super::temp::{set_temp_state, temp_state};
use crate::surface;
use crate::view::{RefOption, Rest};
use crate::Intent;

/// What a searchable popup keeps while it is open.
#[derive(Clone, Default)]
struct Search {
    /// The pass it last showed in: one it did not follow on from opened it
    /// anew.
    pass: u64,
    query: String,
    /// The option Enter picks, among those found.
    at: usize,
    /// It moved, and is not yet scrolled to.
    reveal: bool,
    field: Option<egui::Id>,
    /// Its options' order, which stays when it closes.
    sort: OwnSort,
}

/// What a picker with no options says.
pub(super) const NO_OPTIONS: &str = "Nothing to pick yet";

/// The option that Enter picks in a searchable popup ([`searched`]).
#[derive(Clone, Copy)]
pub(crate) struct Highlight {
    at: usize,
    reveal: bool,
    color: egui::Color32,
}

impl Highlight {
    /// Outline the option found at `index`, shown as `option`, when it is
    /// the one, and scroll to it when it just moved there.
    pub(crate) fn mark(self, ui: &egui::Ui, index: usize, option: &egui::Response) {
        if index != self.at {
            return;
        }
        let pen = Pen::new(ui.painter());
        let line = pen.stroke(Points::from(Line::Mark), self.color);
        let inside = egui::StrokeKind::Inside;
        pen.rect_stroke(option.rect, Points::from(Radius::Xs), line, inside);
        if self.reveal {
            option.scroll_to_me(None);
        }
    }
}

/// What a searchable popup searches, and how.
pub(crate) struct Searched<'a> {
    /// The popup's own id, which what is typed is kept by.
    pub(crate) id: egui::Id,
    /// What it lists, for the search field's hint.
    pub(crate) list: &'a str,
    /// What it says when it has no options; `None` leaves that to the
    /// caller.
    pub(crate) empty: Option<&'a str>,
    /// The button after the search field, and where what a click on it asks
    /// for is put.
    pub(crate) add: Option<(&'a AddOption<'a>, &'a Cell<Option<Intent>>)>,
}

/// The contents of a searchable popup (`lists.md`), in whichever surface
/// holds them: its search field, holding the keyboard and empty each time
/// it opens, then the options `find` gives for what is typed in the order
/// chosen, scrolling
/// under it. `show` paints them, marks the highlighted one
/// ([`Highlight::mark`]), which starts at the one `current` holds, and
/// returns the index of the one clicked. Neighbours that `section` tells
/// apart stand in sections, each starting a row of its own, of as many
/// options as it says: with several, ↑/↓ stay in the column and ←/→ step. Returns the
/// option picked, by a click or by Enter; closing the popup is the caller's.
pub(crate) fn searched<T, S: PartialEq>(
    ui: &mut egui::Ui,
    theme: &Theme,
    of: &Searched<'_>,
    find: impl Fn(&str, OwnSort) -> Vec<T>,
    current: impl Fn(&T) -> bool,
    section: impl Fn(&T) -> (S, usize),
    show: impl FnOnce(&mut egui::Ui, &[T], Highlight) -> Option<usize>,
) -> Option<T> {
    let key = of.id.with("searched");
    let pass = ui.ctx().cumulative_pass_nr();
    let last: Search = temp_state(ui.ctx(), key);
    let opened = last.pass + 1 != pass;
    let mut search = if opened {
        Search {
            sort: last.sort,
            ..Search::default()
        }
    } else {
        last
    };
    let mut found = find(&search.query, search.sort);
    if opened {
        search.at = found.iter().position(&current).unwrap_or(0);
        search.reveal = true;
    }
    // The keys are taken before the field sees them, so it keeps the
    // keyboard; what is typed with an Enter is searched for first.
    let typing = |id| ui.memory(|memory| memory.has_focus(id));
    let mut enter = false;
    if !opened && search.field.is_some_and(typing) {
        let sections = grid_sections(&found, section);
        if let Some(next) = stepped_option(ui, search.at, found.len(), &sections) {
            search.at = next;
            search.reveal = true;
        }
        enter = ui.input_mut(|i| crate::view::take_key(&mut i.events, egui::Key::Enter));
    }
    let field = match of.add {
        None => super::list::search_field(ui, theme, of.list, &mut search.query, &mut search.sort),
        Some((add, asked)) => crate::layout::centred_row(ui, |ui| {
            let button = super::bare_icon_width(ui);
            let (query, sort) = (&mut search.query, &mut search.sort);
            let field = super::list::search_field_beside(ui, theme, of.list, query, sort, button);
            if let Some(intent) = add.show(ui, theme, &search.query) {
                asked.set(Some(intent));
            }
            field
        }),
    };
    let editor = field.editor;
    if editor.changed() || field.cleared || field.sorted {
        found = find(&search.query, search.sort);
        let kept = found.iter().position(&current).filter(|_| field.sorted);
        search.at = kept.unwrap_or(0);
        search.reveal = true;
    }
    // A click on an option takes the keyboard from the field.
    if opened || field.sorted || ui.memory(|memory| memory.focused().is_none()) {
        editor.request_focus();
    }
    search.field = Some(editor.id);
    search.at = search.at.min(found.len().saturating_sub(1));
    let mut picked = None;
    if found.is_empty() {
        if let Some(empty) = of.empty {
            ui.label(super::list::empty_text(&search.query, empty));
        }
    } else {
        let highlight = Highlight {
            at: search.at,
            reveal: search.reveal,
            color: crate::shell::to_egui_color(theme.palette().accent),
        };
        surface::scroll_to_fit(ui, |ui| picked = show(ui, &found, highlight));
        if enter {
            picked = Some(search.at);
        }
    }
    // Nothing scrolls while egui sizes the popup.
    search.reveal &= ui.is_sizing_pass();
    search.pass = pass;
    set_temp_state(ui.ctx(), key, search);
    picked.and_then(|index| found.into_iter().nth(index))
}

/// The sections `options` stand in: neighbours that `section` tells apart,
/// each of as many to a row as it says.
pub(crate) fn grid_sections<T, S: PartialEq>(
    options: &[T],
    section: impl Fn(&T) -> (S, usize),
) -> Vec<icon_grid::Section> {
    let sections = options.chunk_by(|a, b| section(a) == section(b));
    let sections = sections.map(|options| icon_grid::Section {
        len: options.len(),
        columns: section(&options[0]).1,
    });
    sections.collect()
}

/// [`searched`] with its options as rows under each other. `row` paints one,
/// and is told whether it is the `current` one.
pub(crate) fn searched_rows<T>(
    ui: &mut egui::Ui,
    theme: &Theme,
    of: &Searched<'_>,
    find: impl Fn(&str, OwnSort) -> Vec<T>,
    current: impl Fn(&T) -> bool,
    mut row: impl FnMut(&mut egui::Ui, &T, bool) -> egui::Response,
) -> Option<T> {
    let show = |ui: &mut egui::Ui, found: &[T], highlight: Highlight| {
        option_rows(ui, found, 0, highlight, |ui, option| {
            row(ui, option, current(option))
        })
    };
    searched(ui, theme, of, find, &current, |_| ((), 1), show)
}

/// `options` as rows under each other, which `row` paints, the first being
/// option `first` of the search. Returns the index of the one clicked.
fn option_rows<T>(
    ui: &mut egui::Ui,
    options: &[T],
    first: usize,
    highlight: Highlight,
    mut row: impl FnMut(&mut egui::Ui, &T) -> egui::Response,
) -> Option<usize> {
    let mut clicked = None;
    for (line, option) in options.iter().enumerate() {
        let shown = super::stripe::striped(ui, line, |ui| row(ui, option));
        highlight.mark(ui, first + line, &shown);
        if shown.clicked() {
            clicked = Some(first + line);
        }
    }
    clicked
}

/// [`searched`] with its options in sections, each headed by the title that
/// `title` gives it, `columns` to a row. `option` paints one.
pub(crate) fn searched_sections<T>(
    ui: &mut egui::Ui,
    theme: &Theme,
    of: &Searched<'_>,
    find: impl Fn(&str, OwnSort) -> Vec<T>,
    title: impl Fn(&T) -> &'static str,
    columns: usize,
    mut option: impl FnMut(&mut egui::Ui, &T) -> egui::Response,
) -> Option<T> {
    let show = |ui: &mut egui::Ui, found: &[T], highlight: Highlight| {
        titled_sections(ui, theme, found, &title, columns, |ui, index, one| {
            let shown = option(ui, one);
            highlight.mark(ui, index, &shown);
            shown
        })
    };
    searched(
        ui,
        theme,
        of,
        find,
        |_| false,
        |one| (title(one), columns),
        show,
    )
}

/// `options` in sections, each headed by the title that `title` gives its
/// neighbours, `columns` to a row. `option` paints one, given its index.
/// Returns the index of the one clicked.
pub(crate) fn titled_sections<T>(
    ui: &mut egui::Ui,
    theme: &Theme,
    options: &[T],
    title: impl Fn(&T) -> &'static str,
    columns: usize,
    mut option: impl FnMut(&mut egui::Ui, usize, &T) -> egui::Response,
) -> Option<usize> {
    let mut clicked = None;
    let mut first = 0;
    for section in options.chunk_by(|a, b| title(a) == title(b)) {
        super::heading::section_heading(ui, theme, title(&section[0]), None, "", |_| {});
        for row in section.chunks(columns) {
            let mut show = |ui: &mut egui::Ui| {
                crate::layout::centred_row(ui, |ui| {
                    let mut hit = None;
                    for (index, one) in (first..).zip(row) {
                        if option(ui, index, one).clicked() {
                            hit = Some(index);
                        }
                    }
                    hit
                })
            };
            // Side by side they are a grid, which has no rows.
            let hit = match columns {
                1 => super::stripe::striped(ui, first, show),
                _ => show(ui),
            };
            clicked = clicked.or(hit);
            first += row.len();
        }
    }
    clicked
}

/// The option an arrow key pressed now goes to from `at`, of `len` standing
/// in `sections`.
fn stepped_option(
    ui: &egui::Ui,
    at: usize,
    len: usize,
    sections: &[icon_grid::Section],
) -> Option<usize> {
    use super::list::{stepped, take_arrow};
    let rows = take_arrow(ui);
    if sections.iter().all(|section| section.columns <= 1) {
        return stepped(Some(at), rows?, len);
    }
    icon_grid::arrow_step(ui, Some(at), rows, sections.iter().copied(), len)
}

/// The options whose label matches `query` as every list filter matches,
/// in the order of `sort`.
fn matching<'o>(options: &'o [RefOption], query: &str, sort: OwnSort) -> Vec<&'o RefOption> {
    let options = options.iter();
    let mut found: Vec<&RefOption> = options
        .filter(|option| crate::name_matches(query, &option.label))
        .collect();
    sort.sort(&mut found, |option| &option.label);
    found
}

/// Whether `option` is the one that `current`, a wire text or a label,
/// stands for.
fn is_current(option: &RefOption, current: &str) -> bool {
    option.wire == current || (!current.is_empty() && option.label == current)
}

/// Whether every one of `options` shows as its icon alone.
fn icon_options(options: &[RefOption]) -> bool {
    !options.is_empty() && options.iter().all(|option| option.icon_only)
}

/// What stands for `option`: its image, the Programs glyph, or the shield.
fn option_shown(ui: &egui::Ui, rest: &mut Rest<'_>, option: &RefOption) -> icon_grid::ShownIcon {
    icon_grid::shown_icon(
        ui,
        rest.textures,
        rest.theme,
        option.images.iter(),
        option.saved_icon.as_deref(),
        option.program,
    )
}

/// Paint `option`'s icon into `rect`.
fn paint_option_icon(ui: &egui::Ui, rest: &mut Rest<'_>, option: &RefOption, rect: egui::Rect) {
    icon_grid::paint_shown_icon(ui, option_shown(ui, rest, option), rect);
}

/// One option of a picker as a row: led by its saved icon, when it has one
/// that decodes, with its place or images in the tooltip (`lists.md`).
pub(crate) fn option_row(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    option: &RefOption,
    selected: bool,
) -> egui::Response {
    if option.icon_only {
        let held = icon_grid::ShownLead::of(option_shown(ui, rest, option));
        let lead = held.lead();
        let row = super::list::list_row_icon_only(ui, &option.label, selected, Some(lead), None);
        super::place_tip::option_tip(ui, rest, &row, option);
        return row;
    }
    let icon = option.saved_icon.as_deref();
    let tex = icon.and_then(|bytes| rest.textures.saved_icon(ui.ctx(), bytes));
    let lead = Some(super::list::RowLead::Textures(tex.as_slice()));
    let row = super::list::list_row_icon_response(ui, &option.label, selected, lead, None);
    super::place_tip::option_tip(ui, rest, &row, option);
    row
}

/// Keep a popup `width` wide, where there is room, whatever it holds: a
/// picker's search may leave none of the options.
pub(crate) fn keep_width(ui: &mut egui::Ui, width: f32) {
    ui.set_width(width.min(ui.available_width()));
}

/// `found` as a grid of icon cells, those `selected` lit, the highlight
/// marked. The index of the one clicked.
fn option_grid_found<'o>(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    theme: &Theme,
    found: impl Iterator<Item = &'o RefOption>,
    selected: impl Fn(&RefOption) -> bool,
    highlight: Highlight,
) -> Option<usize> {
    let mark = |ui: &egui::Ui, index, cell: &egui::Response| highlight.mark(ui, index, cell);
    icon_grid::option_grid(ui, rest.textures, theme, found, selected, mark)
}

/// What a picker's button asks for and its hover tip, or why it cannot.
pub(crate) type Asked = Result<(Intent, String), String>;

/// What a picker's button gets a new option by.
#[derive(Clone, Copy)]
pub(crate) enum AddBy {
    /// Making or picking one: a `+`.
    New,
    /// Recording a key: the record circle.
    Record,
}

/// The button at the top right of a picker's popup, after its search.
pub(crate) struct AddOption<'a> {
    pub(crate) by: AddBy,
    /// Its accessible name.
    pub(crate) label: String,
    /// What a click asks for with this text in the search.
    pub(crate) ask: Box<dyn Fn(&str) -> Asked + 'a>,
}

impl AddOption<'_> {
    /// One that asks for `intent` whatever is typed.
    pub(crate) fn fixed(by: AddBy, label: String, intent: Intent) -> Self {
        let asked = (intent, label.clone());
        let ask = Box::new(move |_: &str| Ok(asked.clone()));
        Self { by, label, ask }
    }

    /// Show it beside a search holding `typed`: what a click asks for.
    fn show(&self, ui: &mut egui::Ui, theme: &Theme, typed: &str) -> Option<Intent> {
        let asked = (self.ask)(typed);
        let tip = asked.as_ref().map(|(_, tip)| tip.as_str());
        let tip = tip.map_err(String::as_str);
        let clicked = match self.by {
            AddBy::New => super::list::add_button(ui, theme, &self.label, tip),
            AddBy::Record => {
                let (enabled, tip) = (tip.is_ok(), tip.unwrap_or_else(|why| why));
                super::record_button(ui, &self.label, enabled, tip)
            }
        };
        asked.ok().map(|(intent, _)| intent).filter(|_| clicked)
    }
}

/// The popup of a picker hanging from its button `anchor`: `options` as
/// searchable rows, the one `current` stands for marked. A pick closes it
/// and returns its wire text.
fn picker_popup(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    anchor: &egui::Response,
    label: &str,
    current: &str,
    options: &[RefOption],
    add: Option<AddOption<'_>>,
) -> Option<String> {
    let id = ui.make_persistent_id(("sqyre-picker", label));
    let asked = Cell::new(None);
    let mut asks = None;
    let mut picked = None;
    surface::Surface::menu(id, anchor).show(ui, |ui| {
        keep_width(ui, super::pair_cap(ui, 1));
        let of = Searched {
            id,
            list: label,
            empty: Some(NO_OPTIONS),
            add: add.as_ref().map(|add| (add, &asked)),
        };
        let theme = rest.theme;
        let find = |query: &str, sort| matching(options, query, sort);
        let is_chosen = |option: &&RefOption| is_current(option, current);
        let option = if icon_options(options) {
            keep_width(ui, ui.spacing().tooltip_width);
            let columns = icon_grid::cell_columns(ui);
            let show = |ui: &mut egui::Ui, found: &[&RefOption], highlight: Highlight| {
                let selected = |option: &RefOption| is_current(option, current);
                option_grid_found(ui, rest, theme, found.iter().copied(), selected, highlight)
            };
            searched(ui, theme, &of, find, is_chosen, |_| ((), columns), show)
        } else {
            searched_rows(ui, theme, &of, find, is_chosen, |ui, option, current| {
                option_row(ui, rest, option, current)
            })
        };
        if let Some(option) = option {
            picked = Some(option.wire.clone());
        }
        asks = asked.take();
        if picked.is_some() || asks.is_some() {
            surface::close_popups(ui.ctx());
        }
    });
    rest.intents.extend(asks);
    picked
}

/// The picker as a bare trailing icon slot beside a text editor:
/// a magnifier button (named `label`, with the field's tooltip) opening the
/// options — the value itself, `current`, stays in the editor.
pub(crate) fn picker_slot(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    label: &str,
    current: &str,
    options: &[RefOption],
    add: Option<AddOption<'_>>,
) -> Option<String> {
    let tip = rest.tip.clone();
    let tip = tip.as_deref().unwrap_or(label);
    let glass = super::icon::glyph::MAGNIFYING_GLASS;
    picker_slot_of(ui, rest, (glass, label, tip), current, options, add)
}

/// [`picker_slot`] whose button shows `glyph`, named `label` with `tip`.
pub(crate) fn picker_slot_of(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    (glyph, label, tip): (&'static str, &str, &str),
    current: &str,
    options: &[RefOption],
    add: Option<AddOption<'_>>,
) -> Option<String> {
    let icon = super::icon::ActionIconSpec::Glyph(glyph);
    let kind = super::ButtonKind::Neutral;
    let anchor = super::icon_button_tipped(ui, &icon, label, kind, rest.theme, true, tip);
    picker_popup(ui, rest, &anchor, label, current, options, add)
}

/// A picker entry: a button naming the current choice, by its label or its
/// wire text (or "Not set"), opening its options. It is at least `width`
/// wide.
pub(crate) fn picker(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    label: &str,
    current: &str,
    options: &[RefOption],
    add: Option<AddOption<'_>>,
    width: f32,
) -> Option<String> {
    let button = picker_button(ui, rest, label, current, options, true, width);
    rest.field_control(ui, &button);
    picker_of(ui, rest, &button, (label, current), options, add)
}

/// [`picker`] frameless, for a picker inside a bordered pair
/// (a field's own, or the panic key's): the pair's frame
/// owns the stroke, so the button paints none of its own. It fills the
/// pair but for the `reserve` for what follows it.
pub(crate) fn picker_frameless(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    label: &str,
    current: &str,
    options: &[RefOption],
    add: Option<AddOption<'_>>,
    reserve: f32,
) -> Option<String> {
    let room = ui.available_width() - reserve;
    let button = picker_button(ui, rest, label, current, options, false, room);
    rest.field_control(ui, &button);
    picker_of(ui, rest, &button, (label, current), options, add)
}

/// What a [`grid_picker`] offers.
#[derive(Clone, Copy)]
pub(crate) struct Several<'o> {
    /// Cells of an icon grid.
    pub(crate) items: &'o [RefOption],
    /// Rows in a section of their own under it, when there are any.
    pub(crate) variables: &'o [RefOption],
}

/// [`picker`] of several: its options are an icon grid that stays open,
/// those `selected` lit. Its button fills the room there is; `framed` is
/// off inside a field's pair. Returns the option picked, to add or remove.
pub(crate) fn grid_picker<'o>(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    label: &str,
    options: Several<'o>,
    add: Option<AddOption<'_>>,
    framed: bool,
    selected: impl Fn(&RefOption) -> bool,
) -> Option<&'o RefOption> {
    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        Item,
        Variable,
    }

    let room = ui.available_width();
    let anchor = picker_button(ui, rest, label, "Pick\u{2026}", &[], framed, room);
    rest.field_control(ui, &anchor);
    let id = ui.make_persistent_id(("sqyre-picker", label));
    let theme = rest.theme;
    let asked = Cell::new(None);
    let mut picked = None;
    surface::Surface::menu(id, &anchor).show(ui, |ui| {
        keep_width(ui, ui.spacing().tooltip_width);
        let of = Searched {
            id,
            list: label,
            empty: Some(NO_OPTIONS),
            add: add.as_ref().map(|add| (add, &asked)),
        };
        let columns = icon_grid::cell_columns(ui);
        let find = |query: &str, sort| {
            let items = matching(options.items, query, sort);
            let variables = matching(options.variables, query, sort).into_iter();
            let mut found: Vec<_> = items
                .into_iter()
                .map(|option| (Kind::Item, option))
                .collect();
            found.extend(variables.map(|option| (Kind::Variable, option)));
            found
        };
        let section = |(kind, _): &(Kind, &RefOption)| match kind {
            Kind::Item => (Kind::Item, columns),
            Kind::Variable => (Kind::Variable, 1),
        };
        let show = |ui: &mut egui::Ui, found: &[(Kind, &RefOption)], highlight: Highlight| {
            let (items, variables) =
                found.split_at(found.partition_point(|(kind, _)| *kind == Kind::Item));
            let cells = items.iter().map(|(_, option)| *option);
            let mut clicked = None;
            if !items.is_empty() {
                clicked = option_grid_found(ui, rest, theme, cells, &selected, highlight);
            }
            if !variables.is_empty() {
                super::heading::section_heading(ui, theme, "Variables", None, "", |_| {});
            }
            let first = items.len();
            let row = option_rows(ui, variables, first, highlight, |ui, (_, option)| {
                option_row(ui, rest, option, selected(option))
            });
            clicked.or(row)
        };
        let found = searched(ui, theme, &of, find, |_| false, section, show);
        picked = found.map(|(_, option)| option);
    });
    rest.intents.extend(asked.take());
    picked
}

/// The options of a picker opened by `button`, its tooltip picturing the
/// place it names.
fn picker_of(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    button: &egui::Response,
    (label, current): (&str, &str),
    options: &[RefOption],
    add: Option<AddOption<'_>>,
) -> Option<String> {
    let picked = picker_popup(ui, rest, button, label, current, options, add);
    if let Some(option) = options.iter().find(|option| is_current(option, current)) {
        super::place_tip::option_tip(ui, rest, button, option);
    }
    picked
}

/// A picker's button, at least `width` wide, showing `current` from its
/// left like a text box, or its icon when that option is icon-only.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
fn picker_button(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    label: &str,
    current: &str,
    options: &[RefOption],
    framed: bool,
    width: f32,
) -> egui::Response {
    let chosen = options.iter().find(|option| is_current(option, current));
    if let Some(option) = chosen.filter(|option| option.icon_only && !current.is_empty()) {
        let side = sqyre_theme::Size::Icon.points();
        let response = ui.add(
            egui::Button::new(egui::Atom::grow())
                .gap(0.0)
                .frame(framed)
                .min_size(egui::vec2(width.max(side), side)),
        );
        let icon = egui::Rect::from_center_size(
            egui::pos2(
                response.rect.left() + ui.spacing().button_padding.x + side / 2.0,
                response.rect.center().y,
            ),
            egui::Vec2::splat(side),
        );
        paint_option_icon(ui, rest, option, icon);
        super::labeled(&response, egui::Role::ComboBox, true, label);
        return response;
    }
    let shown = if current.is_empty() {
        sqyre_domain::EMPTY_NOT_SET
    } else {
        current
    };
    let response = ui.add(
        egui::Button::new((shown, egui::Atom::grow()))
            .gap(0.0)
            .frame(framed)
            .min_size(egui::vec2(width, 0.0)),
    );
    super::labeled(&response, egui::Role::ComboBox, true, label);
    response
}

/// An unfinished `{…` token at the end of `value`: its `{` byte
/// index and the query typed after it. `{` after `$`, and `{{`,
/// open nothing (`fields.md`).
pub(super) fn unfinished_brace_token(value: &str) -> Option<(usize, String)> {
    let start = value.rfind('{')?;
    if start > 0 {
        let prev = value[..start].chars().next_back()?;
        if prev == '$' || prev == '{' {
            return None;
        }
    }
    let query = &value[start + 1..];
    if query.contains(['}', '{', '\n']) {
        return None;
    }
    Some((start, query.to_string()))
}

/// An unfinished `@…` token at the end of `value`: its `@` byte
/// index and the query typed after it. An `@` mid-word (after a
/// letter, digit or `_`, as in an email address) opens nothing.
pub(super) fn unfinished_at_token(value: &str) -> Option<(usize, String)> {
    let start = value.rfind('@')?;
    if start > 0 {
        let prev = value[..start].chars().next_back()?;
        if is_word_char(prev) {
            return None;
        }
    }
    let query = &value[start + 1..];
    if query.contains('\n') {
        return None;
    }
    Some((start, query.to_string()))
}

/// Those of `all` whose `label` matches `query` as every list filter matches
/// (`lists.md`). None when there are none.
pub(super) fn found<T>(
    query: &str,
    all: impl IntoIterator<Item = T>,
    label: impl Fn(&T) -> &str,
) -> Option<Vec<T>> {
    let fits = |one: &T| crate::name_matches(query, label(one));
    let fitting: Vec<T> = all.into_iter().filter(fits).collect();
    (!fitting.is_empty()).then_some(fitting)
}

/// The end of `value` from byte `start` as a name being typed: one that is
/// already in `known`, by its `key`, needs no completing.
fn unfinished_name<K: PartialEq>(
    value: &str,
    start: usize,
    known: &[String],
    key: impl Fn(&str) -> K,
) -> Option<(usize, String)> {
    let typed = value[start..].trim();
    let typed_key = key(typed);
    let finished = typed.is_empty() || known.iter().any(|name| key(name) == typed_key);
    (!finished).then(|| (start, typed.to_string()))
}

/// Where the tag of a tag filter being typed starts, after its sign.
pub(crate) fn filter_tag_start(value: &str) -> usize {
    let tag = value.trim_start().trim_start_matches(['+', '-']);
    value.len() - tag.trim_start().len()
}

/// Completion of a whole name under a search or entry box, from byte
/// `start` of its text: those of `known` that match what is typed and
/// `offered` takes. Names with one `key` are the same. Picking one replaces
/// the text from there. Some of `known` may show as icons (`lists.md`).
/// See [`completion_menu`].
pub(crate) fn name_completion_menu<K: PartialEq>(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    anchor: &egui::Response,
    value: &mut String,
    (start, known): (usize, &[RefOption]),
    key: impl Fn(&str) -> K,
    offered: impl Fn(&str) -> bool,
) -> bool {
    let labels: Vec<String> = known.iter().map(|option| option.label.clone()).collect();
    // A search keeps its text, so its menu goes with the keyboard, which
    // the box loses in the frame a click on the menu ends.
    let typing = anchor.has_focus() || anchor.lost_focus();
    let token = typing.then(|| unfinished_name(value, start, &labels, key));
    let offer = token.flatten().and_then(|(start, query)| {
        let names = labels.iter().filter(|name| offered(name));
        Offer::found(start..value.len(), &query, names, str::to_string)
    });
    let Some(offer) = offer else {
        return false;
    };
    let keys = CompletionKeys::take(ui);
    let options: Vec<RefOption> = offer
        .list
        .iter()
        .filter_map(|one| {
            known
                .iter()
                .find(|option| option.label == one.label)
                .cloned()
        })
        .collect();
    completion_menu_shown(
        ui,
        anchor,
        value,
        &offer,
        keys,
        "name-completion",
        (&options, &mut Some(rest)),
    )
    .is_some()
}

/// Something to offer for what is typed.
pub(super) struct Suggestion {
    pub(super) label: String,
    /// What takes the place of what was typed.
    pub(super) insert: String,
    /// Whether what may follow it is offered at once.
    pub(super) goes_on: bool,
}

impl Suggestion {
    /// `name`, which `insert` writes as the text takes it.
    fn name(name: &str, insert: impl Fn(&str) -> String) -> Self {
        Self {
            label: name.to_string(),
            insert: insert(name),
            goes_on: false,
        }
    }
}

/// What is offered at the text cursor.
pub(super) struct Offer {
    /// What a pick takes the place of, in bytes.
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

    /// The `known` names for the unfinished `token` at the cursor.
    pub(super) fn names(
        token: Option<(Range<usize>, String)>,
        known: &[String],
        insert: impl Fn(&str) -> String,
    ) -> Option<Self> {
        let (range, query) = token?;
        let all = known.iter().map(|name| Suggestion::name(name, &insert));
        Self::matching(range, &query, all.collect())
    }

    /// Those of `names` that `query`, typed in `range`, finds as every list
    /// filter does (`lists.md`), in their order. None when there are none.
    fn found<'n>(
        range: Range<usize>,
        query: &str,
        names: impl IntoIterator<Item = &'n String>,
        insert: impl Fn(&str) -> String,
    ) -> Option<Self> {
        let all = names
            .into_iter()
            .map(|name| Suggestion::name(name, &insert));
        let list = found(query, all, |one| &one.label)?;
        Some(Self { range, list })
    }

    /// Put the one at `picked` in `value`. Returns where it ends there, in
    /// bytes.
    pub(super) fn put(&self, value: &mut String, picked: usize) -> usize {
        let insert = &self.list[picked].insert;
        value.replace_range(self.range.clone(), insert);
        self.range.start + insert.len()
    }
}

/// The unfinished `{…` that the text cursor, at byte `cursor`, ends: what a
/// pick replaces, with the `}` that already closes it, and what is typed of
/// its name. None inside a word or a reference that goes on after the cursor
/// (`fields.md`).
pub(super) fn brace_token(text: &str, cursor: usize) -> Option<(Range<usize>, String)> {
    let (before, after) = text.split_at(cursor);
    if after.starts_with(is_word_char) {
        return None;
    }
    let (start, query) = unfinished_brace_token(before)?;
    // A brace past any of these closes something else.
    let next = after.find(['}', '{', '"', '\'', ',', '\n']);
    let closing = next.filter(|at| after[*at..].starts_with('}'));
    let end = match closing {
        Some(at) if after[..at].trim().is_empty() => cursor + at + 1,
        Some(_) => return None,
        None => cursor,
    };
    Some((start..end, query))
}

/// `name` as a reference to it.
pub(super) fn braced(name: &str) -> String {
    format!("{{{name}}}")
}

/// A picker row for each of `names`, shown and written as a reference.
pub(crate) fn variable_options(names: &[String]) -> Vec<RefOption> {
    let row = |name: &String| {
        let whole = braced(name);
        RefOption::new(whole.clone(), whole)
    };
    names.iter().map(row).collect()
}

/// The `known` variables for the [`brace_token`] at byte `cursor` of a
/// one-line `value`. A whole name is offered too, until a `}` closes it.
pub(super) fn var_completion(value: &str, cursor: usize, known: &[String]) -> Option<Offer> {
    let (range, query) = brace_token(value, cursor)?;
    let name = NameKey::of(&query);
    if range.end > cursor && known.iter().any(|one| NameKey::of(one) == name) {
        return None;
    }
    Offer::found(range, &query, known, braced)
}

/// The presses of a frame that are for a completion menu.
#[derive(Clone, Copy, Default)]
pub(super) struct CompletionKeys {
    pub(super) step: Option<i32>,
    pub(super) pick: bool,
}

impl CompletionKeys {
    pub(super) fn take(ui: &egui::Ui) -> Self {
        Self {
            step: super::list::take_arrow(ui),
            pick: ui.input_mut(|i| crate::view::take_key(&mut i.events, egui::Key::Enter)),
        }
    }
}

/// The menu of an `offer` under its editor, `anchor`. ↑/↓ move the
/// highlighted name, wrapping (`lists.md`); Enter or a click picks one,
/// which goes into the value. Returns where it ends there, in bytes.
pub(super) fn completion_menu(
    ui: &mut egui::Ui,
    anchor: &egui::Response,
    value: &mut String,
    offer: &Offer,
    keys: CompletionKeys,
    id_tag: &str,
) -> Option<usize> {
    let names: Vec<String> = offer.list.iter().map(|one| one.label.clone()).collect();
    let shown = RefOption::named(&names);
    completion_menu_shown(ui, anchor, value, offer, keys, id_tag, (&shown, &mut None))
}

/// [`completion_menu`] of `shown` options, some of them as icons.
fn completion_menu_shown(
    ui: &mut egui::Ui,
    anchor: &egui::Response,
    value: &mut String,
    offer: &Offer,
    keys: CompletionKeys,
    id_tag: &str,
    (shown, rest): (&[RefOption], &mut Option<&mut Rest<'_>>),
) -> Option<usize> {
    let id = ui.make_persistent_id((id_tag, anchor.id));
    let last: usize = temp_state(ui.ctx(), id.with("selected"));
    let selected = super::list::kept_step(last, keys.step, offer.list.len());
    if keys.step.is_some() {
        set_temp_state(ui.ctx(), id.with("selected"), selected);
    }
    if keys.pick {
        surface::close_popups(ui.ctx());
    }
    let at = (selected, keys.step.is_some());
    let clicked = suggestion_menu_names(ui, id, anchor, anchor.rect, shown, at, rest);
    let picked = clicked.or(keys.pick.then_some(selected))?;
    Some(offer.put(value, picked))
}

/// The menu `id` of the suggested `names`, at `by`, for what is typed in
/// `editor`. The one at `selected` is the one Enter picks, scrolled to when
/// it just `moved` there. Returns the one clicked, which closes the menu.
pub(super) fn suggestion_menu<'n>(
    ui: &mut egui::Ui,
    id: egui::Id,
    editor: &egui::Response,
    by: egui::Rect,
    names: impl Iterator<Item = &'n str>,
    at: (usize, bool),
) -> Option<usize> {
    let names: Vec<String> = names.map(str::to_string).collect();
    let options = RefOption::named(&names);
    suggestion_menu_names(ui, id, editor, by, &options, at, &mut None)
}

fn suggestion_menu_names(
    ui: &mut egui::Ui,
    id: egui::Id,
    editor: &egui::Response,
    by: egui::Rect,
    options: &[RefOption],
    (selected, moved): (usize, bool),
    rest: &mut Option<&mut Rest<'_>>,
) -> Option<usize> {
    let mut picked = None;
    let beside = surface::height_beside(ui, by);
    surface::Surface::context_menu(id, egui::PopupAnchor::ParentRect(by), true).show(ui, |ui| {
        ui.set_max_width(super::pair_cap(ui, 1));
        let row = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
        let height = (row * super::palette::VISIBLE_ROWS as f32)
            .min(ui.available_height())
            .min(beside);
        surface::scroll_within(ui, height, |ui| {
            for (index, option) in options.iter().enumerate() {
                let row = super::stripe::striped(ui, index, |ui| {
                    if option.icon_only {
                        if let Some(rest) = rest.as_deref_mut() {
                            return option_row(ui, rest, option, index == selected);
                        }
                    }
                    super::list::list_row_response(ui, &option.label, index == selected)
                });
                if index == selected && moved {
                    row.scroll_to_me(None);
                }
                if row.clicked() {
                    picked = Some(index);
                    surface::close_popups(ui.ctx());
                }
            }
        });
        // A click beside the names, as on the scrollbar, took the
        // keyboard from the editor and picks nothing.
        let clicked = ui.input(|i| i.pointer.any_click().then(|| i.pointer.interact_pos()));
        let on = clicked.flatten().and_then(|at| ui.ctx().layer_id_at(at));
        if picked.is_none() && on == Some(ui.layer_id()) {
            editor.request_focus();
        }
    });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unfinished_tokens_open_and_close_by_the_rules() {
        assert_eq!(
            unfinished_brace_token("say {sco"),
            Some((4, "sco".to_string())),
        );
        assert_eq!(
            unfinished_brace_token("pay ${x"),
            None,
            "a brace after a dollar opens nothing"
        );
        assert_eq!(
            unfinished_brace_token("{{x"),
            None,
            "a double brace opens nothing"
        );
        assert_eq!(
            unfinished_brace_token("done {x}"),
            None,
            "a closed token opens nothing"
        );
        let tags = ["Rare".to_string()];
        let filter = |value: &str| {
            let key = |tag: &str| sqyre_domain::TagName::new(tag);
            unfinished_name(value, filter_tag_start(value), &tags, key)
        };
        assert_eq!(filter("-ra"), Some((1, "ra".to_string())));
        assert_eq!(filter("+rare"), None, "a whole tag is finished");
        assert_eq!(filter("-"), None, "no tag is typed yet");
        assert_eq!(
            unfinished_at_token("ask @sco"),
            Some((4, "sco".to_string())),
        );
        assert_eq!(
            unfinished_at_token("mail me@example"),
            None,
            "a mid-word `@` opens nothing"
        );
    }

    #[test]
    fn a_variable_completes_at_the_cursor() {
        let known = ["score", "my var"].map(String::from);
        let replaced = |marked: &str| {
            let cursor = marked.find('|').expect("a cursor");
            let value = marked.replace('|', "");
            let found = var_completion(&value, cursor, &known)?;
            Some(value[found.range].to_string())
        };
        assert_eq!(replaced("{sco| + 1").as_deref(), Some("{sco"));
        assert_eq!(replaced("é {sco| + {x}").as_deref(), Some("{sco"));
        assert_eq!(replaced("{sco|} + 1").as_deref(), Some("{sco}"));
        assert_eq!(replaced("{score| + 1").as_deref(), Some("{score"));
        assert_eq!(replaced("{sco + 1|"), None, "the cursor left it");
        assert_eq!(replaced("{sc|ore + 1"), None, "inside a word");
        assert_eq!(replaced("{score|}"), None, "a finished reference");
        assert_eq!(replaced("{my| var}"), None, "inside a reference");
        assert_eq!(replaced("${sco| + 1"), None);
        assert_eq!(
            replaced("{a: \"{sco|\", b: 1}").as_deref(),
            Some("{sco"),
            "the brace closes the mapping around it"
        );
    }
}
