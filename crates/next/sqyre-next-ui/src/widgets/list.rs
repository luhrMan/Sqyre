//! The one list (lists.md): search row, selectable rows with row
//! menus, and virtualized long lists. Placement is the renderer's:
//! `New` in the search row, a row's commands in its row menu — the
//! app hands over state and its kind, never a menu of its own.

use sqyre_next_domain::{EntityKind, OpKind};

use super::drawn::Points;
use super::icon::{glyph, ButtonIcon};
use crate::intent::Command;
use crate::path::Path;
use crate::surface;

/// A vertical scroll area with no shrinking: the panel owns the
/// height, the list owns the overflow.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn scroll_vertical<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, add)
        .inner
}

/// One selectable list row. Returns whether it was clicked.
pub(crate) fn list_row(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
    list_row_response(ui, label, selected).clicked()
}

/// [`list_row`] with its response, for callers that hover-anchor
/// a tooltip to the row.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn list_row_response(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    // A long row label is cut short in the panel, with its whole
    // text as its accessible name and on hover (`surfaces.md`).
    let shown = super::elide::elided_shown(ui, label, ui.available_width());
    let response = ui.selectable_label(selected, &shown);
    if shown != label {
        super::selected(&response, egui::Role::Button, true, selected, label);
        super::elide::hover_shows_full(ui, &response, label);
    }
    response
}

/// A long list over cached rows: only the visible window's rows are
/// laid out (`ScrollArea::show_rows`), each at the interact height.
///
/// Keys (`lists.md`): while a row holds the keyboard focus,
/// ↑/↓ step the selection — the step is returned for the caller
/// to apply over its selectable rows (wrapping, skipping
/// headers); Enter opens the focused row by egui's own button
/// activation. A selection that changed since last frame
/// scrolls into view once.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn virtual_list(
    ui: &mut egui::Ui,
    total_rows: usize,
    row_height: Points,
    selected: Option<usize>,
    mut render_row: impl FnMut(&mut egui::Ui, usize) -> bool,
) -> i32 {
    let scroll_id = ui.make_persistent_id("virtual-list-scroll");
    let prev_selected: Option<usize> =
        super::coord::temp_state(ui.ctx(), scroll_id.with("selected"));
    let viewport: f32 = super::coord::temp_state(ui.ctx(), scroll_id.with("viewport"));
    // A selection made from outside the list scrolls into view once
    // (lists.md): centre the offset on it. The offset is known before
    // the rows lay out, so the builder carries it this frame (the
    // selected row itself may be rows below the visible window).
    let mut area = egui::ScrollArea::vertical()
        .id_salt(scroll_id)
        .auto_shrink([false, false]);
    if selected != prev_selected {
        if let Some(index) = selected {
            let offset =
                (index as f32 * row_height.get() - (viewport - row_height.get()) / 2.0).max(0.0);
            area = area.vertical_scroll_offset(offset);
        }
        super::coord::set_temp_state(ui.ctx(), scroll_id.with("selected"), selected);
    }
    let mut any_focused = false;
    let output = area.show_rows(ui, row_height.get(), total_rows, |ui, range| {
        for index in range {
            if render_row(ui, index) {
                any_focused = true;
            }
        }
    });
    super::coord::set_temp_state(
        ui.ctx(),
        scroll_id.with("viewport"),
        output.inner_rect.height(),
    );
    if any_focused {
        if ui.input_mut(|i| crate::view::take_key(&mut i.events, egui::Key::ArrowDown)) {
            return 1;
        }
        if ui.input_mut(|i| crate::view::take_key(&mut i.events, egui::Key::ArrowUp)) {
            return -1;
        }
    }
    0
}

/// Name order in a named list's search row (lists.md): A–Z by
/// default, Z–A when chosen. Saved per list (in settings, once
/// `next-app`'s settings types land; the choice itself lives in
/// the app's view state either way).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SortDir {
    #[default]
    Ascending,
    Descending,
}

impl SortDir {
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }

    /// The sort button's accessible name: the order in effect,
    /// scoped by list — a page can show two sorted lists at once
    /// (the Data Editor's program list beside an entity list).
    pub(crate) fn name_for(self, list: &str) -> String {
        match self {
            Self::Ascending => format!("Sorted {list} A to Z"),
            Self::Descending => format!("Sorted {list} Z to A"),
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::Ascending => glyph::SORT_ASCENDING,
            Self::Descending => glyph::SORT_DESCENDING,
        }
    }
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

/// The search row at a list's top (lists.md): magnifier, field,
/// clear, then the list's actions — the sort toggle when the list
/// is name-sorted (`sort` given), expand/collapse all when it is
/// grouped (`any_collapsed`: whether any group is closed), `New`
/// when `show_new`. The row is always there, even over an empty
/// list. The field's hint (`Search {list}`) shows while it is
/// empty and is its accessible name (`surfaces.md`).
pub(crate) fn search_row(
    ui: &mut egui::Ui,
    list: &str,
    query: &mut String,
    sort: Option<&mut SortDir>,
    show_new: bool,
    any_collapsed: Option<bool>,
) -> SearchRowOutcome {
    let mut outcome = SearchRowOutcome::default();
    ui.horizontal(|ui| {
        // Decorative magnifier: the field itself carries the name.
        super::icon::action_icon(
            ui,
            &super::icon::ActionIconSpec::Glyph(glyph::MAGNIFYING_GLASS),
            Points::from(sqyre_next_theme::Size::Icon),
            ui.visuals().weak_text_color(),
        );
        let label = format!("Search {list}");
        // Bound the editor by the buttons actually shown beside it,
        // so the row can never grow the panel past its edge (the
        // slice's clipping lesson).
        let buttons = 1
            + usize::from(!query.is_empty())
            + usize::from(sort.is_some())
            + usize::from(any_collapsed.is_some())
            + usize::from(show_new);
        // Last frame's focus, kept in egui memory: egui surrenders
        // a focused field's focus on Esc before the frame paints,
        // so only the previous frame still knows this field held
        // the keyboard when the Esc press lands.
        let focus_key = ui.make_persistent_id(("search-row-focus", list));
        let was_focused: Option<egui::Id> = super::coord::temp_state(ui.ctx(), focus_key);
        let response = super::singleline_bounded_hinted_response(
            ui,
            &label,
            query,
            super::bare_icon_width(ui) * buttons as f32,
        );
        // `/` focuses this search unless another field has focus
        // (surfaces.md).
        let slash = !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key {
                            key: egui::Key::Slash,
                            pressed: true,
                            ..
                        }
                    )
                })
            });
        if slash {
            response.request_focus();
        }
        if response.changed() {
            outcome.changed = true;
        }
        // Esc clears a typed query (surfaces.md, as the palette's
        // field does): while this field holds the keyboard the
        // press is this row's, taken so no other surface acts on
        // it this frame; with the query already empty it falls
        // through to the shell's next step.
        if was_focused == Some(response.id)
            && !query.is_empty()
            && ui.input_mut(|i| crate::view::take_key(&mut i.events, egui::Key::Escape))
        {
            query.clear();
            outcome.changed = true;
        }
        super::coord::set_temp_state(
            ui.ctx(),
            focus_key,
            response.has_focus().then_some(response.id),
        );
        if !query.is_empty() && super::icon_button(ui, &ButtonIcon::Glyph(glyph::X), "Clear search")
        {
            query.clear();
            outcome.changed = true;
        }
        if let Some(sort) = sort {
            let name = sort.name_for(list);
            if super::icon_button(ui, &ButtonIcon::Glyph(sort.glyph()), &name) {
                *sort = sort.toggled();
                outcome.changed = true;
            }
        }
        // Expand or collapse all (lists.md): a grouped list's
        // toggle, labelled by what it will do — expand while any
        // group is closed, else collapse.
        if let Some(any_collapsed) = any_collapsed {
            let (icon, name) = if any_collapsed {
                (glyph::TREE_STRUCTURE, "Expand all")
            } else {
                (glyph::SQUARE_SPLIT_VERTICAL, "Collapse all")
            };
            if super::icon_button(ui, &ButtonIcon::Glyph(icon), name) {
                outcome.expand_clicked = true;
            }
        }
        if show_new
            && super::icon_button(ui, &ButtonIcon::Glyph(glyph::PLUS), &format!("New {list}"))
        {
            outcome.new_clicked = true;
        }
    });
    outcome
}

/// One entry of a row menu, built by the renderer from the row
/// kind's ops.
#[derive(Clone, Debug)]
pub(crate) struct MenuItem {
    pub command: Command,
    pub label: &'static str,
    pub icon: ButtonIcon,
}

/// The row-menu entries `kind` allows, in menu order: `New` lives
/// in the search row and `Move` is drag-and-drop, never menu rows.
pub(crate) fn row_menu_items(kind: EntityKind) -> Vec<MenuItem> {
    fn item(op: OpKind) -> Option<MenuItem> {
        let (command, label, icon) = match op {
            OpKind::Duplicate => (Command::Duplicate, "Duplicate", glyph::COPY),
            OpKind::Rename => (Command::Rename, "Rename", glyph::PENCIL),
            OpKind::Delete => (Command::Delete, "Delete", glyph::TRASH),
            OpKind::New | OpKind::Move => return None,
        };
        Some(MenuItem {
            command,
            label,
            icon: ButtonIcon::Glyph(icon),
        })
    }
    kind.ops().iter().filter_map(|&op| item(op)).collect()
}

/// Open on a secondary click on the row, or Shift+F10 while the row
/// holds focus (surfaces.md). The anchor is the pointer for a
/// click, the row's rect for the keyboard.
fn row_menu_open(ui: &egui::Ui, row: &egui::Response) -> (bool, egui::PopupAnchor) {
    let secondary = row.secondary_clicked();
    // The event itself, not the modifiers snapshot: a pressed
    // Shift+F10 key event is the chord, wherever it is seen.
    let keyed = row.has_focus()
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
        egui::PopupAnchor::ParentRect(row.rect)
    };
    (secondary || keyed, anchor)
}

/// One selectable row with its row menu: returns whether the row
/// was clicked, the picked menu command if any, and whether the
/// row holds the keyboard focus (the list's arrow keys,
/// `lists.md`). `id` is the row's `Path` as an egui `Id` (its
/// menu state keys by it).
pub(crate) fn menu_row(
    ui: &mut egui::Ui,
    path: &Path,
    label: &str,
    selected: bool,
    items: &[MenuItem],
) -> (bool, Option<Command>, bool) {
    let response = list_row_response(ui, label, selected);
    let clicked = response.clicked();
    let (open_now, anchor) = row_menu_open(ui, &response);
    let id = ui.make_persistent_id(path);
    let mut picked = None;
    surface::Surface::context_menu(id, anchor, open_now).show(ui, |ui| {
        for item in items {
            if super::button(ui, &item.icon, item.label) {
                picked = Some(item.command);
                surface::close_popups(ui.ctx());
            }
        }
    });
    (clicked, picked, response.has_focus())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn row_menu_offers_only_the_kinds_row_commands() {
        let macro_items = row_menu_items(EntityKind::Macro);
        let labels: Vec<&str> = macro_items.iter().map(|i| i.label).collect();
        assert_eq!(labels, ["Duplicate", "Rename", "Delete"]);
        let action_items = row_menu_items(EntityKind::Action);
        let labels: Vec<&str> = action_items.iter().map(|i| i.label).collect();
        assert_eq!(labels, ["Duplicate", "Delete"]);
    }
}
