//! The brand loading spinner: the Sqyre S drawn from its real
//! upper/lower strokes, with one gap sweeping down the S's own
//! figure-8 (today's `widgets/spinner.rs`, on the texture store
//! instead of egui temp memory). Drop-in replacement for
//! `egui::Spinner`; while it shows it asks for the next frame at
//! its pace ([`SPINNER_TICK`] via `Repaint::At`).

use std::time::Duration;

use super::brand_s;
use super::drawn::Points;
use super::texture::{TextureKey, TextureStore};

/// Repaint cadence of the brand trace spinner (~20 fps). A bare
/// tick can be dropped on an idle window, freezing the sweep.
pub(super) const SPINNER_TICK: Duration = Duration::from_millis(50);

/// Full-image UV for a texture painted whole into a rect.
fn full_uv() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::ONE)
}

/// The brand spinner at `side`: allocates its square, paints the
/// sweeping S, keeps repainting at [`SPINNER_TICK`]. Its frame
/// texture lives in `textures` (one handle, re-imaged each frame).
pub(crate) fn spinner(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    side: Points,
    color: egui::Color32,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(side.get(), side.get()), egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::new(egui::WidgetType::ProgressIndicator));
    if ui.is_rect_visible(rect) {
        // The glyph fills most of the allocated square, letterboxed
        // to the S's own aspect inside paint.
        let glyph = egui::Rect::from_center_size(rect.center(), rect.size() * 0.92);
        paint_trace_spinner(ui, textures, glyph, color);
    }
    crate::Repaint::At(SPINNER_TICK).apply(ui.ctx());
    response
}

/// Draw the S from `ui`'s clock into `rect` (letterboxed to keep
/// the S's aspect — callers control the margin).
fn paint_trace_spinner(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    rect: egui::Rect,
    color: egui::Color32,
) {
    let phase = ui.input(|i| i.time) as f32 * brand_s::SWEEP_PER_SEC;
    let tex = trace_frame_texture(ui, textures, phase);
    let scale = (rect.width() / brand_s::GLYPH_W).min(rect.height() / brand_s::GLYPH_H);
    let glyph = egui::Rect::from_center_size(
        rect.center(),
        egui::vec2(brand_s::GLYPH_W * scale, brand_s::GLYPH_H * scale),
    );
    ui.painter().image(tex.id(), glyph, full_uv(), color);
}

/// This frame's S with the sweep window applied per-pixel — rebuilt
/// into the store's one handle each call (every spinner in a frame
/// shares `phase`, which derives from the input clock).
fn trace_frame_texture(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    phase: f32,
) -> egui::TextureHandle {
    let (up, down) = (brand_s::half_mask(true), brand_s::half_mask(false));
    let (w, h) = (up.w as usize, up.h as usize);
    let mask_scale = up.h as f32 / brand_s::GLYPH_H;
    let mut rgba = vec![0u8; w * h * 4];
    for py in 0..h {
        let y = (py as f32 + 0.5) / mask_scale - brand_s::GLYPH_H * 0.5;
        for px in 0..w {
            let x = (px as f32 + 0.5) / mask_scale - brand_s::GLYPH_W * 0.5;
            let i = py * w + px;
            let a = up.alpha[i].max(down.alpha[i]) as f32 * brand_s::trace_weight(x, y, phase);
            rgba[i * 4..i * 4 + 4].copy_from_slice(&[0xff, 0xff, 0xff, a.round() as u8]);
        }
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
    textures.replace(
        ui.ctx(),
        TextureKey::SpinnerFrame,
        "sqyre-spinner-frame",
        image,
    )
}
