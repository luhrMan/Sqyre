//! The colour picker a colour field's button opens.

use sqyre_domain::Rgb;

use super::button::RowIcon;
use super::icon::glyph;
use crate::surface;

/// The colour picker as a bare trailing icon slot beside a text editor: a
/// swatch of `current`, or a palette while the field holds no colour of its
/// own, opening egui's picker. Returns the colour once it is another.
pub(crate) fn color_slot(ui: &mut egui::Ui, label: &str, current: Option<Rgb>) -> Option<Rgb> {
    let shown = |rgb: Rgb| egui::Color32::from_rgb(rgb.r, rgb.g, rgb.b);
    let label = format!("Pick {label}");
    let icon = match current {
        Some(rgb) => RowIcon::Swatch(shown(rgb)),
        None => glyph::PALETTE.into(),
    };
    let anchor = super::icon_response(ui, icon, &label);
    let id = ui.make_persistent_id(("sqyre-color", &label));
    let before = current.unwrap_or(Rgb::WHITE);
    let mut after = before;
    surface::Surface::menu(id, &anchor).show(ui, |ui| {
        // The square is as tall as it is wide, under two rows and over one.
        let rows = (ui.spacing().interact_size.y + ui.spacing().item_spacing.y) * 3.0;
        let side = ui.available_width().min(ui.available_height() - rows);
        ui.spacing_mut().slider_width = side.min(ui.spacing().text_edit_width);
        let mut color = shown(before);
        let opaque = egui::color_picker::Alpha::Opaque;
        egui::color_picker::color_picker_color32(ui, &mut color, opaque);
        after = Rgb::new(color.r(), color.g(), color.b());
    });
    // egui also calls a colour changed that only rounded differently.
    (after != before).then_some(after)
}
