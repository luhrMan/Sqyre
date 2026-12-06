//! [`sqyre_panel_top`]: per-panel top toolbar inside a side panel.

use eframe::egui::{Panel, Ui};

/// Only-`egui` per-panel top toolbar (`Panel::top` inside a side panel).
pub fn sqyre_panel_top(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    Panel::top(ui.id().with("panel_toolbar")).show(ui, add_contents);
}
