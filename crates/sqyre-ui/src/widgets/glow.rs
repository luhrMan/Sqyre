//! Pulsing accent glow and the dirty-state Save button that wears it.

use super::button::Button;
use super::icon_button::{icon_btn_font, paint_keyboard_focus_ring};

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
        return ui.add_enabled(false, Button::icon(glyph, tip));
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
