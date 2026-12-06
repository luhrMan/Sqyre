//! [`sqyre_side_panel`]: collapsible, resizable, width-clamped side panel.

use eframe::egui::{Panel, Ui};

use crate::ui::ui_vars::{PANEL_MAX_FRAC, PANEL_MIN_FRAC};
use crate::ui::{sqyre_list, sqyre_panel_top};

/// Only-`egui` collapsible, resizable side panel, clamped to
/// [`PANEL_MIN_FRAC`]..[`PANEL_MAX_FRAC`] of current window width.
/// Contents are scrollable via [`sqyre_scroll_area`](crate::ui::sqyre_scroll_area).
///
/// Structure (egui order): per-panel top toolbar, bottom bar, scrollable list.
pub fn sqyre_side_panel(
    ui: &mut Ui,
    panel: Panel,
    is_expanded: &mut bool,
    add_panel_toolbar: impl FnOnce(&mut Ui),
    add_list: impl FnOnce(&mut Ui),
    add_panel_bottom: impl FnOnce(&mut Ui),
) {
    // Full window width (not `content_rect`, which shrinks as panels are added).
    let window_width = ui.ctx().viewport_rect().width();
    panel
        .resizable(true)
        .min_size(PANEL_MIN_FRAC * window_width)
        .max_size(PANEL_MAX_FRAC * window_width)
        .show_collapsible(ui, is_expanded, |ui| {
            sqyre_panel_top(ui, add_panel_toolbar); // per-panel top toolbar
                                                    // Bottom bar across the panel, below the scrollable list.
            Panel::bottom(ui.id().with("panel_bottom")).show(ui, add_panel_bottom);
            sqyre_list(ui, add_list); // contents are lists
        });
}
