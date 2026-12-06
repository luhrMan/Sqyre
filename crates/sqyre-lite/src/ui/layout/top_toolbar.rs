//! [`sqyre_top_toolbar`]: top-toolbar layout (two rows).

use eframe::egui;
use egui::{Id, Panel, Ui};

use crate::ui::sqyre_frameless_button;
use crate::ui::ui_vars::{
    COLLAPSE_LEFT_ICON, COLLAPSE_LEFT_TIP, COLLAPSE_RIGHT_ICON, COLLAPSE_RIGHT_TIP,
    EXPAND_LEFT_ICON, EXPAND_LEFT_TIP, EXPAND_RIGHT_ICON, EXPAND_RIGHT_TIP,
};

/// Only-`egui` top toolbar (`Panel::top`, spans full window width).
///
/// Two rows. Top row: Sqyre brand icon top-left + caller `add_toolbar`.
/// Bottom row: frameless collapse/expand for the left panel bottom-left +
/// for the right panel bottom-right.
///
/// Reads `left_expanded` / `right_expanded` to pick icons and writes back the
/// toggled value when a collapse/expand button is clicked; `id` keys the
/// `Panel::top`. Added before any side panel.
pub fn sqyre_top_toolbar(
    ui: &mut Ui,
    id: Id,
    left_expanded: &mut bool,
    right_expanded: &mut bool,
    add_toolbar: impl FnOnce(&mut Ui),
) {
    Panel::top(id.with("toolbar")).show(ui, |ui| {
        ui.vertical(|ui| {
            // Top row: brand icon top-left + caller toolbar contents.
            ui.horizontal(|ui| {
                crate::ui::theme::brand::sqyre_brand_icon(ui);
                add_toolbar(ui);
            });

            // Bottom row: collapse/expand buttons bottom-left / bottom-right.
            ui.horizontal(|ui| {
                // Left-panel collapse/expand; bottom-left of the top panel.
                let (left_glyph, left_tip) = if *left_expanded {
                    (COLLAPSE_LEFT_ICON, COLLAPSE_LEFT_TIP)
                } else {
                    (EXPAND_LEFT_ICON, EXPAND_LEFT_TIP)
                };
                if sqyre_frameless_button(ui, left_glyph, left_tip).clicked() {
                    *left_expanded = !*left_expanded;
                }

                // Right-panel collapse/expand; right-justified, bottom-right.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (right_glyph, right_tip) = if *right_expanded {
                        (COLLAPSE_RIGHT_ICON, COLLAPSE_RIGHT_TIP)
                    } else {
                        (EXPAND_RIGHT_ICON, EXPAND_RIGHT_TIP)
                    };
                    if sqyre_frameless_button(ui, right_glyph, right_tip).clicked() {
                        *right_expanded = !*right_expanded;
                    }
                });
            });
        });
    });
}
