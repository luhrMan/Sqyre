//! Icon button sizing, the icon toggle, the focus ring, and the press flag
//! paired labels read. Icon presets live on [`super::button::Button`].

use super::button::{Button, ButtonTone};

/// Temp id marking that an icon button owned the press (paired labels read this).
fn icon_button_took_pointer_id() -> egui::Id {
    egui::Id::new("sqyre_pair_icon_button_took_pointer")
}

/// Mark an icon button as owning the current press so a paired label does not
/// forward focus into its value slot.
pub(crate) fn note_icon_button_took_pointer(ui: &egui::Ui) {
    ui.ctx()
        .data_mut(|d| d.insert_temp(icon_button_took_pointer_id(), true));
}

pub(crate) fn clear_icon_button_took_pointer(ui: &egui::Ui) {
    ui.ctx()
        .data_mut(|d| d.remove_temp::<bool>(icon_button_took_pointer_id()));
}

pub(crate) fn take_icon_button_took_pointer(ui: &egui::Ui) -> bool {
    ui.ctx()
        .data_mut(|d| d.remove_temp::<bool>(icon_button_took_pointer_id()))
        .unwrap_or(false)
}

pub(crate) fn icon_btn_font(ui: &egui::Ui) -> egui::FontId {
    egui::TextStyle::Button.resolve(ui.style())
}

/// Square side for icon-only buttons — sized like a single-line entry box
/// (`TextEdit` = Body row height + `symmetric(4,2)` margins) so buttons and
/// fields sharing a row read at the same height at every Font size.
pub(crate) fn icon_btn_side(ui: &egui::Ui) -> f32 {
    let margin = egui::Margin::symmetric(4, 2);
    ui.text_style_height(&egui::TextStyle::Body) + f32::from(margin.top) + f32::from(margin.bottom)
}

/// High-contrast focus ring for custom painted controls (Tab / AccessKit focus).
pub(crate) fn paint_keyboard_focus_ring(
    ui: &egui::Ui,
    rect: egui::Rect,
    response: &egui::Response,
) {
    if !response.has_focus() {
        return;
    }
    ui.painter().rect_stroke(
        rect.expand(1.5),
        egui::CornerRadius::same(crate::theme::RADIUS_SM),
        egui::Stroke::new(crate::theme::STROKE_FOCUS, crate::theme::tokens().accent),
        egui::StrokeKind::Outside,
    );
}

/// Hover and press fill for custom-painted icon hit targets (image buttons,
/// the brand button) — the same chrome a bare [`Button`] paints.
pub(crate) fn paint_icon_button_chrome(ui: &egui::Ui, rect: egui::Rect, response: &egui::Response) {
    super::button::paint_bare_chrome(ui, rect, response);
}

/// Named font family for Phosphor Fill (outline Regular stays on Proportional).
pub(crate) const PHOSPHOR_FILL_FAMILY: &str = "phosphor-fill";

/// Icon-only on/off toggle: outline glyph when off, filled accent glyph when on.
///
/// `tip` is the AccessKit name and hover text. The response's `changed()` is
/// true when the user toggled `selected`.
#[must_use = "add the toggle to a Ui"]
pub(crate) struct IconToggle<'a> {
    selected: &'a mut bool,
    tip: &'a str,
    outline_glyph: &'a str,
    filled_glyph: &'a str,
}

impl<'a> IconToggle<'a> {
    pub(crate) fn new(
        selected: &'a mut bool,
        tip: &'a str,
        outline_glyph: &'a str,
        filled_glyph: &'a str,
    ) -> Self {
        Self {
            selected,
            tip,
            outline_glyph,
            filled_glyph,
        }
    }
}

impl egui::Widget for IconToggle<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let on = *self.selected;
        let glyph = if on {
            self.filled_glyph
        } else {
            self.outline_glyph
        };
        let mut response = ui.add(
            Button::icon(glyph, self.tip)
                .tone(ButtonTone::accent_if(on))
                .toggle(on),
        );
        if ui.is_enabled() && response.clicked() {
            *self.selected = !on;
            response.mark_changed();
        }
        response
    }
}
