//! The one list (lists.md): search row, selectable rows with row
//! menus, and virtualized long lists. Placement is the renderer's:
//! `New` in the search row, a row's commands in its row menu — the
//! app hands over state and its kind, never a menu of its own.

use egui::scroll_area::{ScrollAreaOutput, ScrollSource};
use egui::AtomExt as _;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use sqyre_domain::{EntityKind, OpKind, WireEnum};
use sqyre_theme::{Line, Radius, Theme};

use super::button::ButtonKind;
use super::count::CountBubble;
use super::drawn::{Pen, Points};
use super::icon::{glyph, ActionIconSpec};
use crate::intent::{Command, Intent};
use crate::path::Path;
use crate::shell::to_egui_color;
use crate::surface;
use crate::view::{RefOption, Rest, RowOutcome};

/// Show the scroll `area` with its bars hard against the edge of the
/// panel, popup, prompt or window `ui` sits in (`layout.md`). Every
/// scroll area shows through here. The area reaches across the
/// container's padding and gives it back as its content's margin, so the
/// content stays where it was and the bar covers none of it at rest.
pub(crate) fn scroll_at_edge<R>(
    ui: &mut egui::Ui,
    area: egui::ScrollArea,
    show: impl FnOnce(&mut egui::Ui, egui::ScrollArea) -> ScrollAreaOutput<R>,
) -> ScrollAreaOutput<R> {
    let padding = crate::layout::container_padding(ui);
    let bottom = crate::layout::padding_below_at_container_bottom(ui);
    let mut room = ui.available_rect_before_wrap();
    room.min.x -= f32::from(padding.left);
    room.max.x += f32::from(padding.right);
    room.max.y += f32::from(bottom);
    let mut wide = ui.new_child(egui::UiBuilder::new().max_rect(room));
    let area = area
        .scroll_source(ScrollSource::ALL)
        .content_margin(egui::Margin {
            left: padding.left,
            right: padding.right,
            top: 0,
            bottom,
        });
    let output = show(&mut wide, area);
    crate::layout::swipe::note_sideways_room(ui.ctx(), &output);
    // The container pads its content itself: counting the padding again
    // would widen one that sizes to what it holds.
    let mut used = wide.min_rect();
    used.min.x += f32::from(padding.left);
    used.max.x -= f32::from(padding.right);
    used.max.y -= f32::from(bottom);
    ui.advance_cursor_after_rect(used);
    output
}

/// What of a scroll area's viewport its content has, inside its margin.
fn viewport_room(ui: &egui::Ui) -> egui::Vec2 {
    let margin = crate::layout::scroll_content_margin(ui);
    (ui.clip_rect().size() - margin.sum()).max(egui::Vec2::ZERO)
}

/// Keep a scroll area's content laid out to the viewport (`layout.md`).
///
/// egui rounds the inner layout rect out to whole pixels. A row or form
/// that fills that rect can then be a fraction of a point wider than the
/// viewport, and a horizontal bar shows though the content fits.
pub(crate) fn fit_to_viewport(ui: &mut egui::Ui) {
    let room = viewport_room(ui).x;
    if ui.max_rect().width() > room {
        ui.set_max_width(room);
    }
}

/// [`fit_to_viewport`] down as well as across, for what fills a scroll area
/// that does not shrink: one that does would get smaller each frame.
pub(crate) fn fit_to_whole_viewport(ui: &mut egui::Ui) {
    fit_to_viewport(ui);
    let room = viewport_room(ui).y;
    if ui.max_rect().height() > room {
        ui.set_max_height(room);
    }
}

/// A vertical scroll area with no shrinking: the panel owns the
/// height, the list owns the overflow. Contents are laid out to the
/// panel's width, and what cannot get that narrow scrolls sideways.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn scroll_vertical<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let area = egui::ScrollArea::both().auto_shrink([false, false]);
    scroll_at_edge(ui, area, |ui, area| {
        area.show(ui, |ui| {
            fit_to_viewport(ui);
            add(ui)
        })
    })
    .inner
}

/// A row's horizontal scroll area, as wide as the panel and as tall
/// as the row. The mouse wheel turns it without Shift.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn scroll_horizontal<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.style_mut().always_scroll_the_only_direction = true;
        let area = egui::ScrollArea::horizontal().auto_shrink([false, true]);
        scroll_at_edge(ui, area, |ui, area| {
            area.show(ui, |ui| {
                fit_to_viewport(ui);
                add(ui)
            })
        })
        .inner
    })
    .inner
}

/// One selectable list row.
pub(crate) fn list_row_response(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    list_row_icon_response(ui, label, selected, None, None)
}

/// Paints a picture into the icon square it is given.
pub(crate) type PaintSquare<'a> = Box<dyn FnOnce(&egui::Ui, egui::Rect) + 'a>;

/// What a list row leads with, in icon squares of the one size.
pub(crate) enum RowLead<'a> {
    /// Images, each in its own square at its own proportions.
    Textures(&'a [egui::TextureId]),
    /// A picture painted into one square once the row is laid out.
    Painted(PaintSquare<'a>),
}

impl RowLead<'_> {
    fn squares(&self) -> usize {
        match self {
            Self::Textures(textures) => textures.len(),
            Self::Painted(_) => 1,
        }
    }
}

/// [`list_row_response`] leading with an `icon`, if any, at the one
/// icon size (`lists.md`: a program's or an item's saved icon beside
/// its name): one selectable button carrying image and label, so the
/// whole row clicks. The `count` of what the row holds stands in its
/// bubble over the button's corner, clear of the label.
pub(crate) fn list_row_icon_response(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    icon: Option<RowLead<'_>>,
    count: Option<CountBubble>,
) -> egui::Response {
    let name = counted_name(label, count.as_ref());
    let counted = count.is_some();
    let end = RowEnd { icon: None, count };
    let (response, cut) = cut_row_button(ui, label, selected, icon, end);
    if cut || counted {
        super::selected(&response, egui::Role::Button, true, selected, &name);
    }
    if cut {
        crate::surface::tip(ui, &response, &name);
    }
    response
}

/// A row that shows only its `icon`: the `label` is its accessible name
/// (`lists.md`). The caller tips that name. The `count` of what it holds
/// stands in its bubble over the button's corner.
pub(crate) fn list_row_icon_only(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    icon: Option<RowLead<'_>>,
    count: Option<CountBubble>,
) -> egui::Response {
    let name = counted_name(label, count.as_ref());
    let end = RowEnd { icon: None, count };
    let response = row_button(ui, "", selected, icon, end);
    super::selected(&response, egui::Role::Button, true, selected, &name);
    response
}

/// A row of a few icons and names: its `icon` and `label`, or in the left bar
/// the icon, with the label as tooltip (`layout.md`).
pub(crate) fn panel_row(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    icon: Option<RowLead<'_>>,
    count: Option<CountBubble>,
) -> egui::Response {
    if !crate::layout::in_bar(ui) {
        return list_row_icon_response(ui, label, selected, icon, count);
    }
    let response = list_row_icon_only(ui, label, selected, icon, count);
    crate::surface::tip(ui, &response, label);
    response
}

/// The accessible name of the row called `label`, with its `count` if any.
fn counted_name(label: &str, count: Option<&CountBubble>) -> String {
    count.map_or_else(|| label.to_owned(), |count| count.name(label))
}

/// What stands at the right end of a list row's button.
struct RowEnd<'a> {
    /// A glyph after the label.
    icon: Option<&'a ActionIconSpec>,
    /// How many the row holds, over the button's corner.
    count: Option<CountBubble>,
}

/// A [`row_button`] whose `label` is cut short where it does not fit, and
/// whether it was.
fn cut_row_button(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    icon: Option<RowLead<'_>>,
    end: RowEnd<'_>,
) -> (egui::Response, bool) {
    let side = sqyre_theme::Size::Icon.points();
    let spacing = ui.spacing();
    let mut room = ui.available_width() - spacing.button_padding.x * 2.0;
    let squares = icon.as_ref().map_or(0, RowLead::squares) + usize::from(end.icon.is_some());
    room -= (side + spacing.item_spacing.x) * squares as f32;
    // A long row label is cut short in the panel, with its whole
    // text as its accessible name and on hover (`surfaces.md`).
    let font = egui::TextStyle::Body.resolve(ui.style());
    if let Some(count) = &end.count {
        room -= count.room_beside_text(ui);
    }
    let shown = super::elide::elided_shown(ui, label, &font, room.max(0.0));
    let cut = shown != label;
    (row_button(ui, &shown, selected, icon, end), cut)
}

/// A list row's button: its lead, `text` as it is, then its end.
fn row_button(
    ui: &mut egui::Ui,
    text: &str,
    selected: bool,
    icon: Option<RowLead<'_>>,
    end: RowEnd<'_>,
) -> egui::Response {
    let side = sqyre_theme::Size::Icon.points();
    let end_square = egui::IdSalt::new("row-end");
    let square = egui::IdSalt::new("row-lead");
    let mut atoms = egui::Atoms::default();
    let mut painted = None;
    match icon {
        Some(RowLead::Textures(textures)) => {
            for &tex in textures {
                let size = super::icon::fitted_size(ui.ctx(), tex, side);
                // The square stays whatever the image's shape, so labels align.
                let image = egui::Image::new((tex, size)).fit_to_exact_size(size);
                atoms.push_right(image.atom_size(egui::Vec2::splat(side)));
            }
        }
        Some(RowLead::Painted(paint)) => {
            atoms.push_right(egui::Atom::custom(square, egui::Vec2::splat(side)));
            painted = Some(paint);
        }
        None => {}
    }
    if !text.is_empty() {
        atoms.push_right(egui::RichText::new(text));
    }
    if end.icon.is_some() {
        atoms.push_right(egui::Atom::custom(end_square, egui::Vec2::splat(side)));
    }
    if !text.is_empty() || end.icon.is_some() {
        let room = end
            .count
            .as_ref()
            .map_or(0.0, |count| count.room_beside_text(ui));
        if room > 0.0 {
            // The gap before it is part of the room.
            let width = room - ui.spacing().item_spacing.x;
            let clear = egui::IdSalt::new("row-count");
            atoms.push_right(egui::Atom::custom(clear, egui::vec2(width, 0.0)));
        }
    }
    let laid = egui::Button::selectable(selected, atoms).atom_ui(ui);
    if let (Some(paint), Some(rect)) = (painted, laid.rect(square)) {
        paint(ui, rect);
    }
    if let (Some(icon), Some(rect)) = (end.icon, laid.rect(end_square)) {
        super::icon::paint(ui.painter(), rect, icon, ui.visuals().text_color());
    }
    if let Some(count) = end.count {
        count.over_button(ui, laid.response.rect);
    }
    laid.response
}

/// A long list over cached rows: only the visible window's rows are
/// laid out (`ScrollArea::show_rows`), each at the interact height.
///
/// Keys (`lists.md`): while a row holds the keyboard focus,
/// ↑/↓ step the selection — the step is returned for the caller
/// to apply over its selectable rows (wrapping, skipping
/// headers); Enter opens the focused row by egui's own button
/// activation. A selection that changed since last frame
/// scrolls into view once. The second value is whether empty
/// space of the list was clicked.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn virtual_list(
    ui: &mut egui::Ui,
    total_rows: usize,
    row_height: Points,
    selected: Option<usize>,
    mut render_row: impl FnMut(&mut egui::Ui, usize) -> (bool, bool),
) -> (Option<i32>, bool) {
    let scroll_id = ui.make_persistent_id("virtual-list-scroll");
    let prev_selected: Option<usize> =
        super::temp::temp_state(ui.ctx(), scroll_id.with("selected"));
    let viewport: f32 = super::temp::temp_state(ui.ctx(), scroll_id.with("viewport"));
    // A selection made from outside the list scrolls into view once
    // (lists.md): centre the offset on it. The offset is known before
    // the rows lay out, so the builder carries it this frame (the
    // selected row itself may be rows below the visible window).
    let mut area = egui::ScrollArea::vertical()
        .id_salt(scroll_id)
        .auto_shrink([false, false]);
    if selected != prev_selected {
        if let Some(index) = selected {
            // `show_rows` puts the item gap after every row.
            let stride = row_height.get() + ui.spacing().item_spacing.y;
            let offset = (index as f32 * stride - (viewport - row_height.get()) / 2.0).max(0.0);
            area = area.vertical_scroll_offset(offset);
        }
        super::temp::set_temp_state(ui.ctx(), scroll_id.with("selected"), selected);
    }
    let empty = sense_empty(ui, ui.available_rect_before_wrap(), scroll_id.with("away"));
    let mut any_focused = false;
    let mut took = false;
    let output = scroll_at_edge(ui, area, |ui, area| {
        area.show_rows(ui, row_height.get(), total_rows, |ui, range| {
            fit_to_viewport(ui);
            for index in range {
                let (focused, clicked) = render_row(ui, index);
                any_focused |= focused;
                took |= clicked;
            }
        })
    });
    super::temp::set_temp_state(
        ui.ctx(),
        scroll_id.with("viewport"),
        output.inner_rect.height(),
    );
    let step = if any_focused { take_arrow(ui) } else { None };
    (step, empty.clicked_empty(ui, output.inner_rect, took))
}

/// The rect a short list or form grid laid out from `start`, `width` wide.
pub(crate) fn laid_out(ui: &egui::Ui, start: egui::Pos2, width: f32) -> egui::Rect {
    egui::Rect::from_min_size(
        start,
        egui::vec2(width, (ui.min_rect().bottom() - start.y).max(0.0)),
    )
}

/// Sense empty space of `area` before its rows. Rows shown after take
/// their own clicks; a panel on top takes its own (`lists.md`).
pub(crate) fn sense_empty(ui: &mut egui::Ui, area: egui::Rect, id: egui::Id) -> EmptySense {
    EmptySense(ui.interact(area, id, egui::Sense::click()))
}

/// Empty space sensed before the rows of a list, tree or grid.
pub(crate) struct EmptySense(egui::Response);

impl EmptySense {
    /// Whether a click or tap landed in `area` and nothing there took it
    /// (`lists.md`).
    pub(crate) fn clicked_empty(&self, ui: &egui::Ui, area: egui::Rect, took: bool) -> bool {
        if took || !area.is_positive() || !self.0.clicked() {
            return false;
        }
        ui.input(|input| {
            input
                .pointer
                .interact_pos()
                .is_some_and(|pos| area.contains(pos))
        })
    }
}

/// The row a `step` of ∓1 reaches from `current` among `len`, wrapping
/// at the ends (`lists.md`): from none, the first going down and the
/// last going up. `None` when there are no rows.
pub(crate) fn stepped(current: Option<usize>, step: i32, len: usize) -> Option<usize> {
    let last = len.checked_sub(1)?;
    Some(match current {
        Some(current) => (current as i32 + step).rem_euclid(len as i32) as usize,
        None if step > 0 => 0,
        None => last,
    })
}

/// The row picked in a menu of `len`, one at least, which had `last`, after
/// the arrow `step` that was pressed, if one was.
pub(super) fn kept_step(last: usize, step: Option<i32>, len: usize) -> usize {
    let last = last.min(len - 1);
    let next = step.and_then(|step| stepped(Some(last), step, len));
    next.unwrap_or(last)
}

/// What a list with no rows says: `empty`, or that nothing matches a
/// typed `query` (`lists.md`).
pub(crate) fn empty_text(query: &str, empty: &str) -> String {
    match query.trim() {
        "" => empty.to_string(),
        query => format!("No match for \"{query}\""),
    }
}

/// Take a press of `yes` or, without one, of `no`: which it was.
fn take_either(ui: &egui::Ui, yes: egui::Key, no: egui::Key) -> Option<bool> {
    let take = |key| ui.input_mut(|i| crate::view::take_key(&mut i.events, key));
    if take(yes) {
        Some(true)
    } else {
        take(no).then_some(false)
    }
}

/// Take a ↓ (1) or ↑ (−1) press.
pub(crate) fn take_arrow(ui: &egui::Ui) -> Option<i32> {
    let down = take_either(ui, egui::Key::ArrowDown, egui::Key::ArrowUp)?;
    Some(if down { 1 } else { -1 })
}

/// Take a → (`true`, open) or ← (`false`, close) press (`lists.md`).
pub(crate) fn take_open_key(ui: &egui::Ui) -> Option<bool> {
    take_either(ui, egui::Key::ArrowRight, egui::Key::ArrowLeft)
}

/// Whether ← or → opens or closes what `header` heads, which is `open` now.
/// They are the header's while it has the keyboard, and do not move the
/// focus.
pub(crate) fn header_keys_toggle(ui: &egui::Ui, header: &egui::Response, open: bool) -> bool {
    if !header.has_focus() {
        return false;
    }
    let takes = egui::EventFilter {
        horizontal_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(header.id, takes));
    take_open_key(ui).is_some_and(|asked| asked != open)
}

/// Whether `label` matches a list filter `query` (lists.md): the
/// trimmed query, case-folded (each char lowercased, today's fuzzy
/// subsequence exactly), appearing in order inside the label.
pub fn name_matches(query: &str, label: &str) -> bool {
    let needle = query.trim();
    if needle.is_empty() {
        return true;
    }
    let mut hay = label.chars().flat_map(char::to_lowercase);
    'outer: for nc in needle.chars().flat_map(char::to_lowercase) {
        for hc in hay.by_ref() {
            if hc == nc {
                continue 'outer;
            }
        }
        return false;
    }
    true
}

/// Whether a filter's trimmed `query` stands whole in `text`, whatever
/// the case: for sentences, whose letters hold most short queries in
/// order ([`name_matches`]).
pub fn text_matches(query: &str, text: &str) -> bool {
    text.to_lowercase().contains(&query.trim().to_lowercase())
}

/// What a search row did this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SearchRowOutcome {
    /// The query or the sort changed.
    pub changed: bool,
    /// The list's `New` button was clicked.
    pub new_clicked: bool,
    /// The expand/collapse-all button was clicked (a grouped
    /// list only: `any_collapsed` given to [`search_row`]).
    pub expand_clicked: bool,
}

/// What a search field did this frame.
pub(crate) struct SearchField {
    /// Its editor.
    pub(crate) editor: egui::Response,
    /// Clear emptied the query.
    pub(crate) cleared: bool,
    /// Another order was picked.
    pub(crate) sorted: bool,
}

/// The magnifier of the search of `list`, which opens the orders that
/// `sort` may hold, the one it holds marked. Returns whether another was
/// picked.
fn sort_menu(ui: &mut egui::Ui, list: &str, sort: &mut dyn WireEnum) -> bool {
    let side = egui::Vec2::splat(sqyre_theme::Size::Icon.points());
    let (rect, magnifier) = ui.allocate_exact_size(side, egui::Sense::click());
    let lit = magnifier.hovered() || magnifier.has_focus();
    let color = if lit {
        ui.visuals().strong_text_color()
    } else {
        ui.visuals().weak_text_color()
    };
    let icon = ActionIconSpec::Glyph(glyph::MAGNIFYING_GLASS);
    super::icon::paint(ui.painter(), rect, &icon, color);
    let name = format!("Sort {list}: {}", sort.label());
    super::labeled(&magnifier, egui::Role::Button, true, &name);
    crate::surface::tip(ui, &magnifier, &name);
    if magnifier.clicked() {
        // From here ↓ steps into the menu.
        magnifier.request_focus();
    }
    let id = ui.make_persistent_id(("sort", list));
    let mut picked = None;
    surface::Surface::menu(id, &magnifier).show(ui, |ui| {
        let labels = sort.choices().iter().map(|choice| choice.label);
        super::combo::keep_width(ui, super::choice_width(ui, labels));
        for (index, choice) in sort.choices().iter().enumerate() {
            let current = choice.wire == sort.wire();
            let row = |ui: &mut egui::Ui| list_row_response(ui, choice.label, current);
            if super::stripe::striped(ui, index, row).clicked() {
                picked = Some(choice.wire);
                ui.close();
            }
        }
    });
    let Some(picked) = picked else {
        return false;
    };
    magnifier.request_focus();
    picked != sort.wire() && sort.set_wire(picked)
}

/// Shows the button at a search field's right end, given what is typed.
pub(crate) type ShowAdd<'a> = dyn FnMut(&mut egui::Ui, &str) + 'a;

/// The one search field (`lists.md`, `layout.md`): a bordered
/// pair with the magnifier, which sorts where there is a `sort`, inside at
/// the left and the clear button inside at the right. The clear slot is always
/// reserved, so appearing or clearing never resizes the field. After it, at
/// the field's right end, stands the button that `add` shows for what is
/// typed, if any.
pub(crate) fn search_field(
    ui: &mut egui::Ui,
    theme: &Theme,
    list: &str,
    query: &mut String,
    sort: Option<&mut dyn WireEnum>,
    add: Option<&mut ShowAdd<'_>>,
) -> SearchField {
    let buttons = search_field_buttons(add.is_some());
    let label = format!("Search {list}");
    let (mut cleared, mut sorted) = (false, false);
    let mut response = None;
    super::pair_frame_with(ui, theme, buttons, |ui| {
        crate::layout::centred_row(ui, |ui| {
            match sort {
                Some(sort) => sorted = sort_menu(ui, list, sort),
                None => {
                    let icon = ActionIconSpec::Glyph(glyph::MAGNIFYING_GLASS);
                    let color = ui.visuals().weak_text_color();
                    super::icon::action_icon(ui, &icon, sqyre_theme::Size::Icon.into(), color);
                }
            }
            super::row_separator(ui, theme);
            let editor = super::singleline_frameless_hinted_response(
                ui,
                &label,
                query,
                super::bare_icon_width(ui) * buttons as f32,
            );
            if query.is_empty() {
                ui.allocate_space(egui::vec2(
                    super::bare_icon_width(ui) - ui.spacing().item_spacing.x,
                    ui.spacing().interact_size.y,
                ));
            } else if super::icon_button(ui, &ActionIconSpec::Glyph(glyph::X), "Clear search") {
                query.clear();
                cleared = true;
            }
            if let Some(add) = add {
                add(ui, query);
            }
            response = Some(editor);
        });
    });
    SearchField {
        editor: response.expect("the search field paints its editor"),
        cleared,
        sorted,
    }
}

/// The buttons at the right end of a search field: Clear, and the one that
/// `adds` to what it searches.
fn search_field_buttons(adds: bool) -> usize {
    1 + usize::from(adds)
}

/// The narrowest a search field gets beside its list's buttons.
fn search_field_least(ui: &egui::Ui, adds: bool) -> f32 {
    let buttons = search_field_buttons(adds);
    super::pair_width(ui, sqyre_theme::Size::ScrollMin.points(), buttons)
}

/// Where the search of `list` is told to take the keyboard once it shows.
fn search_asked_id(list: &str) -> egui::Id {
    egui::Id::unique(("search-asked", list))
}

/// Have the search of `list` take the keyboard once it shows.
pub(crate) fn ask_search(ctx: &egui::Context, list: &str) {
    super::temp::set_temp_state(ctx, search_asked_id(list), true);
}

/// Whether `/` was pressed outside any text field: it goes to the search
/// (`surfaces.md`).
pub(crate) fn slash_pressed(ui: &egui::Ui) -> bool {
    !ui.ctx().text_edit_focused() && ui.input(|i| i.key_pressed(egui::Key::Slash))
}

/// The [`search_field`] of `list`, `width` wide, in a page rather than a
/// popup: Esc clears it, and what is typed is completed from `names`, those
/// of the whole list.
pub(crate) fn page_search_field(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    (list, names): (&str, &[RefOption]),
    query: &mut String,
    sort: Option<&mut dyn WireEnum>,
    add: Option<&mut ShowAdd<'_>>,
    width: f32,
) -> PageSearch {
    // Last frame's focus, kept in egui memory: egui surrenders
    // a focused field's focus on Esc before the frame paints,
    // so only the previous frame still knows this field held
    // the keyboard when the Esc press lands.
    let focus_key = ui.make_persistent_id(("search-row-focus", list));
    let was_focused: Option<egui::Id> = super::temp::temp_state(ui.ctx(), focus_key);
    let size = egui::vec2(width, ui.spacing().interact_size.y);
    let theme = rest.theme;
    let field = ui.allocate_ui(size, |ui| search_field(ui, theme, list, query, sort, add));
    let field = field.inner;
    let editor = field.editor;
    let mut changed = field.cleared || field.sorted || editor.changed();
    // Esc clears a typed query (surfaces.md, as the palette's
    // field does): while this field holds the keyboard the
    // press is this row's, taken so no other surface acts on
    // it this frame; with the query already empty it falls
    // through to the shell's next step.
    if was_focused == Some(editor.id)
        && !query.is_empty()
        && ui.input_mut(|i| crate::view::take_key(&mut i.events, egui::Key::Escape))
    {
        query.clear();
        changed = true;
    }
    super::temp::set_temp_state(ui.ctx(), focus_key, editor.has_focus().then_some(editor.id));
    if super::combo::name_completion_menu(
        ui,
        rest,
        &editor,
        query,
        (0, names),
        sqyre_domain::NameKey::of,
        |_| true,
    ) {
        changed = true;
        editor.request_focus();
    }
    PageSearch { editor, changed }
}

/// What a [`page_search_field`] did this frame.
pub(crate) struct PageSearch {
    editor: egui::Response,
    /// The query or the sort changed.
    pub(crate) changed: bool,
}

/// The search row at a list's top (lists.md): the bordered
/// search field, whose magnifier sorts and which ends in `New` when
/// `show_new`, then expand or collapse all when the list is grouped
/// (`any_collapsed`). The row is always there, even over an
/// empty list. The field's hint (`Search {list}`) shows while
/// it is empty and is its accessible name (`surfaces.md`). What is
/// typed is completed from `names`, those of the whole list.
pub(crate) fn search_row(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    (list, names): (&str, &[RefOption]),
    query: &mut String,
    sort: &mut dyn WireEnum,
    (show_new, any_collapsed): (bool, Option<bool>),
) -> SearchRowOutcome {
    let theme = rest.theme;
    let mut outcome = SearchRowOutcome::default();
    // In a panel too narrow for both, the toggle stands under the field.
    let under = any_collapsed.is_some()
        && super::elide::room_before(ui, 1) < search_field_least(ui, show_new);
    let beside = usize::from(any_collapsed.is_some() && !under);
    crate::layout::centred_row(ui, |ui| {
        // The search field is one bordered pair (`layout.md`):
        // magnifier inside at the left, clear slot inside at the
        // right (always reserved, so typing never shifts the
        // field), hint as the accessible name, New last. Expand
        // stays outside the pair, after it.
        // Bound the pair by the trailing button actually shown
        // beside it, so the row can never grow the panel past
        // its edge (the slice's clipping lesson).
        let new = format!("New {list}");
        let mut new_clicked = false;
        let mut add = |ui: &mut egui::Ui, _: &str| {
            new_clicked = add_button(ui, theme, &new, Ok(&new));
        };
        let add: Option<&mut ShowAdd<'_>> = if show_new { Some(&mut add) } else { None };
        let width = super::elide::room_before(ui, beside).max(0.0);
        let field = page_search_field(ui, rest, (list, names), query, Some(sort), add, width);
        outcome.new_clicked = new_clicked;
        outcome.changed = field.changed;
        // `/` focuses this search unless another field has focus
        // (surfaces.md).
        let asked = search_asked_id(list);
        if slash_pressed(ui) || super::temp::temp_state(ui.ctx(), asked) {
            super::temp::set_temp_state(ui.ctx(), asked, false);
            field.editor.request_focus();
        }
        if let Some(any_collapsed) = any_collapsed.filter(|_| !under) {
            outcome.expand_clicked = expand_button(ui, any_collapsed);
        }
    });
    if let Some(any_collapsed) = any_collapsed.filter(|_| under) {
        crate::layout::centred_row(ui, |ui| {
            super::space_before_last(ui, 1);
            outcome.expand_clicked = expand_button(ui, any_collapsed);
        });
    }
    outcome
}

/// Expand or collapse all (lists.md): a grouped list's toggle, labelled by
/// what it will do — expand while any group is closed, else collapse.
/// Returns whether it was clicked.
fn expand_button(ui: &mut egui::Ui, any_collapsed: bool) -> bool {
    let (icon, name) = if any_collapsed {
        (glyph::TREE_STRUCTURE, "Expand all")
    } else {
        (glyph::SQUARE_SPLIT_VERTICAL, "Collapse all")
    };
    super::icon_button(ui, &ActionIconSpec::Glyph(icon), name)
}

/// The `+` that adds to a list, at the end of its search field or after its last row,
/// named `label`: its hover tip, or why it is disabled.
pub(crate) fn add_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    label: &str,
    tip: Result<&str, &str>,
) -> bool {
    let icon = ActionIconSpec::Glyph(glyph::PLUS);
    let (enabled, tip) = (tip.is_ok(), tip.unwrap_or_else(|why| why));
    super::icon_button_tipped(ui, &icon, label, ButtonKind::Create, theme, enabled, tip).clicked()
}

/// One entry of a row menu, built by the renderer from the row
/// kind's ops: picking it gives its `command` (the action tree's
/// menu has picks of its own).
#[derive(Clone, Debug)]
pub(crate) struct MenuItem<P = Command> {
    /// None while it cannot be picked.
    pub command: Option<P>,
    pub label: &'static str,
    /// Its hover tip where that is not its label: what it would do, or
    /// why it is off. Else empty.
    pub tip: String,
    pub icon: ActionIconSpec,
    pub kind: ButtonKind,
    /// It switches something that is on, which its frame shows.
    pub on: bool,
}

impl<P> MenuItem<P> {
    /// An entry that picks `pick`, or is off for the reason it holds.
    pub(crate) fn new(
        pick: Result<P, &'static str>,
        label: &'static str,
        icon: &'static str,
        kind: ButtonKind,
    ) -> Self {
        let (command, tip) = match pick {
            Ok(command) => (Some(command), ""),
            Err(why) => (None, why),
        };
        Self {
            command,
            label,
            tip: tip.to_string(),
            icon: ActionIconSpec::Glyph(icon),
            kind,
            on: false,
        }
    }

    /// The entry that takes what a field holds out of it.
    pub(crate) fn remove(pick: P) -> Self {
        Self::new(Ok(pick), "Remove", glyph::TRASH, ButtonKind::Danger)
    }
}

/// The row-menu entries `kind` allows, in menu order: `New` lives
/// in the search row and `Move` is drag-and-drop, never menu rows.
pub(crate) fn row_menu_items(kind: EntityKind) -> Vec<MenuItem> {
    fn item(op: OpKind) -> Option<MenuItem> {
        let (command, label, icon, kind) = match op {
            OpKind::Duplicate => (
                Command::Duplicate,
                "Duplicate",
                glyph::COPY,
                ButtonKind::Neutral,
            ),
            OpKind::Rename => (
                Command::Rename,
                "Rename",
                glyph::PENCIL,
                ButtonKind::Neutral,
            ),
            OpKind::Delete => (Command::Delete, "Delete", glyph::TRASH, ButtonKind::Danger),
            OpKind::New | OpKind::Move => return None,
        };
        Some(MenuItem::new(Ok(command), label, icon, kind))
    }
    kind.ops().iter().filter_map(|&op| item(op)).collect()
}

/// The lines of a macro's row menu (`lists.md`): what is done to it in
/// place side by side, then the kind's other entries, each on its own.
fn macro_menu_lines(menu: &GroupedMenu) -> Vec<Vec<MenuItem>> {
    let (renames, others): (Vec<_>, Vec<_>) = row_menu_items(EntityKind::Macro)
        .into_iter()
        .partition(|item| item.command == Some(Command::Rename));
    let switch = |pick, label, icon, on| MenuItem {
        on,
        ..MenuItem::new(pick, label, icon, ButtonKind::Neutral)
    };
    let favorite = if menu.favorite {
        "Unfavorite"
    } else {
        "Favorite"
    };
    let (hotkey, pick) = match menu.hotkey {
        HotkeyMark::None => ("Disable hotkey", Err("This macro has no hotkey")),
        HotkeyMark::On => ("Disable hotkey", Ok(Command::ToggleHotkey)),
        HotkeyMark::Off => ("Enable hotkey", Ok(Command::ToggleHotkey)),
    };
    let hotkey_on = menu.hotkey == HotkeyMark::On;
    let mut in_place = renames;
    in_place.extend([
        switch(
            Ok(Command::ToggleFavorite),
            favorite,
            glyph::STAR,
            menu.favorite,
        ),
        switch(pick, hotkey, glyph::COMMAND, hotkey_on),
    ]);
    let others = others.into_iter().map(|item| vec![item]);
    std::iter::once(in_place).chain(others).collect()
}

/// The row menu of a macro's `row`, and the double click that renames it
/// (`lists.md`): what was picked, if anything.
pub(crate) fn macro_row_menu(
    ui: &mut egui::Ui,
    theme: &Theme,
    row: &egui::Response,
    keyed_focus: bool,
    menu: &GroupedMenu,
) -> Option<Command> {
    let lines = macro_menu_lines(menu);
    let id = ui.make_persistent_id(&menu.path);
    let picked = row_menu(ui, theme, id, row, keyed_focus, &lines);
    picked.or_else(|| rename_on_double_click(row, &lines[0]))
}

/// Whether a row's menu opens now, and where: on a `secondary`
/// click on the row, or Shift+F10 while the row holds the keys
/// (`keyed_focus`: the row widget's own focus, or the tree view's
/// focus with this row selected — a tree row's keys live on the
/// view, not the row). The anchor is the pointer for a click, the
/// row's `rect` for the keyboard.
pub(crate) fn row_menu_open(
    ui: &egui::Ui,
    rect: egui::Rect,
    secondary: bool,
    keyed_focus: bool,
) -> (bool, egui::PopupAnchor) {
    // The event itself, not the modifiers snapshot: a pressed
    // Shift+F10 key event is the chord, wherever it is seen.
    let keyed = keyed_focus
        && ui.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::F10,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.shift
                )
            })
        });
    let anchor = if secondary {
        egui::PopupAnchor::PointerFixed
    } else {
        egui::PopupAnchor::ParentRect(rect)
    };
    (secondary || keyed, anchor)
}

/// `response` (a list row or a grid cell) with its row menu: returns
/// whether the row was clicked, the picked menu command if any, and
/// whether the row holds the keyboard focus (the list's arrow keys,
/// `lists.md`). Its menu state keys by the row's `path`.
pub(crate) fn with_row_menu(
    ui: &mut egui::Ui,
    theme: &Theme,
    path: &Path,
    response: &egui::Response,
    items: &[MenuItem],
) -> RowOutcome {
    let id = ui.make_persistent_id(path);
    let picked = row_menu(
        ui,
        theme,
        id,
        response,
        response.has_focus(),
        items.chunks(1),
    );
    RowOutcome::of(
        response,
        picked.or_else(|| rename_on_double_click(response, items)),
    )
}

/// A double click on a row that can be renamed asks for Rename (`lists.md`).
fn rename_on_double_click(response: &egui::Response, items: &[MenuItem]) -> Option<Command> {
    let can = items
        .iter()
        .any(|item| item.command == Some(Command::Rename));
    (response.double_clicked() && can).then_some(Command::Rename)
}

/// The menu of `row`, its state under `id`, opened as [`row_menu_open`]
/// says, its `lines` as [`menu_pick`] shows them: what was picked, if
/// anything.
pub(crate) fn row_menu<P: Copy>(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    row: &egui::Response,
    keyed_focus: bool,
    lines: impl IntoIterator<Item = impl AsRef<[MenuItem<P>]>>,
) -> Option<P> {
    let (open_now, anchor) = row_menu_open(ui, row.rect, row.secondary_clicked(), keyed_focus);
    menu_pick(ui, theme, id, anchor, open_now, lines)
}

/// The row menu itself, anchored and opened as [`row_menu_open`]
/// decided: a pick is the chosen command. The items of one of its
/// `lines` stand side by side.
pub(crate) fn menu_pick<P: Copy>(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    anchor: egui::PopupAnchor,
    open_now: bool,
    lines: impl IntoIterator<Item = impl AsRef<[MenuItem<P>]>>,
) -> Option<P> {
    let mut picked = None;
    surface::Surface::context_menu(id, anchor, open_now).show(ui, |ui| {
        let mut show = |ui: &mut egui::Ui, item: &MenuItem<P>| {
            let tip = if item.tip.is_empty() {
                item.label
            } else {
                &item.tip
            };
            let enabled = item.command.is_some();
            let MenuItem {
                icon,
                label,
                kind,
                on,
                ..
            } = item;
            let response = if *on {
                let color = kind.color(ui, theme);
                super::toggle_response(ui, super::RowIcon::Spec(icon.clone()), label, color, true)
            } else {
                super::icon_button_tipped(ui, icon, label, *kind, theme, enabled, tip)
            };
            if response.clicked() {
                picked = item.command;
                surface::close_popups(ui.ctx());
            }
        };
        for line in lines {
            match line.as_ref() {
                [item] => show(ui, item),
                items => crate::layout::centred_row(ui, |ui| {
                    for item in items {
                        show(ui, item);
                    }
                }),
            }
        }
    });
    picked
}

/// One row of a grouped tree list (`lists.md`): a group header
/// (`group`, non-selectable, its `open` synced from the caller's
/// session collapse) or a leaf. `menu` is a leaf's row-menu
/// target; a menu-less leaf (a broken entry) has none.
#[derive(Clone, Debug)]
pub struct GroupedListRow<Id> {
    pub id: Id,
    pub depth: usize,
    pub label: String,
    /// How many a group holds, in a bubble on its corner.
    pub count: Option<usize>,
    pub group: bool,
    pub open: bool,
    pub problem: Option<crate::ProblemMark>,
    pub menu: Option<GroupedMenu>,
    /// Programs' saved process icons leading this row (`lists.md`):
    /// a tag group's programs' icons, in the app's order; empty
    /// for a row with none.
    pub icons: Vec<std::sync::Arc<[u8]>>,
    /// What pressing a group's header switches; with none it does nothing.
    pub switch: Option<GroupSwitch>,
    /// Whether a group header whose icons say its name shows only its
    /// count on them; its label and count stay its hover tip.
    pub compact: bool,
}

/// What a group's header switches on and off (`lists.md`). On, the header
/// has a border and shows the `icon`.
#[derive(Clone, Debug)]
pub struct GroupSwitch {
    pub icon: ActionIconSpec,
    /// What it switches, for the header's tooltip.
    pub label: String,
    pub on: bool,
    /// Why it cannot be pressed now, if it cannot.
    pub blocked: Option<String>,
}

impl GroupSwitch {
    fn tip(&self) -> String {
        match &self.blocked {
            Some(why) => format!("{}\n{why}", self.label),
            None => self.label.clone(),
        }
    }
}

/// A macro's row-menu target: its path (a pick runs there), and what the
/// menu's switches stand at.
#[derive(Clone, Debug)]
pub struct GroupedMenu {
    pub path: Path,
    pub favorite: bool,
    pub hotkey: HotkeyMark,
}

/// Whether a macro's hotkey starts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyMark {
    /// It has no hotkey.
    None,
    On,
    /// It has one that is turned off.
    Off,
}

/// What one grouped-list frame produced: the leaf clicked,
/// arrowed to or activated, and the groups opened or closed
/// (a click on the header's row beside its button, or its keys).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupedListOutcome<Id> {
    pub selected: Option<Id>,
    /// That leaf was clicked or activated, not stepped to with an arrow.
    pub picked: bool,
    pub toggled: Vec<Id>,
    /// The group whose switch was pressed.
    pub switched: Option<Id>,
    /// What the row being renamed did.
    pub renamed: Option<RowRenameEvent>,
}

/// The leaf, or the name of the title, that shows a text field in place of
/// its label, to change its name (`lists.md`).
pub struct RowRename<'a, Id> {
    pub id: Id,
    /// The field's accessible name.
    pub label: &'a str,
    /// The field's hover tip.
    pub help: &'a str,
    pub value: &'a mut String,
    /// It was just asked for: it takes the keyboard with the whole name
    /// selected, and clears this.
    pub asked_for: &'a mut bool,
}

/// What a row's name field did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowRenameEvent {
    Changed,
    /// Enter.
    Submitted,
    /// Esc or its Cancel button.
    Cancelled,
    /// The keyboard went elsewhere.
    Left,
}

/// The name field of a row or of the title being renamed (`lists.md`), on
/// its own line, whose id comes from `list_id`, the list's or the title's.
pub(super) fn rename_field(
    ui: &mut egui::Ui,
    theme: &Theme,
    list_id: egui::Id,
    path: &Path,
    rename: RowRename<'_, impl Sized>,
) -> Option<RowRenameEvent> {
    let RowRename {
        label,
        help,
        value,
        asked_for,
        ..
    } = rename;
    // Its own id, whatever rows stand above it.
    let id = list_id.with(path);
    let builder = egui::UiBuilder::new().scope_id(id);
    let (editor, emoji, cancelled) = ui
        .scope_builder(builder, |ui| {
            super::pair_frame(ui, theme, |ui| {
                crate::layout::centred_row(ui, |ui| {
                    let reserve = super::bare_icon_width(ui) * 2.0;
                    let mut editor =
                        super::singleline_frameless_hinted_response(ui, label, value, reserve);
                    let emoji = super::emoji_button(ui, theme, &mut editor, value);
                    let cancel = ActionIconSpec::Glyph(glyph::X);
                    let cancelled = super::icon_button(ui, &cancel, "Cancel rename");
                    (editor, emoji, cancelled)
                })
            })
            .inner
        })
        .inner;
    crate::surface::tip(ui, &editor, help);
    if std::mem::take(asked_for) {
        editor.request_focus();
        super::text_edit::select_all(ui.ctx(), &editor, value);
    }
    if cancelled {
        return Some(RowRenameEvent::Cancelled);
    }
    let left = editor.lost_focus() || (emoji.left && !editor.has_focus());
    if left && !emoji.in_use {
        let pressed = |key| ui.input_mut(|i| crate::view::take_key(&mut i.events, key));
        return Some(if pressed(egui::Key::Escape) {
            RowRenameEvent::Cancelled
        } else if pressed(egui::Key::Enter) {
            RowRenameEvent::Submitted
        } else {
            RowRenameEvent::Left
        });
    }
    editor.changed().then_some(RowRenameEvent::Changed)
}

/// What a row of the left bar leads with: the first of its `icons`, or what
/// stands in for one.
pub(crate) fn bar_lead<'a>(
    icons: &'a [egui::TextureId],
    stand_in: &'a ActionIconSpec,
) -> RowLead<'a> {
    match icons.get(..1) {
        Some(first) => RowLead::Textures(first),
        None => glyph_lead(stand_in),
    }
}

/// `icon` as what a list row leads with, in the text's colour.
pub(crate) fn glyph_lead(icon: &ActionIconSpec) -> RowLead<'_> {
    RowLead::Painted(Box::new(|ui: &egui::Ui, rect: egui::Rect| {
        super::icon::paint(ui.painter(), rect, icon, ui.visuals().text_color());
    }))
}

/// The grouped list's row painter for the tree shell: group
/// headers are rows that toggle where they are clicked beside their
/// button; leaves are the one list's
/// rows — a problem's mark follows the row, a menu leaf
/// carries its kind's row menu. Outcomes land in cells the shell's
/// caller reads after the frame.
pub(crate) struct GroupedRows<'a, Id> {
    pub rows: &'a [GroupedListRow<Id>],
    /// Rows' leading program icons resolved for this frame,
    /// aligned by index with `rows`.
    pub(crate) icons: &'a [Vec<egui::TextureId>],
    pub theme: &'a Theme,
    pub selected: Option<&'a Id>,
    pub clicked: Rc<RefCell<Option<Id>>>,
    pub toggled: Rc<RefCell<Vec<Id>>>,
    pub switched: Rc<RefCell<Option<Id>>>,
    pub menu_pick: Rc<RefCell<Option<(Path, Command)>>>,
    /// A click on a problem mark, for the list to ask to go there.
    pub mark_intents: Rc<RefCell<Vec<Intent>>>,
    /// Whether a problem mark was clicked this frame, so the click is
    /// not a row click (`layout.md`).
    pub mark_clicked: Rc<Cell<bool>>,
    pub focused: Rc<Cell<bool>>,
    /// The row being renamed, until it is painted: a leaf listed in several
    /// groups shows its field in the first.
    pub rename: RefCell<Option<RowRename<'a, Id>>>,
    /// What the name field's id is made from.
    pub(crate) list_id: egui::Id,
    pub renamed: Rc<Cell<Option<RowRenameEvent>>>,
}

impl<Id: Clone + PartialEq + std::fmt::Debug + std::hash::Hash> GroupedRows<'_, Id> {
    pub(crate) fn paint(&self, index: usize, tree_focused: bool, ui: &mut egui::Ui) {
        // Under the row's button and mark, which take their own clicks.
        if self.rows[index].group {
            self.sense_toggle(index, ui);
        }
        let problem = self.rows[index].problem.as_ref();
        let clicked = self.clicked.borrow().clone();
        let toggled = self.toggled.borrow().len();
        let mut intents = Vec::new();
        super::problem_mark::marked_row(ui, self.theme, problem, &mut intents, |ui| {
            self.paint_row(index, tree_focused, ui);
        });
        if intents
            .iter()
            .any(|intent| matches!(intent, Intent::GoTo(_)))
        {
            self.mark_clicked.set(true);
            *self.clicked.borrow_mut() = clicked;
            self.toggled.borrow_mut().truncate(toggled);
        }
        self.mark_intents.borrow_mut().extend(intents);
    }

    /// Have a click anywhere in the row of the group at `index` open or close
    /// it (`lists.md`).
    fn sense_toggle(&self, index: usize, ui: &egui::Ui) {
        let row = &self.rows[index];
        let across = crate::layout::container_width(ui);
        let rect = egui::Rect::from_x_y_ranges(across, ui.max_rect().y_range());
        let id = self.list_id.with(("toggle", &row.id));
        // The keyboard has ← and → on the header's button instead.
        let response = ui
            .interact(rect, id, egui::Sense::CLICK)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let does = if row.open { "Close" } else { "Open" };
        let name = format!("{does} {}", row.label);
        super::labeled(&response, egui::Role::Button, true, &name);
        if response.clicked() {
            self.toggled.borrow_mut().push(row.id.clone());
        }
    }

    /// The header of the group at `index`, one button of its programs'
    /// icons and its name, which switches the group, where it has a
    /// switch. While it holds the keyboard, ← closes the group and → opens
    /// it (`lists.md`).
    fn paint_header(&self, index: usize, ui: &mut egui::Ui) {
        let row = &self.rows[index];
        let icons = self.icons[index].as_slice();
        let count = row
            .count
            .map(|count| CountBubble::new(ui, self.theme, count));
        let name = counted_name(&row.label, count.as_ref());
        let switch = row.switch.as_ref();
        let on = switch.is_some_and(|switch| switch.on);
        let end = RowEnd {
            icon: switch.filter(|switch| switch.on).map(|switch| &switch.icon),
            count,
        };
        let compact = row.compact && end.count.is_some() && !icons.is_empty();
        let text = if compact { "" } else { row.label.as_str() };
        let lead = Some(RowLead::Textures(icons));
        // However long the name, some of the row is left to click.
        let room = super::elide::room_before(ui, 1);
        let (response, cut) = ui
            .scope(|ui| {
                ui.set_max_width(room.max(0.0));
                cut_row_button(ui, text, false, lead, end)
            })
            .inner;
        super::selected(&response, egui::Role::Button, true, on, &name);
        if on {
            let pen = Pen::new(ui.painter());
            let edge = to_egui_color(self.theme.palette().accent_line);
            let edge = pen.stroke(Points::from(Line::Hairline), edge);
            let radius = Points::from(Radius::Xs);
            pen.rect_stroke(response.rect, radius, edge, egui::StrokeKind::Inside);
        }
        match switch {
            Some(switch) => crate::surface::tip(ui, &response, switch.tip()),
            None if cut || compact => crate::surface::tip(ui, &response, &name),
            None => {}
        }
        if response.has_focus() {
            self.focused.set(true);
        }
        if header_keys_toggle(ui, &response, row.open) {
            self.toggled.borrow_mut().push(row.id.clone());
        }
        if response.clicked() && switch.is_some_and(|switch| switch.blocked.is_none()) {
            *self.switched.borrow_mut() = Some(row.id.clone());
        }
    }

    fn paint_row(&self, index: usize, tree_focused: bool, ui: &mut egui::Ui) {
        let row = &self.rows[index];
        let label = row.label.as_str();
        if row.group {
            self.paint_header(index, ui);
            return;
        }
        let count = row
            .count
            .map(|count| CountBubble::new(ui, self.theme, count));
        if let Some(menu) = &row.menu {
            let rename = self.rename.borrow_mut().take_if(|r| r.id == row.id);
            if let Some(rename) = rename {
                let did = rename_field(ui, self.theme, self.list_id, &menu.path, rename);
                self.renamed.set(did);
                return;
            }
        }
        let is_selected = self.selected == Some(&row.id);
        let icons = self.icons[index].as_slice();
        let lead = icons.get(..1).map(RowLead::Textures);
        let response = list_row_icon_response(ui, label, is_selected, lead, count);
        if response.has_focus() {
            self.focused.set(true);
        }
        if response.clicked() {
            *self.clicked.borrow_mut() = Some(row.id.clone());
        }
        if let Some(menu) = &row.menu {
            let keyed_focus = response.has_focus() || tree_focused;
            if let Some(command) = macro_row_menu(ui, self.theme, &response, keyed_focus, menu) {
                *self.menu_pick.borrow_mut() = Some((menu.path.clone(), command));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_row_stays_one_line_inside_its_width() {
        let ctx = egui::Context::default();
        let long = "A name far too long for the panel it is listed in";
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_max_width(120.0);
            let short = list_row_response(ui, "Bag", false).rect;
            let cut = list_row_response(ui, long, false).rect;
            assert_eq!(cut.height(), short.height(), "one line");
            assert!(cut.width() <= 120.0, "{} fits the panel", cut.width());
            let icon = || Some(RowLead::Textures(&[egui::TextureId::Managed(0)]));
            let short = list_row_icon_response(ui, "Bag", false, icon(), None).rect;
            let cut = list_row_icon_response(ui, long, false, icon(), None).rect;
            assert_eq!(cut.height(), short.height(), "one line beside an icon");
            assert!(cut.width() <= 120.0, "{} fits the panel", cut.width());
            let twelve = CountBubble::new(ui, &Theme::default(), 12);
            let counted = list_row_icon_response(ui, long, false, icon(), Some(twelve)).rect;
            assert_eq!(counted.height(), short.height(), "one line with a count");
            assert!(counted.width() <= 120.0, "{} fits", counted.width());
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn filter_matches_casefolded_subsequence_trimmed() {
        let cases = [
            ("", "Farm", true),
            ("  ", "Farm", true),
            ("fm", "Farm", true),
            ("FM", "farm", true),
            ("frm", "Farm", true),
            ("farms", "Farm", false),
            ("xyz", "Farm", false),
            ("  fm  ", "Farm", true),
            // Plain lowercase folding (today's fuzzy): ß does not
            // expand to ss here — name *keys* fold fully, filters
            // fold per char as they always have.
            ("ss", "Straße", false),
            ("STRASSE", "Straße", false),
            ("straße", "Straße", true),
        ];
        for (query, label, want) in cases {
            assert_eq!(
                name_matches(query, label),
                want,
                "query {query:?} against {label:?}"
            );
        }
    }

    #[test]
    fn a_sentence_matches_only_the_whole_query() {
        let help = "How long the click marker stays, in milliseconds.";
        for (query, want) in [("", true), (" CLICK marker ", true), ("tray", false)] {
            assert_eq!(text_matches(query, help), want, "{query:?}");
        }
        assert!(name_matches("tray", help), "as a name it would match");
    }

    #[test]
    fn a_row_with_an_icon_is_wider_than_the_same_label_plain() {
        let ctx = egui::Context::default();
        let tex = ctx.load_texture(
            "program-icon-test",
            egui::ColorImage::filled([2, 2], egui::Color32::RED),
            egui::TextureOptions::LINEAR,
        );
        let mut with_icon = None;
        let mut without_icon = None;
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            with_icon = Some(
                list_row_icon_response(
                    ui,
                    "Game",
                    true,
                    Some(RowLead::Textures(&[tex.id()])),
                    None,
                )
                .rect,
            );
            without_icon = Some(list_row_icon_response(ui, "Game", false, None, None).rect);
        });
        let icon_rect = with_icon.expect("icon row");
        let plain_rect = without_icon.expect("plain row");
        assert!(
            icon_rect.width() > plain_rect.width() + sqyre_theme::Size::Icon.points() - 1.0,
            "the icon row is wider than the same label plain: {} vs {}",
            icon_rect.width(),
            plain_rect.width()
        );
        out.drop_without_applying_deltas();
    }

    #[test]
    fn row_menu_offers_only_the_kinds_row_commands() {
        let macro_items = row_menu_items(EntityKind::Macro);
        let labels: Vec<&str> = macro_items.iter().map(|i| i.label).collect();
        assert_eq!(labels, ["Duplicate", "Rename", "Delete"]);
        let action_items = row_menu_items(EntityKind::Action);
        let labels: Vec<&str> = action_items.iter().map(|i| i.label).collect();
        assert_eq!(labels, ["Duplicate", "Delete"]);
    }
}
