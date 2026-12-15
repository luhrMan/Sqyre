//! The mask editor view and its live preview scrim (I15's
//! hand-written drawing views; data-editor-forms.md, Masks):
//! while a mask has an image the image is the mask and the shape
//! settings are hidden (kept, unchecked); without one the shape
//! fields edit as usual. The preview paints the shape's scrim —
//! transparent where kept, theme scrim where excluded — over an
//! item image, from the mask being edited, so geometry edits show
//! immediately. Today's `data_editor/mask_preview.rs`, rebuilt on
//! the texture store's decode.

use std::hash::{Hash, Hasher};

use sqyre_next_domain::{Mask, MaskShape, Percent, ScalarValue};
use sqyre_next_theme::{Color, Theme};

use super::drawn::Pen;
use super::image_view::ImageViewState;
use super::texture::decode_rgba;
use crate::intent::Intent;
use crate::shell::to_egui_color;
use crate::view::{ShowCx, View};

/// Shape geometry of a mask with no image, in percents (today's
/// `MaskShapeParams`): centre and size as percentages of the
/// image, radius as a percent of the shorter side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MaskShapeParams {
    pub(crate) circle: bool,
    pub(crate) inverse: bool,
    pub(crate) center_x: f32,
    pub(crate) center_y: f32,
    pub(crate) base: f32,
    pub(crate) height: f32,
    pub(crate) radius: f32,
}

impl MaskShapeParams {
    /// The geometry `mask` previews with: literal percents as
    /// written, expressions and garbage at today's 50 defaults.
    pub(crate) fn from_mask(mask: &Mask) -> Self {
        Self {
            circle: matches!(mask.shape, MaskShape::Circle),
            inverse: mask.inverse,
            center_x: percent_of(&mask.center_x, 50.0),
            center_y: percent_of(&mask.center_y, 50.0),
            base: percent_of(&mask.base, 50.0),
            height: percent_of(&mask.height, 50.0),
            radius: percent_of(&mask.radius, 50.0),
        }
    }
}

/// Parse a mask percent field; `{var}` / empty / garbage → `default`.
fn mask_percent_str(s: &str, default: f32) -> f32 {
    let t = s.trim();
    if t.is_empty() || t.contains('$') || t.contains('{') {
        return default;
    }
    t.parse::<f32>().unwrap_or(default).clamp(0.0, 100.0)
}

fn percent_of(value: &Percent<ScalarValue>, default: f32) -> f32 {
    match &value.0 {
        ScalarValue::Int(n) => (*n as f32).clamp(0.0, 100.0),
        ScalarValue::Float(f) => (*f as f32).clamp(0.0, 100.0),
        ScalarValue::String(s) => mask_percent_str(s, default),
        ScalarValue::Bool(_) | ScalarValue::Null => default,
    }
}

/// Whether pixel `(x, y)` in a `w`×`h` image is kept by `params`.
pub(crate) fn shape_keeps_pixel(
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    p: &MaskShapeParams,
) -> bool {
    let w = w.max(1) as f32;
    let h = h.max(1) as f32;
    let cx = p.center_x / 100.0 * w;
    let cy = p.center_y / 100.0 * h;
    let inside = if p.circle {
        let r = p.radius / 100.0 * w.min(h);
        let dx = (x as f32 + 0.5) - cx;
        let dy = (y as f32 + 0.5) - cy;
        dx * dx + dy * dy <= r * r
    } else {
        let half_w = p.base / 100.0 * w * 0.5;
        let half_h = p.height / 100.0 * h * 0.5;
        let px = x as f32 + 0.5;
        let py = y as f32 + 0.5;
        (px - cx).abs() <= half_w && (py - cy).abs() <= half_h
    };
    if p.inverse {
        inside
    } else {
        !inside
    }
}

/// RGBA bytes: transparent kept, `scrim` where excluded.
pub(crate) fn build_shape_scrim_rgba(
    w: usize,
    h: usize,
    p: &MaskShapeParams,
    scrim: egui::Color32,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let [sr, sg, sb, sa] = scrim.to_srgba_unmultiplied();
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            if !shape_keeps_pixel(x, y, w, h, p) {
                out[i] = sr;
                out[i + 1] = sg;
                out[i + 2] = sb;
                out[i + 3] = sa;
            }
        }
    }
    out
}

/// RGBA bytes from a mask image (any channel > 0 = kept), scaled
/// nearest-neighbour to `tw`×`th`.
pub(crate) fn build_png_scrim_rgba(
    src_rgba: &[u8],
    src_w: usize,
    src_h: usize,
    tw: usize,
    th: usize,
    scrim: egui::Color32,
) -> Vec<u8> {
    let mut out = vec![0u8; tw * th * 4];
    if src_w == 0 || src_h == 0 || tw == 0 || th == 0 {
        return out;
    }
    let [sr, sg, sb, sa] = scrim.to_srgba_unmultiplied();
    for y in 0..th {
        let sy = y * src_h / th;
        for x in 0..tw {
            let sx = x * src_w / tw;
            let s = (sy * src_w + sx) * 4;
            let kept = (src_rgba[s] | src_rgba[s + 1] | src_rgba[s + 2]) > 0;
            if !kept {
                let i = (y * tw + x) * 4;
                out[i] = sr;
                out[i + 1] = sg;
                out[i + 2] = sb;
                out[i + 3] = sa;
            }
        }
    }
    out
}

/// What a cached scrim was built from: its size and either the
/// shape params or the mask image's content hash.
#[derive(Debug, Clone, PartialEq)]
enum MaskScrimFingerprint {
    Shape { size: u32, params: MaskShapeParams },
    Png { size: u32, content_hash: u64 },
}

/// The preview scrim cache: view state owned by the showing view.
#[derive(Default)]
pub struct MaskScrimState {
    cached: Option<(MaskScrimFingerprint, egui::TextureHandle)>,
}

/// Ensure `state` holds a scrim texture for the current inputs:
/// the mask image's own alpha when `png_bytes` decode, else the
/// shape. `None` when image bytes were given but do not decode.
pub(crate) fn ensure_mask_scrim(
    ctx: &egui::Context,
    state: &mut MaskScrimState,
    size: u32,
    png_bytes: Option<&[u8]>,
    shape: &MaskShapeParams,
    scrim: Color,
) -> Option<egui::TextureHandle> {
    let size = size.max(8);
    let fingerprint = match png_bytes {
        Some(bytes) => {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            bytes.hash(&mut hasher);
            MaskScrimFingerprint::Png {
                size,
                content_hash: hasher.finish(),
            }
        }
        None => MaskScrimFingerprint::Shape {
            size,
            params: *shape,
        },
    };
    if let Some((cached, tex)) = &state.cached {
        if *cached == fingerprint {
            return Some(tex.clone());
        }
    }
    let scrim = to_egui_color(scrim);
    let s = size as usize;
    let rgba = match &fingerprint {
        MaskScrimFingerprint::Shape { size, params } => {
            let s = *size as usize;
            build_shape_scrim_rgba(s, s, params, scrim)
        }
        MaskScrimFingerprint::Png { size, .. } => {
            let (sw, sh, raw) = decode_rgba(png_bytes?)?;
            let s = *size as usize;
            build_png_scrim_rgba(&raw, sw, sh, s, s, scrim)
        }
    };
    let image = egui::ColorImage::from_rgba_unmultiplied([s, s], &rgba);
    let tex = ctx.load_texture("mask_scrim_overlay", image, egui::TextureOptions::NEAREST);
    state.cached = Some((fingerprint, tex.clone()));
    Some(tex)
}

/// Paint a scrim texture stretched over `rect`.
pub(crate) fn paint_mask_scrim_over(pen: &Pen<'_>, rect: egui::Rect, tex: &egui::TextureHandle) {
    if !rect.is_positive() {
        return;
    }
    pen.image(
        tex.id(),
        rect,
        super::image_view::full_uv(),
        egui::Color32::WHITE,
    );
}

/// The mask editor (data-editor-forms.md, Masks): shape fields,
/// or — while the mask has an image — only Inverse and the note
/// that the shape settings are kept but unused; plus a live
/// preview scrim over `preview_bytes` when the app supplies one.
/// `image_bytes` is the mask's own image (its scrim source);
/// `has_image` is the catalog's answer for this mask.
pub struct MaskEditor<'a> {
    pub mask: &'a mut Mask,
    pub has_image: bool,
    pub image_bytes: Option<&'a [u8]>,
    pub preview_bytes: Option<&'a [u8]>,
    pub zoom: &'a mut ImageViewState,
    pub scrim_state: &'a mut MaskScrimState,
}

impl View for MaskEditor<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        if self.has_image {
            cx.text("Shape settings are kept but not used while the mask has an image.");
            let inverse = &mut self.mask.inverse;
            if super::checkbox::checkbox(cx.ui(), "Inverse", inverse, "Inverse") {
                cx.intent(Intent::Edited(cx.path().clone()));
            }
        } else {
            cx.form(self.mask);
        }
        let Some(preview) = self.preview_bytes else {
            return;
        };
        let theme: &Theme = cx.theme();
        let (ui, _view_cx, _intents, _theme, _place, textures) = cx.parts();
        let available = ui.available_width();
        let box_size = egui::vec2(available, (available * 0.75).clamp(80.0, 240.0));
        let params = MaskShapeParams::from_mask(self.mask);
        let (_response, content) = super::image_view::image_view(
            ui,
            textures,
            self.zoom,
            preview,
            box_size,
            "Mask preview",
            theme,
        );
        let scrim_color = theme.palette().scrim;
        if let Some(scrim_tex) = ensure_mask_scrim(
            ui.ctx(),
            self.scrim_state,
            128,
            self.image_bytes,
            &params,
            scrim_color,
        ) {
            let pen = Pen::new(ui.painter());
            paint_mask_scrim_over(&pen, content, &scrim_tex);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect_params(inverse: bool) -> MaskShapeParams {
        MaskShapeParams {
            circle: false,
            inverse,
            center_x: 50.0,
            center_y: 50.0,
            base: 50.0,
            height: 50.0,
            radius: 0.0,
        }
    }

    fn circle_params(inverse: bool) -> MaskShapeParams {
        MaskShapeParams {
            circle: true,
            inverse,
            center_x: 50.0,
            center_y: 50.0,
            base: 0.0,
            height: 0.0,
            radius: 25.0,
        }
    }

    fn scrim() -> egui::Color32 {
        to_egui_color(Theme::brand().palette().scrim)
    }

    #[test]
    fn mask_percent_defaults_on_var_or_garbage() {
        assert_eq!(mask_percent_str("50", 10.0), 50.0);
        assert_eq!(mask_percent_str("{x}", 50.0), 50.0);
        assert_eq!(mask_percent_str("", 40.0), 40.0);
        assert_eq!(mask_percent_str("nope", 33.0), 33.0);
        assert_eq!(mask_percent_str("150", 0.0), 100.0);
    }

    #[test]
    fn inverse_rect_keeps_center_excludes_corner() {
        let p = rect_params(true);
        assert!(shape_keeps_pixel(16, 16, 32, 32, &p));
        assert!(!shape_keeps_pixel(0, 0, 32, 32, &p));
        let rgba = build_shape_scrim_rgba(32, 32, &p, scrim());
        let c = (16 * 32 + 16) * 4;
        assert_eq!(&rgba[c..c + 4], &[0, 0, 0, 0]);
        assert_eq!(&rgba[0..4], &scrim().to_srgba_unmultiplied());
    }

    #[test]
    fn non_inverse_rect_scrims_center() {
        let p = rect_params(false);
        assert!(!shape_keeps_pixel(16, 16, 32, 32, &p));
        assert!(shape_keeps_pixel(0, 0, 32, 32, &p));
    }

    #[test]
    fn inverse_circle_keeps_center() {
        let p = circle_params(true);
        assert!(shape_keeps_pixel(16, 16, 32, 32, &p));
        assert!(!shape_keeps_pixel(0, 0, 32, 32, &p));
    }

    #[test]
    fn png_scrim_keeps_white_excludes_black() {
        let src = [
            255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 255,
        ];
        let expected = scrim().to_srgba_unmultiplied();
        let out = build_png_scrim_rgba(&src, 2, 2, 2, 2, scrim());
        assert_eq!(&out[0..4], &[0, 0, 0, 0]);
        assert_eq!(&out[4..8], &expected);
        assert_eq!(&out[8..12], &expected);
        assert_eq!(&out[12..16], &[0, 0, 0, 0]);
    }

    #[test]
    fn params_from_mask_read_literals_and_default_expressions() {
        let mask = Mask {
            center_x: Percent(ScalarValue::Float(25.0)),
            base: Percent(ScalarValue::String("{w}".to_string())),
            ..Default::default()
        };
        let params = MaskShapeParams::from_mask(&mask);
        assert_eq!(params.center_x, 25.0);
        assert_eq!(params.base, 50.0, "an expression previews at the default");
        assert!(!params.circle);
    }
}
