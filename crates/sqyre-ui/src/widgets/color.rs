//! The colour picker a colour field's button opens.

use sqyre_domain::Rgb;

use super::button::RowIcon;
use super::icon::{glyph, ActionIconSpec};
use crate::surface;

/// The colour picker as a bare trailing icon slot beside a text editor: a
/// swatch of `current`, or a palette while the field holds no colour of its
/// own, opening egui's picker. `sample` puts a dropper at the picker's top
/// right, by its name, and is told of a click on it. Returns the colour once
/// it is another.
pub(crate) fn color_slot(
    ui: &mut egui::Ui,
    label: &str,
    current: Option<Rgb>,
    sample: Option<(&str, &mut bool)>,
) -> Option<Rgb> {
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
        // The square is as tall as it is wide, under two rows and over one,
        // and under the dropper's.
        let row = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
        let rows = if sample.is_some() { 4.0 } else { 3.0 };
        let side = ui.available_width().min(ui.available_height() - row * rows);
        let side = side.min(ui.spacing().text_edit_width);
        ui.spacing_mut().slider_width = side;
        if let Some((name, sampled)) = sample {
            let end = egui::Layout::right_to_left(egui::Align::Center);
            // No wider than the square under it.
            ui.set_max_width(side);
            let size = egui::vec2(side, ui.spacing().interact_size.y);
            ui.allocate_ui_with_layout(size, end, |ui| {
                let dropper = ActionIconSpec::Glyph(glyph::EYEDROPPER);
                if super::icon_button(ui, &dropper, name) {
                    *sampled = true;
                    surface::close_popups(ui.ctx());
                }
            });
        }
        let mut color = shown(before);
        let opaque = egui::color_picker::Alpha::Opaque;
        egui::color_picker::color_picker_color32(ui, &mut color, opaque);
        after = Rgb::new(color.r(), color.g(), color.b());
    });
    // egui also calls a colour changed that only rounded differently.
    (after != before).then_some(after)
}
