//! The one card frame: a tag filter's items, in its colour
//! (`layout.md`).

use sqyre_theme::{Color, Line, Radius};

use crate::shell::to_egui_color;

/// A card around what `contents` shows, as wide as it: `fill` inside a
/// line of `line`.
pub(crate) fn tinted_card(
    ui: &mut egui::Ui,
    fill: Color,
    line: Color,
    contents: impl FnOnce(&mut egui::Ui),
) {
    let stroke = egui::Stroke::new(Line::Hairline.width(), to_egui_color(line));
    egui::Frame::group(ui.style())
        .inner_margin(ui.spacing().window_margin)
        .fill(to_egui_color(fill))
        .stroke(stroke)
        .corner_radius(egui::CornerRadius::same(Radius::Sm.points() as u8))
        .show(ui, contents);
}
