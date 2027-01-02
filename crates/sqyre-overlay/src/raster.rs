//! CPU rasterizer for native overlay buttons (colors, radius, Phosphor icon).

use egui_phosphor::Variant;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use fontdue::layout::{CoordinateSystem, Layout, LayoutSettings, TextStyle};
use fontdue::Font;
use sqyre_theme::{brand_s, Color};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_theme::{ChipColors, OverlayChrome, OverlayMetrics};
use std::sync::OnceLock;

/// Overlay popup sizes, from the theme (one metrics value instead of
/// literals at paint sites).
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn metrics() -> OverlayMetrics {
    OverlayMetrics::brand()
}

/// Tip panel fill as RGB, for window backing pixels (X11 tip/menu,
/// Win32 regions share the painted panel colour).
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub fn tip_bg_rgb() -> [u8; 3] {
    let c = OverlayChrome::TIP_BG;
    [c.r(), c.g(), c.b()]
}

#[cfg(target_os = "linux")]
const UI_FONT_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf",
    "/usr/local/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
];
#[cfg(target_os = "windows")]
const UI_FONT_CANDIDATES: &[&str] = &[
    r"C:\Windows\Fonts\segoeui.ttf",
    r"C:\Windows\Fonts\arial.ttf",
];

/// Mutable RGBA8 destination: `rgba` is row-major with length `w * h * 4`.
///
/// Bundles the `(buffer, width, height)` triple every drawing helper needs so
/// they take a canvas plus their own geometry instead of re-threading all three.
struct Canvas<'a> {
    rgba: &'a mut [u8],
    w: u32,
    h: u32,
}

impl Canvas<'_> {
    /// Byte offset of pixel `(x, y)`, or `None` when outside the buffer.
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return None;
        }
        Some(((y as u32 * self.w + x as u32) * 4) as usize)
    }
}

/// One selectable menu row: `(name, x, y, w, h)` in window coordinates.
/// An empty `name` marks the Cancel row.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub type MenuRow = (String, i32, i32, u32, u32);

/// One button face to paint, and the state it is in.
///
/// `face.bg[3] == 0` means no fill: only border / icon / spinner ink are
/// written. [`rasterize_argb`] (32-bit face) honors real translucency;
/// `rasterize_opaque` (24-bit face) paints the same face with any
/// `bg[3] > 0` made opaque and uses alpha as an XFixes ShapeBounding mask.
#[derive(Debug, Clone, Copy)]
pub struct ButtonPaint {
    pub face: crate::ButtonFace,
    pub hovered: bool,
    pub busy: bool,
    pub busy_phase: f32,
}

impl ButtonPaint {
    /// Raster input for one live button state (`w`/`h` clamped to ≥1 px).
    pub fn from_face(face: &crate::ButtonFace, hovered: bool, busy: bool, busy_phase: f32) -> Self {
        Self {
            face: crate::ButtonFace {
                w: face.w.max(1),
                h: face.h.max(1),
                ..*face
            },
            hovered,
            busy,
            busy_phase,
        }
    }
}

fn phosphor_font() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        Font::from_bytes(
            Variant::Regular.font_bytes(),
            fontdue::FontSettings::default(),
        )
        .expect("Phosphor Regular font")
    })
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn ui_font() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        for path in UI_FONT_CANDIDATES {
            if let Ok(bytes) = std::fs::read(path) {
                if let Ok(font) = Font::from_bytes(bytes, fontdue::FontSettings::default()) {
                    return font;
                }
            }
        }
        // Bundled proportional fallback (prefer system Liberation/DejaVu above).
        Font::from_bytes(
            epaint_default_fonts::UBUNTU_LIGHT,
            fontdue::FontSettings::default(),
        )
        .expect("Ubuntu Light font")
    })
}

/// Corner radius for a tip window shape at the given UI scale (`pixels_per_point`).
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub fn tip_corner_px(ui_scale: f32) -> f32 {
    metrics().corner_px * ui_scale.max(0.01)
}

/// Opaque tip panel: `(width, height, rgba)`. Empty text → empty buffer / 0 size.
///
/// `ui_scale` is egui `pixels_per_point` (OS DPI × Settings → UI scale) so tip
/// text tracks overlay button size. Its border is in `accent`.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub fn rasterize_tip(text: &str, ui_scale: f32, accent: Color) -> (u32, u32, Vec<u8>) {
    let text = text.trim();
    if text.is_empty() {
        return (0, 0, Vec::new());
    }
    let m = metrics();
    let o = OverlayChrome::new(accent);
    let font = ui_font();
    let scale = ui_scale.max(0.01);
    let ssaa = m.tip_ssaa.max(1) as f32;
    let font_px = m.tip_font_px * scale * ssaa;
    let pad_x = m.tip_pad_x * scale * ssaa;
    let pad_y = m.tip_pad_y * scale * ssaa;
    let max_text_w = m.tip_max_text_w * scale * ssaa;
    let corner = tip_corner_px(scale) * ssaa;
    let border_w = m.tip_border_w * scale * ssaa;

    // fontdue::layout places each glyph on a shared baseline (manual ymin math
    // was making characters bob independently).
    let mut layout = Layout::new(CoordinateSystem::PositiveYDown);
    layout.reset(&LayoutSettings {
        x: 0.0,
        y: 0.0,
        max_width: Some(max_text_w),
        ..LayoutSettings::default()
    });
    layout.append(&[font], &TextStyle::new(text, font_px, 0));
    let glyphs = layout.glyphs();
    if glyphs.is_empty() {
        return (0, 0, Vec::new());
    }

    let mut ink_min_x = f32::INFINITY;
    let mut ink_min_y = f32::INFINITY;
    let mut ink_max_x = f32::NEG_INFINITY;
    let mut ink_max_y = f32::NEG_INFINITY;
    for g in glyphs {
        ink_min_x = ink_min_x.min(g.x);
        ink_min_y = ink_min_y.min(g.y);
        ink_max_x = ink_max_x.max(g.x + g.width as f32);
        ink_max_y = ink_max_y.max(g.y + g.height as f32);
    }
    if !ink_min_x.is_finite() {
        return (0, 0, Vec::new());
    }

    let text_w = (ink_max_x - ink_min_x).max(1.0);
    let text_h = (ink_max_y - ink_min_y).max(font_px * 0.5);
    let hi_w = (text_w + pad_x * 2.0).ceil().max(1.0) as u32;
    let hi_h = (text_h + pad_y * 2.0).ceil().max(1.0) as u32;
    let mut hi = vec![0u8; (hi_w * hi_h * 4) as usize];
    let mut canvas = Canvas {
        rgba: &mut hi,
        w: hi_w,
        h: hi_h,
    };
    fill_rounded_panel(&mut canvas, corner, border_w, o.tip_border);

    let ox = pad_x - ink_min_x;
    let oy = pad_y - ink_min_y;
    for g in glyphs {
        let (metrics, bitmap) = font.rasterize_config(g.key);
        if metrics.width == 0 || metrics.height == 0 || bitmap.is_empty() {
            continue;
        }
        blit_coverage(
            &mut canvas,
            Coverage {
                bitmap: &bitmap,
                bw: metrics.width,
                bh: metrics.height,
                ox: (ox + g.x).round() as i32,
                oy: (oy + g.y).round() as i32,
            },
            o.tip_fg.to_rgba(),
        );
    }

    if m.tip_ssaa <= 1 {
        return (hi_w, hi_h, hi);
    }
    downsample_box(&hi, hi_w, hi_h, m.tip_ssaa)
}

/// Opaque overlay context menu: `(w, h, rgba, row_hits)` in physical pixels.
/// `hover` / `pressed` are optional row indices (including Cancel); the
/// borders are in `accent`.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub fn rasterize_menu(
    title: &str,
    names: &[String],
    hover: Option<usize>,
    pressed: Option<usize>,
    accent: Color,
) -> (u32, u32, Vec<u8>, Vec<MenuRow>) {
    if names.is_empty() {
        return (0, 0, Vec::new(), Vec::new());
    }
    let m = metrics();
    let o = OverlayChrome::new(accent);
    let font = ui_font();
    let title = title.trim();
    let mut max_text = title.len().max(12) as f32 * 7.5;
    for n in names {
        max_text = max_text.max(n.len() as f32 * 7.5);
    }
    max_text = max_text.max(6.0 * 7.5); // "Cancel"
    let content_w = max_text.clamp(
        m.menu_min_w - m.menu_pad_x * 2.0,
        m.menu_max_w - m.menu_pad_x * 2.0,
    );
    let w = (content_w + m.menu_pad_x * 2.0)
        .ceil()
        .clamp(m.menu_min_w, m.menu_max_w) as u32;
    let title_h = if title.is_empty() {
        0.0
    } else {
        m.menu_title_h
    };
    // title + macro rows + gap + Cancel
    let h = (m.menu_pad_y * 2.0
        + title_h
        + names.len() as f32 * m.menu_row_h
        + m.menu_gap
        + m.menu_row_h
        + m.menu_bottom_extra)
        .ceil() as u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let mut canvas = Canvas {
        rgba: &mut rgba,
        w,
        h,
    };
    fill_rounded_panel(&mut canvas, m.corner_px, m.tip_border_w, o.tip_border);

    let mut y = m.menu_pad_y;
    if !title.is_empty() {
        draw_line_text(
            &mut canvas,
            font,
            title,
            (m.menu_pad_x, y + m.menu_title_dy, m.tip_font_px * 0.9),
            o.menu_title.to_rgba(),
        );
        y += title_h;
    }

    let mut hits = Vec::with_capacity(names.len() + 1);
    let row_x = m.menu_row_inset;
    let row_w = w.saturating_sub((m.menu_row_inset * 2) as u32);
    let text_inset_y = ((m.menu_row_h - m.tip_font_px) * 0.5).max(0.0);
    for (i, name) in names.iter().enumerate() {
        let row_y = y.round() as i32;
        let row_h = m.menu_row_h.round() as u32;
        let state = row_chip_state(i, hover, pressed);
        let chip = chip_for(&o, false, state);
        fill_row_chip(&mut canvas, (row_x, row_y, row_w, row_h), chip, &m, state);
        hits.push((name.clone(), row_x, row_y, row_w, row_h));
        draw_line_text(
            &mut canvas,
            font,
            name,
            (m.menu_pad_x, y + text_inset_y, m.tip_font_px),
            chip.fg.to_rgba(),
        );
        y += m.menu_row_h;
    }

    y += m.menu_gap;
    let cancel_i = names.len();
    let row_y = y.round() as i32;
    let row_h = m.menu_row_h.round() as u32;
    let state = row_chip_state(cancel_i, hover, pressed);
    let chip = chip_for(&o, true, state);
    fill_row_chip(&mut canvas, (row_x, row_y, row_w, row_h), chip, &m, state);
    hits.push((String::new(), row_x, row_y, row_w, row_h));
    draw_line_text(
        &mut canvas,
        font,
        "Cancel",
        (m.menu_pad_x, y + text_inset_y, m.tip_font_px),
        chip.fg.to_rgba(),
    );

    (w, h, rgba, hits)
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg(any(target_os = "linux", target_os = "windows"))]
enum ChipState {
    Idle,
    Hover,
    Pressed,
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn row_chip_state(i: usize, hover: Option<usize>, pressed: Option<usize>) -> ChipState {
    if pressed == Some(i) {
        ChipState::Pressed
    } else if hover == Some(i) {
        ChipState::Hover
    } else {
        ChipState::Idle
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn chip_for(o: &OverlayChrome, muted: bool, state: ChipState) -> ChipColors {
    match (muted, state) {
        (false, ChipState::Idle) => o.row_idle,
        (false, ChipState::Hover) => o.row_hover,
        (false, ChipState::Pressed) => o.row_pressed,
        (true, ChipState::Idle) => o.muted_idle,
        (true, ChipState::Hover) => o.muted_hover,
        (true, ChipState::Pressed) => o.muted_pressed,
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn fill_row_chip(
    canvas: &mut Canvas<'_>,
    (x, y, rw, rh): (i32, i32, u32, u32),
    chip: ChipColors,
    m: &OverlayMetrics,
    state: ChipState,
) {
    let bg = chip.bg.to_rgba();
    let border = chip.border.to_rgba();
    let radius = m.chip_radius;
    let border_w = if state == ChipState::Idle {
        m.chip_border_w_idle
    } else {
        m.chip_border_w_active
    };
    for py in y..(y + rh as i32) {
        for px in x..(x + rw as i32) {
            let Some(i) = canvas.index(px, py) else {
                continue;
            };
            let lx = px - x;
            let ly = py - y;
            let d = sd_rounded_rect(
                lx as f32 + 0.5,
                ly as f32 + 0.5,
                rw as f32,
                rh as f32,
                radius,
            );
            if d > 0.0 {
                continue;
            }
            canvas.rgba[i] = bg[0];
            canvas.rgba[i + 1] = bg[1];
            canvas.rgba[i + 2] = bg[2];
            canvas.rgba[i + 3] = 255;
            if d >= -border_w {
                canvas.rgba[i] = border[0];
                canvas.rgba[i + 1] = border[1];
                canvas.rgba[i + 2] = border[2];
            }
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn draw_line_text(
    canvas: &mut Canvas<'_>,
    font: &Font,
    text: &str,
    (x, y, px): (f32, f32, f32),
    color: [u8; 4],
) {
    let mut layout = Layout::new(CoordinateSystem::PositiveYDown);
    layout.reset(&LayoutSettings {
        x: 0.0,
        y: 0.0,
        max_width: Some((canvas.w as f32 - x - metrics().menu_pad_x).max(8.0)),
        ..LayoutSettings::default()
    });
    layout.append(&[font], &TextStyle::new(text, px, 0));
    let glyphs = layout.glyphs();
    if glyphs.is_empty() {
        return;
    }
    let mut ink_min_y = f32::INFINITY;
    for g in glyphs {
        ink_min_y = ink_min_y.min(g.y);
    }
    let oy = y - ink_min_y;
    for g in glyphs {
        let (metrics, bitmap) = font.rasterize_config(g.key);
        if metrics.width == 0 || metrics.height == 0 || bitmap.is_empty() {
            continue;
        }
        blit_coverage(
            canvas,
            Coverage {
                bitmap: &bitmap,
                bw: metrics.width,
                bh: metrics.height,
                ox: (x + g.x).round() as i32,
                oy: (oy + g.y).round() as i32,
            },
            color,
        );
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn fill_rounded_panel(canvas: &mut Canvas<'_>, corner: f32, border_w: f32, border: Color) {
    let border = border.to_rgba();
    let (w, h) = (canvas.w, canvas.h);
    let r = corner.min((w.min(h) as f32) * 0.5);
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let d = sd_rounded_rect(x as f32 + 0.5, y as f32 + 0.5, w as f32, h as f32, r);
            let Some(i) = canvas.index(x, y) else {
                continue;
            };
            // Always fill the window rect with panel RGB so shape misses are not black flecks.
            let bg = tip_bg_rgb();
            canvas.rgba[i] = bg[0];
            canvas.rgba[i + 1] = bg[1];
            canvas.rgba[i + 2] = bg[2];
            canvas.rgba[i + 3] = 255;
            if d <= 0.0 && border_w > 0.0 && d >= -border_w {
                let edge = ((border_w + d) / border_w).clamp(0.0, 1.0);
                let a = (border[3] as f32 / 255.0) * edge;
                stamp_over(&mut canvas.rgba[i..i + 4], border, a);
            }
        }
    }
}

/// Glyph coverage bitmap (`bw` × `bh`, 8-bit alpha) blitted at `(ox, oy)`.
#[cfg(any(target_os = "linux", target_os = "windows"))]
struct Coverage<'a> {
    bitmap: &'a [u8],
    bw: usize,
    bh: usize,
    ox: i32,
    oy: i32,
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn blit_coverage(canvas: &mut Canvas<'_>, cov: Coverage<'_>, color: [u8; 4]) {
    let a_scale = color[3] as f32 / 255.0;
    for gy in 0..cov.bh {
        for gx in 0..cov.bw {
            let cover = cov.bitmap[gy * cov.bw + gx] as f32 / 255.0;
            if cover < 0.01 {
                continue;
            }
            let Some(i) = canvas.index(cov.ox + gx as i32, cov.oy + gy as i32) else {
                continue;
            };
            stamp_over(&mut canvas.rgba[i..i + 4], color, cover * a_scale);
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn downsample_box(src: &[u8], sw: u32, sh: u32, factor: u32) -> (u32, u32, Vec<u8>) {
    let f = factor.max(1);
    let dw = (sw / f).max(1);
    let dh = (sh / f).max(1);
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    let inv = 1.0 / (f * f) as f32;
    for dy in 0..dh {
        for dx in 0..dw {
            let mut acc = [0.0_f32; 4];
            for oy in 0..f {
                for ox in 0..f {
                    let sx = dx * f + ox;
                    let sy = dy * f + oy;
                    if sx >= sw || sy >= sh {
                        continue;
                    }
                    let i = ((sy * sw + sx) * 4) as usize;
                    acc[0] += src[i] as f32;
                    acc[1] += src[i + 1] as f32;
                    acc[2] += src[i + 2] as f32;
                    acc[3] += src[i + 3] as f32;
                }
            }
            let o = ((dy * dw + dx) * 4) as usize;
            out[o] = (acc[0] * inv).round() as u8;
            out[o + 1] = (acc[1] * inv).round() as u8;
            out[o + 2] = (acc[2] * inv).round() as u8;
            out[o + 3] = (acc[3] * inv).round() as u8;
        }
    }
    (dw, dh, out)
}

/// Alpha above this is included in the XFixes shape (binary punch-out, not soft glass).
#[cfg(target_os = "linux")]
pub const SHAPE_ALPHA_MIN: u8 = 96;

/// Paint a straight-alpha RGBA8 buffer for a 24-bit face: the ARGB face with
/// any `bg` alpha made opaque (a 24-bit window cannot blend), unpremultiplied.
/// Alpha is the XFixes Bounding mask ([`shape_rects_from_alpha`]).
#[cfg(target_os = "linux")]
pub fn rasterize_opaque(paint: &ButtonPaint) -> Vec<u8> {
    let mut paint = *paint;
    if paint.face.bg[3] > 0 {
        paint.face.bg[3] = 255;
    }
    rasterize_straight(&paint)
}

/// [`rasterize_argb`] with its colours unpremultiplied: straight-alpha
/// RGBA8, as an image of the face is kept.
pub fn rasterize_straight(paint: &ButtonPaint) -> Vec<u8> {
    let mut rgba = rasterize_argb(paint);
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    rgba
}

/// Paint a premultiplied RGBA8 buffer (row-major, length `w*h*4`) for a
/// 32-bit ARGB face.
///
/// Translucency is honored: fill and border are composited by rounded-rect
/// coverage (anti-aliased edge) and ink lands source-over.
/// Corners outside the edge stay alpha 0 — the painted alpha *is* the shape,
/// so an ARGB face needs no XFixes Bounding (and cannot overflow past it).
pub fn rasterize_argb(paint: &ButtonPaint) -> Vec<u8> {
    let w = paint.face.w.max(1) as i32;
    let h = paint.face.h.max(1) as i32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];

    let r = paint.face.corner_radius.clamp(0.0, (w.min(h) as f32) * 0.5);
    let bw = paint.face.border_width.max(0.0);
    let bg_a = paint.face.bg[3] as f32 / 255.0;
    let border_a = paint.face.border[3] as f32 / 255.0;
    let banded = bw > 0.0 && border_a > 0.0;

    for y in 0..h {
        for x in 0..w {
            let d = sd_rounded_rect(x as f32 + 0.5, y as f32 + 0.5, w as f32, h as f32, r);
            let fill_cov = (0.5 - d).clamp(0.0, 1.0);
            if fill_cov <= 0.0 {
                continue;
            }
            let band_cov = if banded {
                (fill_cov - (0.5 - (d + bw)).clamp(0.0, 1.0)).max(0.0)
            } else {
                0.0
            };
            let a_fill = bg_a * fill_cov;
            let a_band = border_a * band_cov;
            let inv = 1.0 - a_band;
            let i = ((y * w + x) * 4) as usize;
            rgba[i] = (paint.face.border[0] as f32 * a_band
                + paint.face.bg[0] as f32 * a_fill * inv)
                .round() as u8;
            rgba[i + 1] = (paint.face.border[1] as f32 * a_band
                + paint.face.bg[1] as f32 * a_fill * inv)
                .round() as u8;
            rgba[i + 2] = (paint.face.border[2] as f32 * a_band
                + paint.face.bg[2] as f32 * a_fill * inv)
                .round() as u8;
            rgba[i + 3] = ((a_band + a_fill * inv) * 255.0).round() as u8;
        }
    }

    stamp_face_ink(&mut rgba, w as u32, h as u32, paint);
    rgba
}

/// Icon glyph, brand S, or busy spinner composited onto the painted face.
fn stamp_face_ink(rgba: &mut [u8], w: u32, h: u32, paint: &ButtonPaint) {
    // Icon: the busy spinner replaces it outright (no dimmed ghost behind).
    let icon_c = if paint.hovered {
        paint.face.icon_hover
    } else {
        paint.face.icon
    };
    let mut canvas = Canvas { rgba, w, h };
    if paint.busy {
        draw_spinner(&mut canvas, paint.busy_phase, paint.face.icon_hover);
    } else if paint.face.brand && icon_c[3] > 0 {
        draw_brand_mark(&mut canvas, icon_c);
    } else if paint.face.icon_glyph != '\0' && icon_c[3] > 0 {
        blit_glyph(
            &mut canvas,
            paint.face.icon_glyph,
            (w.min(h) as f32 * 0.55).max(8.0),
            icon_c,
        );
    }
}

/// Scanline rectangles for pixels with alpha ≥ [`SHAPE_ALPHA_MIN`].
#[cfg(target_os = "linux")]
pub fn shape_rects_from_alpha(rgba: &[u8], w: u32, h: u32) -> Vec<(i16, i16, u16, u16)> {
    if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
        return Vec::new();
    }
    let mut out = Vec::new();
    for y in 0..h {
        let mut x = 0u32;
        while x < w {
            while x < w && rgba[((y * w + x) * 4 + 3) as usize] < SHAPE_ALPHA_MIN {
                x += 1;
            }
            if x >= w {
                break;
            }
            let start = x;
            while x < w && rgba[((y * w + x) * 4 + 3) as usize] >= SHAPE_ALPHA_MIN {
                x += 1;
            }
            let width = (x - start) as u16;
            if width > 0 {
                out.push((start as i16, y as i16, width, 1));
            }
        }
    }
    out
}

fn sd_rounded_rect(px: f32, py: f32, w: f32, h: f32, r: f32) -> f32 {
    let half = [w * 0.5, h * 0.5];
    let p = [px - half[0], py - half[1]];
    let q = [p[0].abs() - (half[0] - r), p[1].abs() - (half[1] - r)];
    let outside = [q[0].max(0.0), q[1].max(0.0)];
    let len = (outside[0] * outside[0] + outside[1] * outside[1]).sqrt();
    len + q[0].min(0.0).max(q[1].min(0.0)) - r
}

/// Source-over ink onto a premultiplied face (`a` already includes src alpha);
/// on an opaque canvas this is a plain blend that keeps alpha 255.
fn stamp_over(dst: &mut [u8], src: [u8; 4], a: f32) {
    let sa = a.clamp(0.0, 1.0);
    if sa < 0.01 {
        return;
    }
    let inv = 1.0 - sa;
    for i in 0..3 {
        dst[i] = ((src[i] as f32) * sa + (dst[i] as f32) * inv)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    dst[3] = (sa * 255.0 + (dst[3] as f32) * inv)
        .round()
        .clamp(0.0, 255.0) as u8;
}

fn blit_glyph(canvas: &mut Canvas<'_>, ch: char, px: f32, color: [u8; 4]) {
    let font = phosphor_font();
    let (metrics, bitmap) = font.rasterize(ch, px);
    if metrics.width == 0 || metrics.height == 0 || bitmap.is_empty() {
        return;
    }
    let ox = (canvas.w as i32 - metrics.width as i32) / 2;
    let oy = (canvas.h as i32 - metrics.height as i32) / 2;
    let a_scale = color[3] as f32 / 255.0;
    for gy in 0..metrics.height {
        for gx in 0..metrics.width {
            let cover = bitmap[gy * metrics.width + gx] as f32 / 255.0;
            if cover < 0.01 {
                continue;
            }
            let Some(i) = canvas.index(ox + gx as i32, oy + gy as i32) else {
                continue;
            };
            let a = cover * a_scale;
            stamp_over(&mut canvas.rgba[i..i + 4], color, a);
        }
    }
}

thread_local! {
    /// Coverage scratch for [`draw_spinner`] — the host thread repaints every
    /// busy button on each 50 ms tick; reuse the `w*h` buffer across frames.
    static SPIN_COV: std::cell::RefCell<Vec<f32>> = const { std::cell::RefCell::new(Vec::new()) };
    /// [`draw_brand_mark`] rasters in one colour, by logo side in physical
    /// px — a handful of button sizes, each rendered from SVG once per
    /// thread and again when the colour changes.
    static BRAND_LOGO: std::cell::RefCell<(Color, Vec<BrandLogo>)> =
        const { std::cell::RefCell::new((sqyre_theme::BRAND_GOLD, Vec::new())) };
}

/// A logo side and its raster, `None` when the SVG failed to render.
type BrandLogo = (u32, Option<Vec<u8>>);

/// S glyph fit on a `w`×`h` face: (scale, cx, cy). Shared by the animated
/// spinner and the busy shape union so both trace identical ink.
fn s_fit(w: u32, h: u32) -> (f32, f32, f32) {
    let scale = (w as f32 / brand_s::GLYPH_W).min(h as f32 / brand_s::GLYPH_H) * brand_s::FACE_FILL;
    (scale, w as f32 * 0.5, h as f32 * 0.5)
}

/// Both S strokes' coverage into `cov` (zeroed first, `w*h`), with
/// `weight(face_px_center, face_py_center)` multiplying each pixel — the
/// sweep gate dims coverage by traversal position.
fn s_coverage(cov: &mut Vec<f32>, w: u32, h: u32, weight: impl Fn(f32, f32) -> f32) {
    let (scale, cx, cy) = s_fit(w, h);
    cov.clear();
    cov.resize((w * h) as usize, 0.0);
    for half in brand_s::halves() {
        brand_s::rasterize_weighted(
            cov.as_mut_slice(),
            w,
            h,
            half,
            |x, y| (cx + x * scale, cy + y * scale),
            &weight,
        );
    }
}

/// Full Sqyre shield logo, rasterized from the brand SVG at the face's exact
/// pixel size so thin strokes stay solid (point-sampling a large bitmap
/// down to button size drops them into scattered dashes).
///
/// Its S and outline are in `color`, whose alpha scales overall opacity
/// (from the button style). Busy state still uses the S spinner.
fn draw_brand_mark(canvas: &mut Canvas<'_>, color: [u8; 4]) {
    let side = (canvas.w.min(canvas.h) as f32 * brand_s::FACE_FILL)
        .round()
        .max(1.0) as u32;
    let ox = (canvas.w.saturating_sub(side) / 2) as i32;
    let oy = (canvas.h.saturating_sub(side) / 2) as i32;
    let a_scale = color[3] as f32 / 255.0;
    BRAND_LOGO.with(|cache| {
        let (drawn_in, cache) = &mut *cache.borrow_mut();
        let accent = Color::rgb(color[0], color[1], color[2]);
        if *drawn_in != accent {
            *drawn_in = accent;
            cache.clear();
        }
        let logo = match cache.iter().position(|(s, _)| *s == side) {
            Some(i) => &cache[i].1,
            None => {
                // `None` (SVG failed to render) is cached too, so a bad asset
                // is not re-parsed every repaint; the face just stays blank.
                let rgba =
                    sqyre_theme::app_icon::app_icon_rgba(side, accent).map(|(rgba, _, _)| rgba);
                cache.push((side, rgba));
                &cache[cache.len() - 1].1
            }
        };
        let Some(src) = logo else {
            return;
        };
        for (si, px) in src.as_chunks::<4>().0.iter().enumerate() {
            let a = px[3] as f32 / 255.0 * a_scale;
            if a < 0.01 {
                continue;
            }
            let x = ox + (si as u32 % side) as i32;
            let y = oy + (si as u32 / side) as i32;
            let Some(i) = canvas.index(x, y) else {
                continue;
            };
            stamp_over(&mut canvas.rgba[i..i + 4], [px[0], px[1], px[2], 255], a);
        }
    });
}

/// Brand spinner: the two S half-strokes drawn as themselves, gated by a
/// sweep window — one gap travels down the S's own figure-8 (upper lobe
/// then lower lobe) and wraps invisibly through the open tips.
fn draw_spinner(canvas: &mut Canvas<'_>, phase: f32, color: [u8; 4]) {
    let (scale, cx, cy) = s_fit(canvas.w, canvas.h);
    SPIN_COV.with(|cov| {
        let mut cov = cov.borrow_mut();
        s_coverage(&mut cov, canvas.w, canvas.h, |px, py| {
            brand_s::trace_weight((px - cx) / scale, (py - cy) / scale, phase)
        });
        stamp_spinner(canvas, cov.as_slice(), color);
    });
}

fn stamp_spinner(canvas: &mut Canvas<'_>, cov: &[f32], color: [u8; 4]) {
    let a_scale = color[3] as f32 / 255.0;
    for (px, &c) in cov.iter().enumerate() {
        let a = c.min(1.0) * a_scale;
        if a < 0.01 {
            continue;
        }
        let i = px * 4;
        stamp_over(&mut canvas.rgba[i..i + 4], color, a);
    }
}

/// Union alpha of the busy face across the spinner's whole orbit (border +
/// S strokes at every position). `ShapeBounding` is applied once per busy
/// flip — per-frame shape updates regress on XWayland — so the busy frames
/// must all paint inside a bounding computed from this union, or strokes
/// clip wherever they leave the first frame's ink.
#[cfg(target_os = "linux")]
pub fn busy_shape_alpha(paint: &ButtonPaint) -> Vec<u8> {
    // The union over a full sweep is the S *fully drawn*: every traversal
    // fraction is inked at some phase, so one full-coverage pass replaces
    // sampling animation frames. Chrome is phase-invariant — rasterize it
    // once without the icon the busy state suppresses.
    let mut chrome = *paint;
    chrome.busy = false;
    chrome.face.icon_glyph = '\u{0}';
    let mut rgba = rasterize_opaque(&chrome);
    let (w, h) = (paint.face.w.max(1), paint.face.h.max(1));
    SPIN_COV.with(|cov| {
        let mut cov = cov.borrow_mut();
        s_coverage(&mut cov, w, h, |_, _| 1.0);
        for (o, &c) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(cov.iter()) {
            o[3] = o[3].max((c.min(1.0) * 255.0).round() as u8);
        }
    });
    rgba
}

#[cfg(all(test, target_os = "linux"))]
mod tip_tests {
    use super::*;

    #[test]
    fn tip_is_compact_and_has_ink() {
        // Every UI font candidate and the bundled fallback is proportional;
        // a monospace "Remove all Gems" would be far wider.
        let (w, h, rgba) = rasterize_tip("Remove all Gems", 1.0, sqyre_theme::BRAND_GOLD);
        assert!((70..160).contains(&w), "w={w}");
        assert!((18..=36).contains(&h), "h={h}");
        assert_eq!(rgba.len(), (w * h * 4) as usize);

        let is_ink = |i: usize| {
            rgba[i] > tip_bg_rgb()[0].saturating_add(20)
                || rgba[i + 1] > tip_bg_rgb()[1].saturating_add(20)
                || rgba[i + 2] > tip_bg_rgb()[2].saturating_add(20)
        };
        let mut first = None;
        let mut last = None;
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                if is_ink(i) {
                    if first.is_none() {
                        first = Some(y);
                    }
                    last = Some(y);
                }
            }
        }
        let first = first.expect("tip text ink");
        let last = last.expect("tip text ink");
        let top_pad = first;
        let bot_pad = h - 1 - last;
        assert!(
            (top_pad as i32 - bot_pad as i32).abs() <= 3,
            "vertical padding imbalance top={top_pad} bot={bot_pad} h={h}"
        );
    }

    #[test]
    fn tip_text_scales_with_ui_scale() {
        let (w1, h1, _) = rasterize_tip("Remove all Gems", 1.0, sqyre_theme::BRAND_GOLD);
        let (w2, h2, _) = rasterize_tip("Remove all Gems", 2.0, sqyre_theme::BRAND_GOLD);
        assert!(w2 > w1, "width should grow with UI scale: 1x={w1} 2x={w2}");
        assert!(h2 > h1, "height should grow with UI scale: 1x={h1} 2x={h2}");
        // ~2× linear; allow SSAA / rounding slack.
        assert!(
            (w2 as f32 / w1 as f32 - 2.0).abs() < 0.35,
            "expected ~2× width, got {}x",
            w2 as f32 / w1 as f32
        );
        assert!(
            (tip_corner_px(2.0) - metrics().corner_px * 2.0).abs() < f32::EPSILON,
            "corner radius must track UI scale"
        );
    }

    #[test]
    fn menu_draws_row_chips_and_cancel_hit() {
        let names = vec!["Row A".into(), "Row B".into()];
        let (w, h, rgba, hits) =
            rasterize_menu("Farm", &names, None, None, sqyre_theme::BRAND_GOLD);
        assert!(w >= 180 && h > 80, "w={w} h={h}");
        assert_eq!(hits.len(), 3); // 2 rows + Cancel
        assert_eq!(hits[0].0, "Row A");
        assert_eq!(hits[1].0, "Row B");
        assert!(hits[2].0.is_empty(), "cancel sentinel");
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        let bright = rgba
            .chunks(4)
            .filter(|p| p[0] > 40 || p[1] > 40 || p[2] > 40)
            .count();
        assert!(
            bright > 100,
            "expected row chip / text ink, bright={bright}"
        );
        let (w2, _, rgba2, _) =
            rasterize_menu("Farm", &names, Some(0), None, sqyre_theme::BRAND_GOLD);
        assert_eq!(w, w2);
        let hover_gold = rgba2
            .chunks(4)
            .filter(|p| p[0] > 0xE0 && p[1] > 0xA0 && p[2] < 0x80)
            .count();
        assert!(
            hover_gold > 20,
            "expected brighter hover border pixels, hover_gold={hover_gold}"
        );
    }

    /// A `size`×`size` face with no icon, not hovered, not busy.
    fn face(
        size: u32,
        bg: [u8; 4],
        border: [u8; 4],
        border_width: f32,
        corner_radius: f32,
    ) -> ButtonPaint {
        ButtonPaint {
            face: crate::ButtonFace {
                x: 0,
                y: 0,
                w: size,
                h: size,
                bg,
                border,
                border_width,
                corner_radius,
                icon_glyph: '\u{0}',
                icon: [0, 0, 0, 0],
                icon_hover: [0, 0, 0, 0],
                brand: false,
            },
            hovered: false,
            busy: false,
            busy_phase: 0.0,
        }
    }

    /// Byte index of pixel `(x, y)` in a `size`-wide RGBA buffer.
    fn px(size: u32, x: u32, y: u32) -> usize {
        ((y * size + x) * 4) as usize
    }

    /// Pixels at or above the XFixes shape threshold.
    fn shaped(rgba: &[u8]) -> usize {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] >= SHAPE_ALPHA_MIN)
            .count()
    }

    #[test]
    fn busy_replaces_icon_and_shape_covers_orbit() {
        let mut paint = face(40, [0, 0, 0, 0], [0xdc, 0x9d, 0x2e, 0xff], 1.5, 8.0);
        paint.face.icon_glyph = egui_phosphor::regular::PLAY.chars().next().unwrap();
        paint.face.icon = [0xf5, 0xe6, 0xc0, 0xff];
        paint.face.icon_hover = [0xdc, 0x9d, 0x2e, 0xff];
        paint.busy = true;
        let frame = |phase: f32| {
            rasterize_opaque(&ButtonPaint {
                busy_phase: phase,
                ..paint
            })
        };
        let idle = rasterize_opaque(&ButtonPaint {
            busy: false,
            ..paint
        });
        // Cream icon pixels must be gone while busy (gold spinner ink instead).
        let cream = |rgba: &[u8]| {
            rgba.as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[0] > 0xd0 && p[1] > 0xb0 && p[2] > 0x80 && p[3] >= SHAPE_ALPHA_MIN)
                .count()
        };
        assert!(cream(&idle) > 20, "idle should paint the icon");
        assert_eq!(
            cream(&frame(0.0)),
            0,
            "icon must not ghost under the spinner"
        );
        let chrome = rasterize_opaque(&face(40, [0, 0, 0, 0], [0xdc, 0x9d, 0x2e, 0xff], 1.5, 8.0));
        assert!(
            shaped(&frame(0.0)) > shaped(&chrome) + 50,
            "S strokes must draw"
        );
        assert_ne!(frame(0.0), frame(0.5), "spinner ink should move with phase");

        // ShapeBounding is applied once per busy flip; it must cover the ink
        // of every animation frame or strokes clip outside the first frame.
        let union = busy_shape_alpha(&paint);
        for k in 0..16 {
            let frame = frame(k as f32 / 16.0);
            for (u, f) in union
                .as_chunks::<4>()
                .0
                .iter()
                .zip(frame.as_chunks::<4>().0)
            {
                if f[3] >= SHAPE_ALPHA_MIN {
                    assert!(
                        u[3] >= SHAPE_ALPHA_MIN,
                        "frame {k} ink clipped by the busy bounding union"
                    );
                }
            }
        }
    }

    #[test]
    fn argb_bg_alpha_composites_and_corners_stay_clear() {
        let paint = face(40, [0x80, 0x40, 0x20, 128], [0, 0, 0, 0], 0.0, 8.0);
        let rgba = rasterize_argb(&paint);
        let center = px(40, 20, 20);
        // Premultiplied at ~50%: alpha carries through, RGB is scaled.
        assert_eq!(rgba[center + 3], 128);
        assert_eq!(rgba[center], 64);
        // Fully outside the rounded edge stays transparent.
        assert_eq!(rgba[3], 0);
        // The AA fringe produces partial alpha between 0 and the fill alpha.
        let fringe = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 0 && p[3] < 128)
            .count();
        assert!(fringe > 0, "rounded edge should anti-alias");
    }

    #[test]
    fn argb_border_ring_paints_over_translucent_bg() {
        let paint = face(
            40,
            [0x10, 0x10, 0x10, 128],
            [0xdc, 0x9d, 0x2e, 255],
            3.0,
            6.0,
        );
        let rgba = rasterize_argb(&paint);
        // Deep inside the border band: opaque gold.
        let band = px(40, 20, 1);
        assert_eq!(rgba[band + 3], 255);
        assert_eq!(rgba[band], 0xdc);
        // Interior keeps the translucent bg.
        let center = px(40, 20, 20);
        assert_eq!(rgba[center + 3], 128);
    }

    #[test]
    fn brand_logo_paints_on_clear_face() {
        let mut paint = face(40, [0, 0, 0, 0], [0, 0, 0, 0], 0.0, 20.0);
        paint.face.brand = true;
        paint.face.icon = [0xff, 0xff, 0xff, 220];
        let rgba = rasterize_argb(&paint);
        let ink = rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 8).count();
        assert!(ink > 40, "logo should leave opaque ink on a clear face");
        // Corners of the square face stay clear (logo is inset, shield is not a square).
        assert_eq!(rgba[3], 0);
        assert_eq!(rgba[px(40, 39, 0) + 3], 0);
    }

    /// A 24-bit window cannot blend: a translucent `bg` paints opaque, and the
    /// anti-aliased edge is unpremultiplied so it keeps the fill colour
    /// instead of darkening toward black.
    #[test]
    fn opaque_face_fills_solid_and_keeps_edge_colour() {
        let bg = [0x80, 0x40, 0x20, 128];
        let rgba = rasterize_opaque(&face(40, bg, [0, 0, 0, 0], 0.0, 8.0));
        let center = px(40, 20, 20);
        assert_eq!(rgba[center..center + 4], [0x80, 0x40, 0x20, 255]);
        assert_eq!(rgba[3], 0, "corner outside the edge stays clear");
        let fringe: Vec<_> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| (64..255).contains(&p[3]))
            .collect();
        assert!(!fringe.is_empty(), "rounded edge should anti-alias");
        for p in fringe {
            for c in 0..3 {
                assert!(
                    (p[c] as i32 - bg[c] as i32).abs() <= 3,
                    "edge pixel {p:?} darkened from {bg:?}"
                );
            }
        }
    }

    /// A clear `bg` keeps its alpha through `rasterize_opaque`, so this covers
    /// the ARGB face and the 24-bit Bounding at once.
    #[test]
    fn transparent_bg_leaves_interior_clear_and_shapes_chrome() {
        let paint = face(32, [0, 0, 0, 0], [0xdc, 0x9d, 0x2e, 0xff], 2.0, 8.0);
        let rgba = rasterize_opaque(&paint);
        assert_eq!(rgba[px(32, 16, 16) + 3], 0, "center must stay clear");
        assert!(rgba[px(32, 16, 0) + 3] > 0, "border ring must paint");
        let rects = shape_rects_from_alpha(&rgba, 32, 32);
        assert!(!rects.is_empty(), "border ring must produce a shape");
        let ink = shaped(&rgba);
        assert!(ink > 20 && ink < 32 * 32 / 2, "ink={ink}");
    }
}
