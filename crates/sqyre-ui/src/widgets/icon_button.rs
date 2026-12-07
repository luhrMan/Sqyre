//! Frameless icon buttons and toggles, their chrome, and the press flag paired
//! labels read.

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

/// Hover and press fill for icon buttons. Resting and disabled glyphs stay bare.
/// Keyboard focus is painted once by [`paint_keyboard_focus_ring`].
pub(crate) fn paint_icon_button_chrome(ui: &egui::Ui, rect: egui::Rect, response: &egui::Response) {
    if !response.enabled() {
        return;
    }
    if matches!(
        response.widget_state(),
        egui::widget_style::WidgetState::Inactive | egui::widget_style::WidgetState::Noninteractive
    ) {
        return;
    }
    let visuals = ui.style().interact(response);
    let stroke = if response.has_focus() {
        egui::Stroke::NONE
    } else {
        visuals.bg_stroke
    };
    ui.painter().rect(
        rect,
        egui::CornerRadius::same(crate::theme::RADIUS_SM),
        visuals.weak_bg_fill,
        stroke,
        egui::StrokeKind::Inside,
    );
}

/// Named font family for Phosphor Fill (outline Regular stays on Proportional).
pub(crate) const PHOSPHOR_FILL_FAMILY: &str = "phosphor-fill";

/// Icon-only on/off toggle: outline glyph when off, filled glyph when on.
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
    let enabled = ui.is_enabled();
    let desired = egui::Vec2::splat(icon_btn_side(ui));
    let (rect, mut response) = ui.allocate_exact_size(desired, egui::Sense::click());
    if enabled && response.clicked() {
        *selected = !*selected;
        response.mark_changed();
    }
    paint_icon_button_chrome(ui, rect, &response);
    let visuals = ui.style().interact(&response);
    let glyph = if *selected {
        filled_glyph
    } else {
        outline_glyph
    };
    let font_id = if *selected {
        egui::FontId::new(
            icon_btn_font(ui).size,
            egui::FontFamily::Name(PHOSPHOR_FILL_FAMILY.into()),
        )
    } else {
        icon_btn_font(ui)
    };
    let fg = if *selected {
        crate::theme::tokens().accent
    } else if enabled {
        visuals.text_color()
    } else {
        visuals.text_color().gamma_multiply(0.55)
    };
    crate::theme::paint_text_centered(ui, rect, glyph, font_id, fg);
    paint_keyboard_focus_ring(ui, rect, &response);
    let selected_now = *selected;
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, selected_now, tip)
    });
    response.on_hover_text(tip).on_disabled_hover_text(tip)
}

/// [`icon_toggle`] as a [`egui::Widget`] — see [`IconButton`].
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

/// Icon-only button with an optically centered glyph and no resting frame.
/// Hover and press draw the same interactive fill as the brand button
/// (`frame_when_inactive(false)`).
///
/// `tip` is the AccessKit name and hover text (required for actionable icons).
pub(crate) fn icon_button(ui: &mut egui::Ui, glyph: &str, tip: &str) -> egui::Response {
    icon_button_inner(ui, glyph, tip, None)
}

/// Red `✕` — cancel / dismiss / abort (dialog no, close a floater, disarm a
/// picker). `tip` names what is cancelled.
pub(crate) fn cancel_icon_button(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    icon_button_inner(
        ui,
        egui_phosphor::regular::X,
        tip,
        Some(crate::theme::tokens().run_stop),
    )
}

/// Red eraser — empties a field, selection, filter, or binding. `tip` names
/// what is cleared. Cancel / dismiss stays [`cancel_icon_button`].
pub(crate) fn clear_icon_button(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    icon_button_inner(
        ui,
        egui_phosphor::regular::ERASER,
        tip,
        Some(crate::theme::tokens().run_stop),
    )
}

/// Green `✓` — the yes side of confirm rows (`no` is [`cancel_icon_button`]).
/// `tip` keeps the action verb ("Delete", "Overwrite", …) as the AccessKit
/// name and hover text.
pub(crate) fn confirm_icon_button(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    icon_button_inner(
        ui,
        egui_phosphor::regular::CHECK,
        tip,
        Some(crate::theme::tokens().run_start),
    )
}

pub(crate) fn icon_button_inner(
    ui: &mut egui::Ui,
    glyph: &str,
    tip: &str,
    color: Option<egui::Color32>,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let font_id = icon_btn_font(ui);
    let desired = egui::Vec2::splat(icon_btn_side(ui));
    let (rect, response) = ui.allocate_exact_size(desired, egui::Sense::click());
    paint_icon_button_chrome(ui, rect, &response);
    let visuals = ui.style().interact(&response);
    let fg = color.unwrap_or(visuals.text_color());
    crate::theme::paint_text_centered(ui, rect, glyph, font_id, fg);
    paint_keyboard_focus_ring(ui, rect, &response);
    // Paired label→focus must not run when this button owns the press (entity
    // pick lead); otherwise focus lands on the next focusable sibling.
    if response.clicked() || response.is_pointer_button_down_on() {
        note_icon_button_took_pointer(ui);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, tip));
    response.on_hover_text(tip).on_disabled_hover_text(tip)
}

/// [`icon_button`] / [`cancel_icon_button`] as a [`egui::Widget`] — the form
/// [`egui::Ui::add_enabled`] requires. (`add_enabled_ui` wraps content in a
/// scope child that owns the rest of a wrapping row, so a single disabled icon
/// could never move to the next row and painted past the clip.)
pub(crate) struct IconButton<'a> {
    pub glyph: &'a str,
    pub tip: &'a str,
    pub color: Option<egui::Color32>,
}

impl<'a> IconButton<'a> {
    pub fn new(glyph: &'a str, tip: &'a str, color: Option<egui::Color32>) -> Self {
        Self { glyph, tip, color }
    }
}

impl egui::Widget for IconButton<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        icon_button_inner(ui, self.glyph, self.tip, self.color)
    }
}
