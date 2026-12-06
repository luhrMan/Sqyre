//! Sqyre brand icon (sqyre-lite).
//!
//! `sqyre_brand_icon` renders the embedded Sqyre shield; `svg_rgba` rasterizes
//! SVG to egui-ready straight-alpha RGBA. UI variables (`BRAND_*`) live in
//! [`crate::ui::ui_vars`]; only code lives here.

use eframe::egui;
use egui::{Ui, Vec2};

use crate::ui::ui_vars::{BRAND_ICON, BRAND_ICON_SIZE, BRAND_LABEL, BRAND_TEXTURE_KEY};

// --- RGBA / SVG rasterization --------------------------------------------

/// Bytes per pixel in RGBA.
const RGBA_CHANNELS: usize = 4;
/// Index of the alpha channel within an RGBA pixel.
const ALPHA_CHANNEL: usize = 3;
/// Index of the red channel.
const RED_CHANNEL: usize = 0;
/// Index of the green channel.
const GREEN_CHANNEL: usize = 1;
/// Index of the blue channel.
const BLUE_CHANNEL: usize = 2;
/// Fully transparent alpha (no contribution).
const NO_ALPHA: u8 = 0;
/// Fully opaque alpha (u8 max).
const FULL_ALPHA: u8 = u8::MAX;
/// Neutral color byte (black / no channel contribution).
const NO_COLOR: u8 = 0;
/// Alpha divisor converting `u8` alpha to a `0.0..=1.0` factor.
const ALPHA_MAX_F32: f32 = 255.0;
/// Lower clamp bound for normalized color channels.
const CHANNEL_MIN: f32 = 0.0;
/// Upper clamp bound for normalized color channels (== `ALPHA_MAX_F32`).
const CHANNEL_MAX: f32 = 255.0;
/// No intrinsic size / no translation.
const ZERO_F32: f32 = 0.0;
/// Sentinel invalid (non-positive intrinsic) size.
const NO_SIZE_U32: u32 = 0;
/// Sentinel invalid (non-positive) float size.
const NO_SIZE_F32: f32 = 0.0;
/// Halving factor used to center the SVG in the pixmap.
const CENTER_DIVISOR: f32 = 2.0;

/// Oversampling factor: rasterize the SVG above display size for crispness.
const BRAND_SUPERSAMPLE: f32 = 1.0;
/// Minimum rasterized texture size in pixels (at zero/negative UI scale).
const BRAND_TEXTURE_MIN_PX: u32 = 1;

/// Rasterized texture size in pixels for a given UI scale (`pixels_per_point`).
/// Display stays `BRAND_ICON_SIZE` points; texture pixels track UI scale so the
/// SVG re-renders crisply instead of upscaling a fixed-size bitmap.
fn brand_texture_px(ui_scale: f32) -> u32 {
    let px = (BRAND_ICON_SIZE * ui_scale * BRAND_SUPERSAMPLE).round() as u32;
    px.max(BRAND_TEXTURE_MIN_PX)
}

/// Only-`egui` Sqyre brand icon, rendered `BRAND_ICON_SIZE` square.
/// SVG re-rasterized at output resolution for the current UI scale; cached as
/// an egui texture keyed by `BRAND_TEXTURE_KEY` + rasterized px.
pub fn sqyre_brand_icon(ui: &mut Ui) -> egui::Response {
    let ctx = ui.ctx().clone();
    // Re-rasterize at output resolution when UI scale changes; cache per px size.
    let px = brand_texture_px(ctx.pixels_per_point());
    let cache_key = egui::Id::new(BRAND_TEXTURE_KEY).with(px);
    let texture = ctx
        .data(|d| d.get_temp::<egui::TextureHandle>(cache_key))
        .unwrap_or_else(|| {
            let (rgba, w, h) =
                svg_rgba(BRAND_ICON, px).expect("embedded Sqyre brand SVG must rasterize");
            let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
            let texture = ctx.load_texture(BRAND_TEXTURE_KEY, color, egui::TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp(cache_key, texture.clone()));
            texture
        });
    let image = egui::Image::from_texture(egui::load::SizedTexture::new(
        texture.id(),
        texture.size_vec2(),
    ))
    .fit_to_exact_size(Vec2::splat(BRAND_ICON_SIZE))
    .alt_text(BRAND_LABEL);
    ui.add(image)
}

/// Rasterize an SVG to unpremultiplied straight-alpha RGBA, `size`x`size`.
///
/// `image` cannot decode SVG; `resvg` renders it. Returns `None` on `size == 0`,
/// unparseable SVG, or non-positive intrinsic size.
pub fn svg_rgba(svg: &[u8], size: u32) -> Option<(Vec<u8>, u32, u32)> {
    if size == NO_SIZE_U32 {
        return None;
    }
    let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;
    let svg_w = tree.size().width();
    let svg_h = tree.size().height();
    if svg_w <= NO_SIZE_F32 || svg_h <= NO_SIZE_F32 {
        return None;
    }
    let scale = (size as f32 / svg_w).min(size as f32 / svg_h);
    let tx = (size as f32 - svg_w * scale) / CENTER_DIVISOR;
    let ty = (size as f32 - svg_h * scale) / CENTER_DIVISOR;
    let transform = resvg::tiny_skia::Transform::from_row(scale, ZERO_F32, ZERO_F32, scale, tx, ty);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let mut rgba = pixmap.take();
    unpremultiply_rgba(&mut rgba);
    Some((rgba, size, size))
}

/// tiny-skia stores premultiplied RGBA; egui `ColorImage` wants straight alpha.
fn unpremultiply_rgba(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<RGBA_CHANNELS>().0 {
        let a = px[ALPHA_CHANNEL];
        if a == NO_ALPHA {
            px[RED_CHANNEL] = NO_COLOR;
            px[GREEN_CHANNEL] = NO_COLOR;
            px[BLUE_CHANNEL] = NO_COLOR;
        } else if a < FULL_ALPHA {
            let af = f32::from(a) / ALPHA_MAX_F32;
            px[RED_CHANNEL] = rescale_color(px[RED_CHANNEL], af);
            px[GREEN_CHANNEL] = rescale_color(px[GREEN_CHANNEL], af);
            px[BLUE_CHANNEL] = rescale_color(px[BLUE_CHANNEL], af);
        }
    }
}

/// Undo premultiplication for one color channel given alpha factor `af`.
fn rescale_color(channel: u8, af: f32) -> u8 {
    ((f32::from(channel) / af)
        .round()
        .clamp(CHANNEL_MIN, CHANNEL_MAX)) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rasterized size used by the brand-icon test.
    const TEST_TEXTURE_PX: u32 = 24;

    #[test]
    fn brand_svg_rasterizes_to_opaque_rgba() {
        let (rgba, w, h) = svg_rgba(BRAND_ICON, TEST_TEXTURE_PX).expect("brand SVG rasterizes");
        assert_eq!((w, h), (TEST_TEXTURE_PX, TEST_TEXTURE_PX));
        assert_eq!(
            rgba.len(),
            (TEST_TEXTURE_PX * TEST_TEXTURE_PX) as usize * RGBA_CHANNELS
        );
        assert!(
            rgba.as_chunks::<RGBA_CHANNELS>()
                .0
                .iter()
                .any(|px| px[ALPHA_CHANNEL] > NO_ALPHA),
            "rasterized brand SVG must contain opaque pixels"
        );
    }

    #[test]
    fn brand_texture_px_tracks_ui_scale() {
        assert_eq!(brand_texture_px(1.0), BRAND_ICON_SIZE.round() as u32);
        assert_eq!(
            brand_texture_px(2.0),
            (BRAND_ICON_SIZE * 2.0).round() as u32,
            "texture px should scale with UI scale"
        );
        assert_eq!(brand_texture_px(0.0), BRAND_TEXTURE_MIN_PX);
    }

    #[test]
    fn svg_rgba_rejects_zero_size_and_garbage() {
        assert!(svg_rgba(BRAND_ICON, NO_SIZE_U32).is_none());
        assert!(svg_rgba(b"not svg", TEST_TEXTURE_PX).is_none());
    }
}
