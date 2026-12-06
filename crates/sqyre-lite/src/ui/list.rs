//! [`sqyre_list`]: scrollable vertical list inside [`sqyre_scroll_area`].

use eframe::egui::Ui;

use crate::ui::sqyre_scroll_area;
use crate::ui::ui_vars::DEFAULT_DRAG_SCROLL;

/// Only-`egui` scrollable list: vertical stack inside [`sqyre_scroll_area`].
pub fn sqyre_list(ui: &mut Ui, add_items: impl FnOnce(&mut Ui)) {
    sqyre_scroll_area(DEFAULT_DRAG_SCROLL).show(ui, |ui| ui.vertical(add_items));
}
