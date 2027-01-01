//! The action types in the sections of their categories, each its tree
//! badge and its name: a searchable popup of those to add
//! (`action-tree.md`), and a list to select one in.

use sqyre_domain::{action_type_table, ActionCategory, ActionType, ActionTypeMeta, OwnSort};
use sqyre_theme::{Size, Theme};

use super::combo::{
    grid_sections, keep_width, searched_sections, titled_sections, Searched, NO_OPTIONS,
};
use super::drawn::Pen;
use super::icon::ActionIconSpec;
use super::icon_grid;

/// The types whose name matches `query`, category by category, each in the
/// order of `sort`.
fn found_types(query: &str, sort: OwnSort) -> Vec<&'static ActionTypeMeta> {
    let of = |category: ActionCategory| {
        let types = action_type_table().iter();
        let of = types.filter(|meta| meta.category == category);
        let found = of.filter(|meta| crate::name_matches(query, meta.label));
        let mut found: Vec<&ActionTypeMeta> = found.collect();
        sort.sort(&mut found, |meta| meta.label);
        found
    };
    ActionCategory::ALL.iter().copied().flat_map(of).collect()
}

/// The contents of the popup that adds an action, keyed by `id`. Returns
/// the type picked; closing the popup is the caller's.
pub(crate) fn action_type_picker(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
) -> Option<ActionType> {
    keep_width(ui, super::pair_cap(ui, 1));
    let labels = action_type_table().iter().map(|meta| meta.label);
    let (columns, width) = tile_columns(ui, labels);
    let of = Searched {
        id,
        list: "action types",
        empty: Some(NO_OPTIONS),
        add: None,
    };
    let title = |meta: &&ActionTypeMeta| meta.category.label();
    let picked = searched_sections(ui, theme, &of, found_types, title, columns, |ui, meta| {
        type_tile(ui, theme, meta, meta.label, false, width)
    });
    picked.map(|meta| meta.action_type)
}

/// One action type in a list to select it in.
#[derive(Clone, Copy, Debug)]
pub struct ActionTypeRow {
    pub action_type: ActionType,
    pub selected: bool,
    /// Its name is followed by "(changed)".
    pub changed: bool,
}

/// `name` as a changed type shows it.
fn changed_label(name: &str) -> String {
    format!("{name} (changed)")
}

/// `rows`, those of a category together, as the popup that adds an action
/// shows them. Returns the type to select: the one clicked, or the one an
/// arrow key goes to while one of them holds the keyboard. Empty space of
/// the list is the second value (`lists.md`).
pub(crate) fn action_type_list(
    ui: &mut egui::Ui,
    theme: &Theme,
    rows: &[ActionTypeRow],
    id: egui::Id,
) -> (Option<ActionType>, bool) {
    // Room for every mark, so that a change moves nothing.
    let labels: Vec<String> = action_type_table()
        .iter()
        .map(|meta| changed_label(meta.label))
        .collect();
    let (columns, width) = tile_columns(ui, labels.iter().map(String::as_str));
    let title = |row: &ActionTypeRow| row.action_type.meta().category.label();
    let mut did = icon_grid::GridDid::default();
    let mut places = Vec::new();
    let viewport = ui.clip_rect();
    let empty = super::list::sense_empty(ui, viewport, id);
    did.picked = titled_sections(ui, theme, rows, title, columns, |ui, _, row| {
        let meta = row.action_type.meta();
        let label = if row.changed {
            changed_label(meta.label)
        } else {
            meta.label.to_string()
        };
        let tile = type_tile(ui, theme, meta, &label, row.selected, width);
        did.focused |= tile.has_focus();
        places.push(tile.rect);
        tile
    });
    let away = empty.clicked_empty(ui, viewport, did.picked.is_some());
    let selected = rows.iter().position(|row| row.selected);
    let sections = grid_sections(rows, |row| (title(row), columns));
    let Some(next) = did.next_by_keys(ui, selected, sections, rows.len()) else {
        return (None, away);
    };
    // An arrow key may reach one that is scrolled out of sight.
    ui.scroll_to_rect(places[next], None);
    (Some(rows[next].action_type), false)
}

/// As many columns as hold the widest of `labels` in a tile, and how wide
/// each is, sharing the whole width.
fn tile_columns<'a>(ui: &egui::Ui, labels: impl Iterator<Item = &'a str>) -> (usize, f32) {
    let gap = ui.spacing().item_spacing.x;
    let room = ui.available_width();
    let widest = super::choice_width(ui, labels) + Size::Icon.points() + gap;
    let columns = icon_grid::columns(room, widest, gap);
    (columns, (room + gap) / columns as f32 - gap)
}

/// One type, `width` wide: its badge, `label` beside it, and what it does
/// in the tooltip.
fn type_tile(
    ui: &mut egui::Ui,
    theme: &Theme,
    meta: &ActionTypeMeta,
    label: &str,
    selected: bool,
    width: f32,
) -> egui::Response {
    let padding = ui.spacing().button_padding;
    let gap = ui.spacing().item_spacing.x;
    let side = egui::Vec2::splat(Size::Icon.points());
    let height = ui.spacing().interact_size.y.max(side.y + padding.y * 2.0);
    let tile = super::button::button_box(ui, egui::vec2(width, height), true, false);
    let visuals = ui.style().interact_selectable(&tile, selected);
    if selected {
        let pen = Pen::new(ui.painter());
        icon_grid::paint_cell_box(&pen, tile.rect, &visuals, visuals.bg_stroke);
    }
    let inner = tile.rect.shrink2(padding);
    let badge = egui::Align2::LEFT_CENTER.align_size_within_rect(side, inner);
    let fill = super::tree::pastel(meta.category, &theme.palette().action_pastels);
    let icon = ActionIconSpec::for_type(meta.action_type);
    super::tree::paint_badge(ui.painter(), badge, &icon, fill);

    let font = egui::TextStyle::Body.resolve(ui.style());
    let color = visuals.text_color();
    let left = badge.right() + gap;
    let shown = super::elide::elided_shown(ui, label, &font, inner.right() - left);
    let pen = Pen::new(ui.painter());
    let cut = shown != label;
    let galley = pen.layout_no_wrap(shown, font, color);
    let top = inner.center().y - galley.size().y / 2.0;
    pen.galley(egui::pos2(left, top), galley, color);

    super::selected(&tile, egui::Role::Button, true, selected, label);
    crate::surface::Surface::tooltip(&tile).show(ui, |ui| {
        if cut {
            ui.label(label);
        }
        ui.label(meta.description);
    });
    tile
}
