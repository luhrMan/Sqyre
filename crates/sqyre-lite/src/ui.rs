//! Sqyre egui-native constructors (sqyre-lite).
//!
//! Only `egui` natives are used. Natives that appear more than once are
//! extracted here so future edits apply everywhere.

use eframe::egui;
use egui::scroll_area::{DragScroll, ScrollSource};
use egui::{Align2, Area, CentralPanel, Id, Panel, ScrollArea, Ui, Vec2};

/// Sqyre default for every [`ScrollArea`]: allow click-drag scrolling.
pub const DEFAULT_DRAG_SCROLL: DragScroll = DragScroll::Always;

/// Only-`egui` `ScrollArea`, pre-configured with Sqyre defaults.
///
/// `drag` controls click-drag scrolling; pass [`DragScroll::Never`] to disable.
pub fn sqyre_scroll_area(drag: DragScroll) -> ScrollArea {
    ScrollArea::vertical().scroll_source(ScrollSource {
        drag,
        ..Default::default()
    })
}

/// Reusable "Main page" shell. Scaffolding only; region contents are empty.
///
/// Layout (egui natives, panels push neighbors when expanded/resized):
/// - **Top toolbar** (`Panel::top`): spans the full window width; added first.
/// - **Left panel** (`Panel::left`): collapsible, resizable, initially expanded.
/// - **Right panel** (`Panel::right`): collapsible, resizable, initially expanded.
/// - **Middle pane** (`CentralPanel`): pushed inward by toolbar + side panels.
/// - **Floating buttons** (`Area`, `Align2::RIGHT_BOTTOM`): bottom-right just
///   left of the right panel; pushed when the right panel grows/shrinks.
///
/// Collapsible state uses egui's own persisted storage keyed by `id`.
/// Scrollable regions go through [`sqyre_scroll_area`].
pub fn sqyre_main_page(
    ui: &mut Ui,
    id: Id,
    add_toolbar: impl FnOnce(&mut Ui),
    add_left: impl FnOnce(&mut Ui),
    add_right: impl FnOnce(&mut Ui),
    add_center: impl FnOnce(&mut Ui),
    add_floating_buttons: impl FnOnce(&mut Ui),
) {
    // Top toolbar spans the whole window width: added before any side panel.
    Panel::top(id.with("toolbar")).show(ui, add_toolbar);

    let left_key = id.with("left_expanded");
    let mut left_expanded = panel_expanded(ui, left_key, true);
    Panel::left(id.with("left"))
        .resizable(true)
        .show_collapsible(ui, &mut left_expanded, |ui| {
            sqyre_scroll_area(DEFAULT_DRAG_SCROLL).show(ui, add_left);
        });
    set_panel_expanded(ui, left_key, left_expanded);

    let right_key = id.with("right_expanded");
    let mut right_expanded = panel_expanded(ui, right_key, true);
    Panel::right(id.with("right"))
        .resizable(true)
        .show_collapsible(ui, &mut right_expanded, |ui| {
            sqyre_scroll_area(DEFAULT_DRAG_SCROLL).show(ui, add_right);
        });
    set_panel_expanded(ui, right_key, right_expanded);

    CentralPanel::default().show(ui, |ui| {
        // Bounds of the middle pane (after toolbar + side panels reserve space).
        let floating_bounds = ui.max_rect();
        sqyre_scroll_area(DEFAULT_DRAG_SCROLL).show(ui, add_center);

        // Floating buttons: bottom-right, just left of the right panel.
        Area::new(id.with("floating_buttons"))
            .anchor(Align2::RIGHT_BOTTOM, Vec2::ZERO)
            .constrain_to(floating_bounds)
            .show(ui.ctx(), add_floating_buttons);
    });
}

fn panel_expanded(ui: &Ui, key: Id, default: bool) -> bool {
    ui.ctx()
        .data_mut(|d| d.get_persisted(key))
        .unwrap_or(default)
}

fn set_panel_expanded(ui: &Ui, key: Id, expanded: bool) {
    ui.ctx().data_mut(|d| d.insert_persisted(key, expanded));
}
