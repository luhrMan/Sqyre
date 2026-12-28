//! The one card frame: a grouped block of fields (a nested struct's
//! fields in a form) in the section chrome — accent-wash fill,
//! accent-selected hairline, `Radius::Sm` (today's `section.rs`
//! card frame, on theme steps).

use sqyre_theme::{Color, Line, Radius, Theme};

use crate::shell::to_egui_color;

/// Framed card for grouped fields, across the form's width (`layout.md`).
pub(crate) fn card(ui: &mut egui::Ui, theme: &Theme, contents: impl FnOnce(&mut egui::Ui)) {
    card_frame(ui, theme).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        contents(ui);
    });
}

/// A [`card`] in the colour of what it groups: `fill` inside a line of
/// `line`.
pub(crate) fn tinted_card(
    ui: &mut egui::Ui,
    theme: &Theme,
    fill: Color,
    line: Color,
    contents: impl FnOnce(&mut egui::Ui),
) {
    let stroke = egui::Stroke::new(Line::Hairline.width(), to_egui_color(line));
    card_frame(ui, theme)
        .fill(to_egui_color(fill))
        .stroke(stroke)
        .show(ui, contents);
}

/// How far a [`card`]'s contents stand in from its edge.
pub(crate) fn card_inset(ui: &egui::Ui) -> f32 {
    f32::from(ui.spacing().window_margin.left) + Line::Hairline.width()
}

fn card_frame(ui: &egui::Ui, theme: &Theme) -> egui::Frame {
    let p = theme.palette();
    egui::Frame::group(ui.style())
        .inner_margin(ui.spacing().window_margin)
        .fill(to_egui_color(p.accent_wash))
        .stroke(egui::Stroke::new(
            Line::Hairline.width(),
            to_egui_color(p.accent_selected),
        ))
        .corner_radius(egui::CornerRadius::same(Radius::Sm.points() as u8))
}
