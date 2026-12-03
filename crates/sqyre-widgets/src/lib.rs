//! Shared egui widgets for `sqyre-app`, `sqyre-overlay`, and Android.
//!
//! Portable core below both apps (crate arrow `app`/`overlay` -> `sqyre-widgets`).
//! No app or overlay types. See `docs/examples/ui/`.

pub mod focus_nav;

/// Right-anchored button strip that only claims its height.
///
/// `with_layout(right_to_left)` would report the whole offered width as
/// `min_size`, stretching auto-sized dialogs; painting into a floating child
/// anchors buttons to the right edge while the row stays as wide as content.
pub fn right_button_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    // Clip is paint bound, `max_rect` layout bound.
    let right = ui.max_rect().right().min(ui.clip_rect().right());
    let h = ui.spacing().interact_size.y;
    let top = ui.cursor().min.y;
    let strip = egui::Rect::from_min_max(
        ui.cursor().min,
        egui::pos2(right.max(ui.cursor().min.x + 1.0), top + h),
    );
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(strip)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    add(&mut row);
    ui.add_space(h);
}

/// Plain menu entry.
pub fn menu_item(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    ui.add_enabled(enabled, egui::Button::new(label)).clicked()
}

/// Outcome of a confirm + cancel row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmCancel {
    None,
    Confirm,
    Cancel,
}

/// Visual role for a confirm-choice button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmKind {
    /// Neutral primary (Overwrite, Yes, Add, …).
    Primary,
    /// Destructive primary (Delete, …).
    Destructive,
}

/// Outcome of a multi-choice confirm row (Cancel + labeled choices).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmChoice {
    None,
    Cancel,
    /// Index into the choices slice.
    Choice(usize),
}

/// Consume Esc only when `ui` is in the top window / popup (or a tooltip), so one
/// press closes one surface instead of whichever window painted first.
pub fn consume_escape(ui: &mut egui::Ui) -> bool {
    focus_nav::is_top_layer(ui.ctx(), ui.layer_id())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
}

/// Esc → cancel; Enter → confirm for top-level confirm popups. Keys are
/// consumed so they do not leak. Enter only when confirm is top window and no
/// focused widget inside it owns the key.
pub fn poll_confirm_keys(ui: &mut egui::Ui) -> ConfirmCancel {
    if consume_escape(ui) {
        ConfirmCancel::Cancel
    } else if focus_nav::is_top_layer(ui.ctx(), ui.layer_id())
        && !focus_nav::focused_in_layer(ui.ctx(), ui.layer_id())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
    {
        ConfirmCancel::Confirm
    } else {
        ConfirmCancel::None
    }
}

// ---- shared icon buttons (portable; no app `pair` dep) ----

/// Temp id marking that an icon button owned the press (paired labels read this).
fn icon_button_took_pointer_id() -> egui::Id {
    egui::Id::new("sqyre_pair_icon_button_took_pointer")
}

/// Mark an icon button as owning the current press so a paired label does not
/// forward focus into its value slot.
pub fn note_icon_button_took_pointer(ui: &egui::Ui) {
    ui.ctx()
        .data_mut(|d| d.insert_temp(icon_button_took_pointer_id(), true));
}

pub fn clear_icon_button_took_pointer(ui: &egui::Ui) {
    ui.ctx()
        .data_mut(|d| d.remove_temp::<bool>(icon_button_took_pointer_id()));
}

pub fn take_icon_button_took_pointer(ui: &egui::Ui) -> bool {
    ui.ctx()
        .data_mut(|d| d.remove_temp::<bool>(icon_button_took_pointer_id()))
        .unwrap_or(false)
}

pub fn icon_btn_font(ui: &egui::Ui) -> egui::FontId {
    egui::TextStyle::Button.resolve(ui.style())
}

/// Square side for icon-only buttons — sized like a single-line entry box
/// (`TextEdit` = Body row height + `symmetric(4,2)` margins) so buttons and
/// fields sharing a row read at the same height at every Font size.
pub fn icon_btn_side(ui: &egui::Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Body) + 4.0
}

/// High-contrast focus ring for custom painted controls (Tab / AccessKit focus).
pub fn paint_keyboard_focus_ring(ui: &egui::Ui, rect: egui::Rect, response: &egui::Response) {
    if !response.has_focus() {
        return;
    }
    ui.painter().rect_stroke(
        rect.expand(1.5),
        egui::CornerRadius::same(4),
        egui::Stroke::new(2.0, sqyre_ui_theme::accent()),
        egui::StrokeKind::Outside,
    );
}

/// Hover and press fill for icon buttons. Resting and disabled glyphs stay bare.
pub fn paint_icon_button_chrome(ui: &egui::Ui, rect: egui::Rect, response: &egui::Response) {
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
    ui.painter().rect(
        rect,
        egui::CornerRadius::same(4),
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
}

/// Icon-only button with an optically centered glyph and no resting frame.
/// Hover and press draw the same interactive fill as the brand button
/// (`frame_when_inactive(false)`).
///
/// `tip` is the AccessKit name and hover text (required for actionable icons).
pub fn icon_button(ui: &mut egui::Ui, glyph: &str, tip: &str) -> egui::Response {
    icon_button_inner(ui, glyph, tip, None)
}

/// Red `✕` — cancel / dismiss / abort (dialog no, close a floater, disarm a
/// picker). `tip` names what is cancelled.
pub fn cancel_icon_button(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    icon_button_inner(
        ui,
        egui_phosphor::regular::X,
        tip,
        Some(sqyre_ui_theme::MACRO_STOP),
    )
}

/// Green `✓` — the yes side of confirm rows (`no` is [`cancel_icon_button`]).
/// `tip` keeps the action verb ("Delete", "Overwrite", …) as the AccessKit
/// name and hover text.
pub fn confirm_icon_button(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    icon_button_inner(
        ui,
        egui_phosphor::regular::CHECK,
        tip,
        Some(sqyre_ui_theme::MACRO_START),
    )
}

pub fn icon_button_inner(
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
    sqyre_ui_theme::paint_text_centered(ui, rect, glyph, font_id, fg);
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
pub struct IconButton<'a> {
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
