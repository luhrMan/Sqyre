//! [`sqyre_separator`]: `egui::Separator` with padding/spacing + stroke from
//! the global `UI_UNIT`.
//!
//! egui's `SeparatorStyle` is *computed* (`spacing: 6.0`, noninteractive
//! stroke) and not settable on `egui::Style`; `Separator::spacing` per widget
//! is the way to derive it. `stroke` uses `visuals.noninteractive.bg_stroke`
//! (width `UI_UNIT` via `apply_theme::apply_unit`).

use eframe::egui::{self, Ui};

use crate::ui::ui_vars::UI_UNIT;

/// Vertical separator (horizontal line in a vertical layout) with derived
/// `spacing` + `UI_UNIT`; `stroke` from egui `SeparatorStyle`.
pub fn sqyre_separator(ui: &mut Ui) {
    ui.add_space(UI_UNIT);
    ui.add(egui::Separator::default().spacing(UI_UNIT * 6.0));
    ui.add_space(UI_UNIT);
}
