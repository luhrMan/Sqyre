//! The action types to add (`action-tree.md`): a searchable grid in the
//! sections of their categories, each type its tree badge and its name.

use sqyre_domain::{action_type_table, ActionCategory, ActionType, ActionTypeMeta, OwnSort};
use sqyre_theme::{Size, Theme};

use super::combo::{keep_width, searched, Highlight, Searched, NO_OPTIONS};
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
    // As many columns as hold the widest name, sharing the whole width.
    let gap = ui.spacing().item_spacing.x;
    let room = ui.available_width();
    let labels = action_type_table().iter().map(|meta| meta.label);
    let widest = super::choice_width(ui, labels) + Size::Icon.points() + gap;
    let columns = icon_grid::columns(room, widest, gap);
    let width = (room + gap) / columns as f32 - gap;
    let of = Searched {
        id,
        list: "action types",
        empty: Some(NO_OPTIONS),
        columns,
        add: None,
    };
    let show = |ui: &mut egui::Ui, found: &[&ActionTypeMeta], highlight: Highlight| {
        let mut clicked = None;
        let mut index = 0;
        for section in found.chunk_by(|a, b| a.category == b.category) {
            let title = section[0].category.label();
            super::heading::section_heading(ui, theme, title, None, "", |_| {});
            for row in section.chunks(columns) {
                crate::layout::centred_row(ui, |ui| {
                    for meta in row {
                        let tile = type_tile(ui, theme, meta, width);
                        highlight.mark(ui, index, &tile);
                        if tile.clicked() {
                            clicked = Some(index);
                        }
                        index += 1;
                    }
                });
            }
        }
        clicked
    };
    let section = |meta: &&ActionTypeMeta| meta.category;
    let picked = searched(ui, theme, &of, found_types, |_| false, section, show);
    picked.map(|meta| meta.action_type)
}

/// One type, `width` wide: its badge, its name beside it, and what it does
/// in the tooltip.
fn type_tile(
    ui: &mut egui::Ui,
    theme: &Theme,
    meta: &ActionTypeMeta,
    width: f32,
) -> egui::Response {
    let padding = ui.spacing().button_padding;
    let gap = ui.spacing().item_spacing.x;
    let side = egui::Vec2::splat(Size::Icon.points());
    let height = ui.spacing().interact_size.y.max(side.y + padding.y * 2.0);
    let tile = super::button::button_box(ui, egui::vec2(width, height), true, false);
    let inner = tile.rect.shrink2(padding);
    let badge = egui::Align2::LEFT_CENTER.align_size_within_rect(side, inner);
    let fill = super::tree::pastel(meta.category, &theme.palette().action_pastels);
    let icon = ActionIconSpec::for_type(meta.action_type);
    super::tree::paint_badge(ui.painter(), badge, &icon, fill);

    let font = egui::TextStyle::Body.resolve(ui.style());
    let color = ui.style().interact(&tile).text_color();
    let left = badge.right() + gap;
    let shown = super::elide::elided_shown(ui, meta.label, &font, inner.right() - left);
    let pen = Pen::new(ui.painter());
    let cut = shown != meta.label;
    let galley = pen.layout_no_wrap(shown, font, color);
    let top = inner.center().y - galley.size().y / 2.0;
    pen.galley(egui::pos2(left, top), galley, color);

    super::labeled(&tile, egui::Role::Button, true, meta.label);
    crate::surface::Surface::tooltip(&tile).show(ui, |ui| {
        if cut {
            ui.label(meta.label);
        }
        ui.label(meta.description);
    });
    tile
}
