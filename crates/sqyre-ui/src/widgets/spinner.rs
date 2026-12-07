//! Brand loading spinner: the Sqyre S drawn from its real upper/lower
//! strokes, with one gap sweeping down the S's own figure-8.
//! Drop-in replacement for [`egui::Spinner`]; geometry and timing are
//! shared with the native overlay's busy indicator via
//! [`paint_trace_spinner`].

use egui::{self, Response, Sense, Ui, WidgetInfo, WidgetType};

/// Repaint cadence for the brand trace spinner (~20 fps): egui callers must
/// pace with `request_repaint_after(SPINNER_TICK)` — a bare `request_repaint`
/// can be dropped on an idle window, freezing the animation.
pub const SPINNER_TICK: std::time::Duration = std::time::Duration::from_millis(50);

/// Draw the brand trace spinner from `ui.input.time` (no per-frame
/// request_repaint): the two S half-strokes drawn as themselves, gated by
/// a sweep window — one gap travels down the S's own figure-8 (upper lobe
/// then lower lobe) and wraps invisibly through the open tips. `rect` is
/// where the glyph box goes (letterboxed to keep the S's aspect) — callers
/// control the margin. Same per-pixel gate as the native raster, so the
/// frames are identical. Shared with the native overlay busy indicator.
pub(crate) fn paint_trace_spinner(ui: &mut egui::Ui, rect: egui::Rect, color: egui::Color32) {
    let phase = ui.input(|i| i.time) as f32 * crate::theme::brand_s::SWEEP_PER_SEC;
    let tex = trace_frame_texture(ui, phase);
    let scale = (rect.width() / crate::theme::brand_s::GLYPH_W)
        .min(rect.height() / crate::theme::brand_s::GLYPH_H);
    let glyph = egui::Rect::from_center_size(
        rect.center(),
        egui::vec2(
            crate::theme::brand_s::GLYPH_W * scale,
            crate::theme::brand_s::GLYPH_H * scale,
        ),
    );
    ui.painter().image(
        tex.id(),
        glyph,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        color,
    );
}

/// This frame's S with the sweep window applied per-pixel — the same
/// coverage math as `raster::draw_spinner`, so egui and native frames
/// match. Rebuilt once per frame (every spinner in a frame shares `phase`,
/// which derives from `ui.input.time`) — far cheaper than a mesh that
/// smears the gap across the ring holes.
fn trace_frame_texture(ui: &egui::Ui, phase: f32) -> egui::TextureHandle {
    let id = egui::Id::new("sqyre_overlay_s_trace_frame");
    let frame = ui.ctx().cumulative_frame_nr();
    let cached: Option<egui::TextureHandle> = ui.ctx().data_mut(|d| {
        let tex = d.get_temp::<egui::TextureHandle>(id)?;
        (d.get_temp::<u64>(id.with("frame_nr"))? == frame).then_some(tex)
    });
    if let Some(tex) = cached {
        return tex;
    }

    let (up, down) = (
        crate::theme::brand_s::half_mask(true),
        crate::theme::brand_s::half_mask(false),
    );
    let (w, h) = (up.w as usize, up.h as usize);
    let mask_scale = up.h as f32 / crate::theme::brand_s::GLYPH_H;
    let mut rgba = vec![0u8; w * h * 4];
    for py in 0..h {
        let y = (py as f32 + 0.5) / mask_scale - crate::theme::brand_s::GLYPH_H * 0.5;
        for px in 0..w {
            let x = (px as f32 + 0.5) / mask_scale - crate::theme::brand_s::GLYPH_W * 0.5;
            let i = py * w + px;
            let a = up.alpha[i].max(down.alpha[i]) as f32
                * crate::theme::brand_s::trace_weight(x, y, phase);
            rgba[i * 4..i * 4 + 4].copy_from_slice(&[0xff, 0xff, 0xff, a.round() as u8]);
        }
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
    let opts = egui::TextureOptions::LINEAR;
    let tex = match ui.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(id)) {
        Some(mut tex) => {
            tex.set(image, opts);
            tex
        }
        None => ui.ctx().load_texture("sqyre-overlay-s-trace", image, opts),
    };
    ui.ctx().data_mut(|d| {
        d.insert_temp(id, tex.clone());
        d.insert_temp(id.with("frame_nr"), frame);
    });
    tex
}

/// Brand loading spinner sized like [`egui::Spinner`] (`interact_size.y`).
pub(crate) fn brand_spinner(ui: &mut Ui) -> Response {
    brand_spinner_sized(ui, ui.spacing().interact_size.y)
}

/// Brand loading spinner at an explicit square side (points).
pub(crate) fn brand_spinner_sized(ui: &mut Ui, side: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(side, side), Sense::hover());
    response.widget_info(|| WidgetInfo::new(WidgetType::ProgressIndicator));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let glyph = egui::Rect::from_center_size(rect.center(), rect.size() * 0.92);
    paint_trace_spinner(ui, glyph, crate::theme::tokens().accent);
    // Animated — request_repaint_after, not a bare request_repaint, which can
    // be dropped on an idle window and freeze the sweep (see sqyre_ui::toolbar).
    ui.ctx().request_repaint_after(SPINNER_TICK);
    response
}

/// Brand spinner beside a loading message. The spinner keeps the UI repainting.
pub fn loading_line(ui: &mut Ui, text: impl Into<egui::WidgetText>) -> Response {
    ui.horizontal(|ui| {
        brand_spinner(ui);
        ui.label(text)
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spinner_keeps_requesting_repaints() {
        let mut h = egui_kittest::Harness::builder()
            .with_size([64.0, 64.0])
            .build_ui(|ui| {
                brand_spinner(ui);
            });
        h.input_mut().time = Some(0.0);
        h.run_steps(1);
        let delay = h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        assert!(
            delay < std::time::Duration::MAX,
            "an animated spinner must keep scheduling repaints"
        );
    }

    #[test]
    fn loading_line_shows_the_message_beside_the_spinner() {
        use egui_kittest::kittest::Queryable;
        let mut h = egui_kittest::Harness::builder()
            .with_size([240.0, 48.0])
            .build_ui(|ui| {
                loading_line(ui, "Loading windows…");
            });
        h.run_steps(1);
        h.get_by_label("Loading windows…");
        h.get_by_role(egui::accesskit::Role::ProgressIndicator);
    }
}
