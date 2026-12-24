//! The one card frame: a grouped block of fields (a nested struct's
//! fields in a form) in the section chrome — accent-wash fill,
//! accent-selected hairline, `Radius::Sm` (today's `section.rs`
//! card frame, on theme steps).

use sqyre_theme::{Line, Radius, Theme};

use crate::shell::to_egui_color;

/// Framed card for grouped fields, as wide as they are (`layout.md`).
pub(crate) fn card(ui: &mut egui::Ui, theme: &Theme, contents: impl FnOnce(&mut egui::Ui)) {
    card_frame(ui, theme).show(ui, contents);
}

fn card_frame(ui: &egui::Ui, theme: &Theme) -> egui::Frame {
    let p = theme.palette();
    egui::Frame::group(ui.style())
        .fill(to_egui_color(p.accent_wash))
        .stroke(egui::Stroke::new(
            Line::Hairline.width(),
            to_egui_color(p.accent_selected),
        ))
        .corner_radius(egui::CornerRadius::same(Radius::Sm.points() as u8))
}
