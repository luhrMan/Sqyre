//! Buttons, fields, chips, menus, and other shared egui controls.

mod action_icons;
pub mod context_menu;
pub mod controls;
pub mod empty_state;
pub mod fields;
pub(crate) mod image_view;
pub(crate) mod match_settings;
pub mod minimal_toggle;
pub mod nav;
pub(crate) mod num_entry;
mod spinner;
pub mod status_banner;
pub mod tags;
#[cfg(test)]
pub(crate) mod test_util;

pub(crate) use action_icons::{action_glyph_font, action_icon_side, VectorIcon};
pub(crate) use context_menu::{
    context_menu_popup, menu_item_danger, parent_popup, rect_context_menu, rect_danger_menu,
    register_nested_popup, response_context_menu,
};
pub use controls::error_icon;
pub(crate) use controls::{
    add_button, entity_pick_button, error_badge, image_icon_button, mouse_button_picker,
    pick_icon_button, press_state_column, press_state_toggle, record_icon_button,
    remove_icon_button, warn_badge, warn_icon,
};
pub use empty_state::{empty_state, EmptyCta, EmptyStateAction};
pub(crate) use empty_state::{list_vacancy, list_vacancy_copy};
pub(crate) use fields::{
    combo_condition_operator, combo_enum, combo_str, combo_str_labeled, drag_field,
    drag_field_enabled, fill_row, hint_labeled_text_edit, labeled_searchable_combo,
    name_edit_width, name_text_field, num_text_edit, num_text_field_opts, reset_focus_search,
    search_field, searchable_combo_popup, show_combo_ui, text_field, text_field_opts, ComboUiOpts,
    HintLabeledEditOpts, NumFieldOpts, SearchFieldOpts, SearchTrailing, SearchableComboOpts,
    TextFieldOpts, W_TEXT, W_VAR,
};
pub(crate) use match_settings::configure_match_blur_drag;
pub(crate) use num_entry::{num_entry, NumEntry};
pub(crate) use spinner::{brand_spinner, paint_trace_spinner};
pub use spinner::{loading_line, SPINNER_TICK};
pub(crate) use tags::{tag_chip_editor, tag_chip_list, tag_draft_editor, TagChipOptions};

pub(crate) use nav::{sqyre_frameless_button, sqyre_frameless_button_selected};

// Scroll helpers + `SCROLL_SOURCE` + `with_item_spacing` removed; use raw
// `egui::ScrollArea` and egui default spacing. Re-introduce per role later.

/// Right-anchored button strip that only claims its height.
///
/// `with_layout(right_to_left)` would report the whole offered width as
/// `min_size`, stretching auto-sized dialogs; painting into a floating child
/// anchors buttons to the right edge while the row stays as wide as content.
pub(crate) fn right_button_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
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
}

/// Outcome of a confirm + cancel row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConfirmCancel {
    None,
    Confirm,
    Cancel,
}

/// Visual role for a confirm-choice button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConfirmKind {
    /// Neutral primary (Overwrite, Yes, Add, …).
    Primary,
    /// Destructive primary (Delete, …).
    Destructive,
}

/// Outcome of a multi-choice confirm row (Cancel + labeled choices).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConfirmChoice {
    None,
    Cancel,
    /// Index into the choices slice.
    Choice(usize),
}

/// Consume Esc only when `ui` is in the top window / popup (or a tooltip), so one
/// press closes one surface instead of whichever window painted first.
pub(crate) fn consume_escape(ui: &mut egui::Ui) -> bool {
    crate::layout::focus_nav::is_top_layer(ui.ctx(), ui.layer_id())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
}

/// Esc → cancel; Enter → confirm for top-level confirm popups. Keys are
/// consumed so they do not leak. Enter only when confirm is top window and no
/// focused widget inside it owns the key.
pub(crate) fn poll_confirm_keys(ui: &mut egui::Ui) -> ConfirmCancel {
    if consume_escape(ui) {
        ConfirmCancel::Cancel
    } else if crate::layout::focus_nav::is_top_layer(ui.ctx(), ui.layer_id())
        && !crate::layout::focus_nav::focused_in_layer(ui.ctx(), ui.layer_id())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
    {
        ConfirmCancel::Confirm
    } else {
        ConfirmCancel::None
    }
}

fn confirm_button(ui: &mut egui::Ui, label: &str, kind: ConfirmKind) -> egui::Response {
    match kind {
        ConfirmKind::Primary => ui.button(label),
        ConfirmKind::Destructive => {
            ui.button(egui::RichText::new(label).color(crate::theme::tokens().run_stop))
        }
    }
}

/// Red `✕` cancel beside a green `✓` confirm at the right edge — the icon pair
/// reads as no / yes. `confirm_label` is the action verb (**Delete**,
/// **Overwrite**, …), kept as the check button's hover text and AccessKit name.
/// `Enter` confirms and `Esc` cancels.
pub(crate) fn confirm_cancel_row(
    ui: &mut egui::Ui,
    confirm_label: &str,
    ready: bool,
) -> ConfirmCancel {
    let mut out = ConfirmCancel::None;
    right_button_row(ui, |ui| {
        // Confirm (click + Enter) is gated on `ready`; Cancel / Esc always work.
        ui.add_enabled_ui(ready, |ui| {
            if confirm_icon_button(ui, confirm_label).clicked() {
                out = ConfirmCancel::Confirm;
            }
        });
        if cancel_icon_button(ui, "Cancel").clicked() {
            out = ConfirmCancel::Cancel;
        }
    });
    if out == ConfirmCancel::None {
        match poll_confirm_keys(ui) {
            ConfirmCancel::Cancel => out = ConfirmCancel::Cancel,
            ConfirmCancel::Confirm if ready => out = ConfirmCancel::Confirm,
            _ => {}
        }
    }
    out
}

/// Cancel + one or more labeled choice buttons, right-aligned.
///
/// `Esc` → Cancel. `Enter` → `enter_choice` when `Some`.
pub(crate) fn confirm_choice_row(
    ui: &mut egui::Ui,
    choices: &[(&str, ConfirmKind)],
    enter_choice: Option<usize>,
) -> ConfirmChoice {
    let mut out = ConfirmChoice::None;
    right_button_row(ui, |ui| {
        for (i, (label, kind)) in choices.iter().enumerate().rev() {
            if confirm_button(ui, label, *kind).clicked() {
                out = ConfirmChoice::Choice(i);
            }
        }
        if cancel_icon_button(ui, "Cancel").clicked() {
            out = ConfirmChoice::Cancel;
        }
    });
    if out == ConfirmChoice::None {
        match poll_confirm_keys(ui) {
            ConfirmCancel::Cancel => out = ConfirmChoice::Cancel,
            ConfirmCancel::Confirm => {
                if let Some(i) = enter_choice.filter(|i| *i < choices.len()) {
                    out = ConfirmChoice::Choice(i);
                }
            }
            ConfirmCancel::None => {}
        }
    }
    out
}

/// Outcome of a Save row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveCancel {
    None,
    Save,
    Cancel,
}

/// Esc → cancel; Enter → save when enabled, this window is on top, and no
/// focused widget inside it owns the key. Same layering rule as Esc.
fn poll_save_keys(ui: &mut egui::Ui, save_enabled: bool) -> SaveCancel {
    if consume_escape(ui) {
        SaveCancel::Cancel
    } else if save_enabled
        && crate::layout::focus_nav::is_top_layer(ui.ctx(), ui.layer_id())
        && !crate::layout::focus_nav::focused_in_layer(ui.ctx(), ui.layer_id())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
    {
        SaveCancel::Save
    } else {
        SaveCancel::None
    }
}

/// Right-aligned **Save** action. Esc is the only cancel — every surface that
/// uses this row also has a window ✕ / ◂ Back, so no painted Cancel repeats it.
///
/// Save glows while `save_enabled` (dirty pending work). `Esc` cancels; `Enter`
/// saves only when `save_enabled` and egui is not routing keys to a text field.
pub(crate) fn save_row(ui: &mut egui::Ui, save_enabled: bool) -> SaveCancel {
    paint_save_row(ui, save_enabled).0
}

/// Shared paint path for [`save_row`]; also returns the Save rect for tests.
fn paint_save_row(ui: &mut egui::Ui, save_enabled: bool) -> (SaveCancel, egui::Rect) {
    let mut out = SaveCancel::None;
    let mut save_rect = egui::Rect::NOTHING;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let save = dirty_action_button(ui, "Save", save_enabled);
        save_rect = save.rect;
        if save.clicked() {
            out = SaveCancel::Save;
        }
    });
    if out == SaveCancel::None {
        out = poll_save_keys(ui, save_enabled);
    }
    (out, save_rect)
}

// ---- shared icon buttons (portable; no app `pair` dep) ----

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

/// Repaint interval for pulsing glows (~20 fps; the pulse is slow enough to stay smooth).
const GLOW_FRAME: std::time::Duration = std::time::Duration::from_millis(50);

/// Soft 0..1 glow phase (~0.4 Hz) shared by pulsing controls.
///
/// Schedules the next frame only while the viewport is focused and not minimized;
/// otherwise the glow freezes until something else repaints.
pub(crate) fn glow_pulse(ui: &egui::Ui) -> f32 {
    let (t, visible) = ui.input(|i| {
        let vp = i.viewport();
        (
            i.time as f32,
            vp.focused != Some(false) && vp.minimized != Some(true),
        )
    });
    if visible {
        ui.ctx().request_repaint_after(GLOW_FRAME);
    }
    (t * std::f32::consts::TAU * 0.4).sin().mul_add(0.5, 0.5)
}

/// [`glow_pulse`] while `animate`, else a steady full glow that schedules no repaints.
pub(crate) fn glow_pulse_if(ui: &egui::Ui, animate: bool) -> f32 {
    if animate {
        glow_pulse(ui)
    } else {
        1.0
    }
}

/// Stacked filled halos around `rect`; paint *under* an opaque body.
///
/// Filled (not concentric `rect_stroke`s) so epaint stroke tessellation cannot
/// leave a midline seam.
pub(crate) fn glow_halo_shapes(
    rect: egui::Rect,
    rounding: egui::CornerRadius,
    color: egui::Color32,
    pulse: f32,
) -> Vec<egui::Shape> {
    (1..=5u8)
        .rev()
        .map(|i| {
            let i = f32::from(i);
            let expand = i * (1.1 + pulse * 1.6);
            let alpha = ((22.0 / i) * (0.35 + 0.65 * pulse)).round() as u8;
            let expand_u8 = expand.round().clamp(0.0, 255.0) as u8;
            let glow_round = egui::CornerRadius {
                nw: rounding.nw.saturating_add(expand_u8),
                ne: rounding.ne.saturating_add(expand_u8),
                sw: rounding.sw.saturating_add(expand_u8),
                se: rounding.se.saturating_add(expand_u8),
            };
            egui::Shape::rect_filled(
                rect.expand(expand),
                glow_round,
                egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
            )
        })
        .collect()
}

/// Persist / commit button (floppy-disk glyph) with a Sqyre-yellow glow while
/// enabled (dirty + valid). `tip` is the AccessKit name and hover text.
///
/// Disabled state matches a normal `add_enabled(false, …)` icon button. The glow
/// holds steady and only pulses (see [`glow_pulse`]) while hovered.
pub(crate) fn dirty_action_button(ui: &mut egui::Ui, tip: &str, enabled: bool) -> egui::Response {
    let glyph = egui_phosphor::regular::FLOPPY_DISK;
    if !enabled {
        return ui.add_enabled(false, IconButton::new(glyph, tip, None));
    }

    let visuals = ui.style().visuals.widgets.inactive;
    let rounding = visuals.corner_radius;
    let base_fill = visuals.weak_bg_fill;
    let pad = ui.spacing().button_padding;
    let font_id = icon_btn_font(ui);
    let galley =
        ui.painter()
            .layout_no_wrap(glyph.to_owned(), font_id, crate::theme::tokens().accent);
    let size = egui::Vec2::new(
        galley.size().x + pad.x + pad.x,
        (galley.size().y + pad.y + pad.y).max(ui.spacing().interact_size.y),
    );

    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let pulse = glow_pulse_if(ui, response.hovered());
    let painter = ui.painter();

    painter.extend(glow_halo_shapes(
        rect,
        rounding,
        crate::theme::tokens().accent,
        pulse,
    ));

    // Opaque body covers the halo center so nothing shows through the label.
    let tint = 0.12 + pulse * 0.22;
    let fill = egui::Color32::from_rgb(
        ((1.0 - tint) * base_fill.r() as f32 + tint * crate::theme::tokens().accent.r() as f32)
            .round() as u8,
        ((1.0 - tint) * base_fill.g() as f32 + tint * crate::theme::tokens().accent.g() as f32)
            .round() as u8,
        ((1.0 - tint) * base_fill.b() as f32 + tint * crate::theme::tokens().accent.b() as f32)
            .round() as u8,
    );
    // Keep stroke width fixed — animating Inside stroke width can tessellate a midline.
    // Keyboard focus is painted once by `paint_keyboard_focus_ring`.
    let stroke = if response.has_focus() {
        egui::Stroke::NONE
    } else {
        egui::Stroke::new(crate::theme::STROKE_HAIRLINE, crate::theme::tokens().accent)
    };
    painter.rect(rect, rounding, fill, stroke, egui::StrokeKind::Inside);
    crate::theme::paint_galley_centered(ui, rect, galley, crate::theme::tokens().accent);
    paint_keyboard_focus_ring(ui, rect, &response);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    response.on_hover_text(tip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, RawInput};

    #[test]
    fn confirm_row_right_aligns_without_inflating_width() {
        let ctx = egui::Context::default();
        let mut min_right = f32::NAN;
        let mut content_right = f32::NAN;
        ctx.run_ui(RawInput::default(), |ui| {
            ui.set_max_width(320.0);
            assert_eq!(confirm_cancel_row(ui, "Delete", true), ConfirmCancel::None);
            min_right = ui.min_rect().right();
            content_right = ui.max_rect().right();
        })
        .drop_without_applying_deltas();
        // The row only claims its height: auto-sized dialogs must not widen to
        // the offered rect just to host right-aligned buttons.
        assert!(
            min_right < content_right - 200.0,
            "row min width must not reach the right edge ({min_right} vs {content_right})"
        );
        let button_right = ctx.viewport(|v| {
            v.prev_pass
                .widgets
                .get_layer(egui::LayerId::background())
                .filter(|w| w.sense.senses_click())
                .map(|w| w.rect.right())
                .fold(f32::NEG_INFINITY, f32::max)
        });
        assert!(
            button_right >= content_right - 1.0,
            "confirm button must anchor to the right edge ({button_right} vs {content_right})"
        );
    }

    #[test]
    fn confirm_cancel_row_enter_confirms_and_escape_cancels() {
        let ctx = egui::Context::default();
        ctx.run_ui(enter_press(), |ui| {
            assert_eq!(
                confirm_cancel_row(ui, "Continue", true),
                ConfirmCancel::Confirm
            );
        })
        .drop_without_applying_deltas();

        let mut escape = RawInput::default();
        escape.events.push(Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        ctx.run_ui(escape, |ui| {
            assert_eq!(
                confirm_cancel_row(ui, "Continue", true),
                ConfirmCancel::Cancel
            );
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn confirm_choice_row_enter_selects_enter_choice() {
        let choices = [
            ("Overwrite", ConfirmKind::Destructive),
            ("Merge", ConfirmKind::Primary),
        ];
        let ctx = egui::Context::default();
        ctx.run_ui(RawInput::default(), |ui| {
            assert_eq!(
                confirm_choice_row(ui, &choices, Some(0)),
                ConfirmChoice::None
            );
        })
        .drop_without_applying_deltas();

        ctx.run_ui(enter_press(), |ui| {
            assert_eq!(
                confirm_choice_row(ui, &choices, Some(0)),
                ConfirmChoice::Choice(0)
            );
        })
        .drop_without_applying_deltas();

        ctx.run_ui(enter_press(), |ui| {
            assert_eq!(
                confirm_choice_row(ui, &choices, Some(1)),
                ConfirmChoice::Choice(1)
            );
        })
        .drop_without_applying_deltas();

        ctx.run_ui(enter_press(), |ui| {
            assert_eq!(
                confirm_choice_row(ui, &choices, None),
                ConfirmChoice::None,
                "Enter with no enter_choice must not pick a button"
            );
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn save_row_places_save_at_right_edge() {
        let ctx = egui::Context::default();
        let mut save_max_x = f32::NAN;
        let mut content_max_x = f32::NAN;
        ctx.run_ui(RawInput::default(), |ui| {
            ui.set_width(320.0);
            let (outcome, save_rect) = paint_save_row(ui, true);
            assert_eq!(outcome, SaveCancel::None);
            save_max_x = save_rect.max.x;
            content_max_x = ui.max_rect().max.x;
        })
        .drop_without_applying_deltas();
        assert!(
            save_max_x >= content_max_x - 1.0,
            "Save ({save_max_x}) must be right-aligned (content max {content_max_x})"
        );
    }

    #[test]
    fn save_row_esc_cancels_enter_saves_when_enabled() {
        let ctx = egui::Context::default();
        ctx.run_ui(RawInput::default(), |ui| {
            assert_eq!(save_row(ui, false), SaveCancel::None);
        })
        .drop_without_applying_deltas();

        let mut esc = RawInput::default();
        esc.events.push(Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        ctx.run_ui(esc, |ui| {
            assert_eq!(save_row(ui, true), SaveCancel::Cancel);
        })
        .drop_without_applying_deltas();

        ctx.run_ui(enter_press(), |ui| {
            assert_eq!(save_row(ui, true), SaveCancel::Save);
            assert_eq!(save_row(ui, false), SaveCancel::None);
        })
        .drop_without_applying_deltas();
    }

    /// Enter must reach the top window even while a widget in a lower layer
    /// still holds focus (`egui_wants_keyboard_input` is global and used to
    /// swallow the keypress for every surface).
    #[test]
    fn enter_saves_top_window_despite_background_focus() {
        let ctx = egui::Context::default();
        let mut bg_id = None;
        let mut out = SaveCancel::None;
        // Two warmup frames so the widgets exist in `prev_pass.widgets`.
        for _ in 0..2 {
            ctx.run_ui(RawInput::default(), |ui| {
                bg_id = Some(ui.button("background").id);
                let ctx = ui.ctx().clone();
                egui::Window::new("modal").show(&ctx, |ui| {
                    out = save_row(ui, true);
                });
            })
            .drop_without_applying_deltas();
        }
        ctx.memory_mut(|m| m.request_focus(bg_id.unwrap()));
        ctx.run_ui(enter_press(), |ui| {
            let _ = ui.button("background");
            let ctx = ui.ctx().clone();
            egui::Window::new("modal").show(&ctx, |ui| {
                out = save_row(ui, true);
            });
        })
        .drop_without_applying_deltas();
        assert_eq!(out, SaveCancel::Save);
    }

    /// A focused widget *inside* the window owns Enter (activation/text), so
    /// the footer must not double-fire.
    #[test]
    fn enter_does_not_save_while_widget_in_window_is_focused() {
        let ctx = egui::Context::default();
        let mut inside_id = None;
        let mut out = SaveCancel::None;
        for _ in 0..2 {
            ctx.run_ui(RawInput::default(), |ui| {
                let ctx = ui.ctx().clone();
                egui::Window::new("modal").show(&ctx, |ui| {
                    inside_id = Some(ui.button("inside").id);
                    out = save_row(ui, true);
                });
            })
            .drop_without_applying_deltas();
        }
        ctx.memory_mut(|m| m.request_focus(inside_id.unwrap()));
        ctx.run_ui(enter_press(), |ui| {
            let ctx = ui.ctx().clone();
            egui::Window::new("modal").show(&ctx, |ui| {
                let _ = ui.button("inside");
                out = save_row(ui, true);
            });
        })
        .drop_without_applying_deltas();
        assert_eq!(out, SaveCancel::None);
    }

    /// With two overlapping windows, only the top one gets Enter-to-save.
    #[test]
    fn enter_saves_only_the_top_window() {
        fn frame(ctx: &egui::Context, input: RawInput) -> (SaveCancel, SaveCancel) {
            let mut hits = (SaveCancel::None, SaveCancel::None);
            ctx.run_ui(input, |ui| {
                let ctx = ui.ctx().clone();
                egui::Window::new("lower").show(&ctx, |ui| {
                    hits.0 = save_row(ui, true);
                });
                egui::Window::new("upper").show(&ctx, |ui| {
                    hits.1 = save_row(ui, true);
                });
            })
            .drop_without_applying_deltas();
            hits
        }

        let ctx = egui::Context::default();
        for _ in 0..3 {
            assert_eq!(
                frame(&ctx, RawInput::default()),
                (SaveCancel::None, SaveCancel::None)
            );
        }
        assert_eq!(
            frame(&ctx, enter_press()),
            (SaveCancel::None, SaveCancel::Save)
        );
    }

    fn enter_press() -> RawInput {
        let mut input = RawInput::default();
        input.events.push(Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        input
    }
}
