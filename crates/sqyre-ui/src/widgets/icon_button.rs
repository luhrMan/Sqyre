//! Icon button presets on [`super::button::Button`], their sizing, the focus
//! ring, and the press flag paired labels read.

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
/// `tip` is the AccessKit name and hover text. Returns a response whose
/// `changed()` is true when the user toggled `selected`.
pub(crate) fn icon_toggle(
    ui: &mut egui::Ui,
    selected: &mut bool,
    tip: &str,
    outline_glyph: &str,
    filled_glyph: &str,
) -> egui::Response {
    let (glyph, tone) = if *selected {
        (filled_glyph, ButtonTone::Accent)
    } else {
        (outline_glyph, ButtonTone::Default)
    };
    let mut response = ui.add(Button::icon(glyph, tip).tone(tone).toggle(*selected));
    if ui.is_enabled() && response.clicked() {
        *selected = !*selected;
        response.mark_changed();
    }
    response
}

/// [`icon_toggle`] as a [`egui::Widget`] for [`egui::Ui::add_enabled`].
pub(crate) struct IconToggle<'a> {
    pub selected: &'a mut bool,
    pub tip: &'a str,
    pub(crate) outline_glyph: &'a str,
    pub(crate) filled_glyph: &'a str,
}

impl<'a> IconToggle<'a> {
    pub fn new(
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
        icon_toggle(
            ui,
            self.selected,
            self.tip,
            self.outline_glyph,
            self.filled_glyph,
        )
    }
}

/// Bare icon-only button. `tip` is the AccessKit name and hover text
/// (required for actionable icons).
pub(crate) fn icon_button(ui: &mut egui::Ui, glyph: &str, tip: &str) -> egui::Response {
    ui.add(Button::icon(glyph, tip))
}

/// Red `✕` — cancel / dismiss / abort (dialog no, close a floater, disarm a
/// picker). `tip` names what is cancelled.
pub(crate) fn cancel_icon_button(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    ui.add(Button::icon(egui_phosphor::regular::X, tip).tone(ButtonTone::Danger))
}

/// Red eraser — empties a field, selection, filter, or binding. `tip` names
/// what is cleared. Cancel / dismiss stays [`cancel_icon_button`].
pub(crate) fn clear_icon_button(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    ui.add(Button::icon(egui_phosphor::regular::ERASER, tip).tone(ButtonTone::Danger))
}

/// Green `✓` — the yes side of confirm rows (`no` is [`cancel_icon_button`]).
/// `tip` keeps the action verb ("Delete", "Overwrite", …) as the AccessKit
/// name and hover text.
pub(crate) fn confirm_icon_button(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    ui.add(Button::icon(egui_phosphor::regular::CHECK, tip).tone(ButtonTone::Start))
}
