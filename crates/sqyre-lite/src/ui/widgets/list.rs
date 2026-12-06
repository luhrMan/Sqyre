//! [`sqyre_list`]: scrollable vertical list inside [`sqyre_scroll_area`].

use eframe::egui::{self, Ui};

use crate::ui::sqyre_scroll_area;
use crate::ui::ui_vars::{DEFAULT_DRAG_SCROLL, UI_UNIT};

/// Only-`egui` scrollable list: vertical stack inside [`sqyre_scroll_area`],
/// with `UI_UNIT` inside the outline + between items.
pub fn sqyre_list(ui: &mut Ui, add_items: impl FnOnce(&mut Ui)) {
    sqyre_scroll_area(DEFAULT_DRAG_SCROLL)
        .content_margin(egui::Margin::same(UI_UNIT as i8))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = UI_UNIT;
            ui.vertical(add_items);
        });
}
