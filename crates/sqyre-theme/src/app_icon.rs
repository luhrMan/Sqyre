//! The app icon (the brand shield), rasterized for the window icon, the
//! toolbar's brand button, the overlay's button faces and the tray.

use crate::{Color, BRAND_GOLD};

/// Sqyre app icon (shield + S). The gold fill is the S and the outline.
pub const APP_ICON_SVG: &[u8] = include_bytes!("../assets/sqyre.svg");

/// Rasterize [`APP_ICON_SVG`] to unpremultiplied RGBA at `size`×`size`,
/// with the S and outline in `accent`. The dark shield stays as drawn.
pub fn app_icon_rgba(size: u32, accent: Color) -> Option<(Vec<u8>, u32, u32)> {
    svg_rgba(&app_icon_svg(accent)?, size)
}

/// The shield with the S knocked out (its coverage subtracted), so
/// the trace spinner can paint an animated S back into the hollow
/// while a macro runs.
pub fn brand_shell_rgba(size: u32, accent: Color) -> Option<(Vec<u8>, u32, u32)> {
    let (mut rgba, w, h) = app_icon_rgba(size, accent)?;
    debug_assert_eq!(w, h, "brand shell coverage assumes a square app icon");
    let cov = crate::brand_s::s_shield_coverage(w);
    for (px, &c) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(cov.iter()) {
        px[3] = px[3].saturating_sub(c);
    }
    Some((rgba, w, h))
}

/// [`APP_ICON_SVG`] with its gold fill in `accent`, for the desktop icon.
pub fn app_icon_svg(accent: Color) -> Option<Vec<u8>> {
    let svg = std::str::from_utf8(APP_ICON_SVG).ok()?;
    let gold = css_hex(BRAND_GOLD);
    if !svg.contains(&gold) {
        return None;
    }
    Some(svg.replace(&gold, &css_hex(accent)).into_bytes())
}

/// `#rrggbb` for an SVG fill.
fn css_hex(color: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
}

/// Rasterize an SVG to unpremultiplied RGBA fitted inside `size`×`size`.
fn svg_rgba(svg: &[u8], size: u32) -> Option<(Vec<u8>, u32, u32)> {
    if size == 0 {
        return None;
    }
    let tree = resvg::usvg::Tree::from_data(
        svg,
        &resvg::usvg::Options::default(),
        &resvg::usvg::Resolvers::default(),
    )
    .ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;
    let svg_w = tree.size().width();
    let svg_h = tree.size().height();
    if svg_w <= 0.0 || svg_h <= 0.0 {
        return None;
    }
    let scale = (size as f32 / svg_w).min(size as f32 / svg_h);
    let tx = (size as f32 - svg_w * scale) * 0.5;
    let ty = (size as f32 - svg_h * scale) * 0.5;
    let transform = resvg::tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, tx, ty);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let mut rgba = pixmap.take();
    unpremultiply_rgba(&mut rgba);
    Some((rgba, size, size))
}

/// tiny-skia stores premultiplied RGBA; egui, the native faces and the tray expect straight alpha.
fn unpremultiply_rgba(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            let af = f32::from(a) / 255.0;
            px[0] = ((f32::from(px[0]) / af).round().clamp(0.0, 255.0)) as u8;
            px[1] = ((f32::from(px[1]) / af).round().clamp(0.0, 255.0)) as u8;
            px[2] = ((f32::from(px[2]) / af).round().clamp(0.0, 255.0)) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(rgba: &[u8], side: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * side + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    }

    fn near(a: u8, b: u8) -> bool {
        a.abs_diff(b) <= 2
    }

    #[test]
    fn app_icon_svg_embedded() {
        let svg = std::str::from_utf8(APP_ICON_SVG).unwrap();
        assert!(svg.contains("<svg"));
        assert!(
            svg.contains(&css_hex(BRAND_GOLD)),
            "the S and outline are the brand gold"
        );
    }

    #[test]
    fn app_icon_rasterizes() {
        let (rgba, w, h) = app_icon_rgba(64, BRAND_GOLD).expect("rasterize");
        assert_eq!((w, h), (64, 64));
        assert_eq!(rgba.len(), 64 * 64 * 4);
        assert!(rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
    }

    #[test]
    fn a_zero_size_icon_refuses() {
        assert!(app_icon_rgba(0, BRAND_GOLD).is_none());
    }

    #[test]
    fn brand_shell_knocks_out_the_s() {
        let (full, w, h) = app_icon_rgba(128, BRAND_GOLD).expect("rasterize shield");
        let (shell, sw, sh) = brand_shell_rgba(128, BRAND_GOLD).expect("rasterize shell");
        assert_eq!((sw, sh), (w, h));
        let alpha =
            |px: &[u8]| -> u64 { px.as_chunks::<4>().0.iter().map(|p| u64::from(p[3])).sum() };
        assert!(
            alpha(&full) > alpha(&shell) && alpha(&shell) > 0,
            "the shell keeps the shield but loses the S's ink"
        );
    }

    /// The S and outline take the accent; the dark shield stays.
    #[test]
    fn the_shield_takes_the_accent_and_keeps_its_dark_body() {
        let accent = Color::rgb(40, 90, 230);
        let shield = [Color::rgb(0x1c, 0x1c, 0x1d), Color::rgb(0x2c, 0x2d, 0x31)];
        let (gold, side, _) = app_icon_rgba(128, BRAND_GOLD).expect("gold shield");
        let (blue, blue_side, _) = app_icon_rgba(128, accent).expect("blue shield");
        assert_eq!(blue_side, side);
        let close = |px: [u8; 4], color: Color| {
            px[3] == 255
                && near(px[0], color.r())
                && near(px[1], color.g())
                && near(px[2], color.b())
        };
        let mut gold_ink = 0;
        let mut dark_body = 0;
        for y in 0..side {
            for x in 0..side {
                let g = pixel(&gold, side, x, y);
                let b = pixel(&blue, side, x, y);
                if close(g, BRAND_GOLD) {
                    gold_ink += 1;
                    assert!(close(b, accent), "gold ink at {x},{y} became {b:?}");
                }
                if shield.iter().any(|&color| close(g, color)) {
                    dark_body += 1;
                    assert_eq!(b, g, "the dark shield at {x},{y} stays");
                }
            }
        }
        assert!(
            gold_ink > 40,
            "the gold S and outline are there to recolour"
        );
        assert!(dark_body > 40, "the dark shield body is there to keep");
    }

    /// The desktop SVG takes the accent in place of the brand gold.
    #[test]
    fn the_desktop_icon_svg_takes_the_accent() {
        let accent = Color::rgb(40, 90, 230);
        let gold = std::str::from_utf8(APP_ICON_SVG).unwrap();
        let blue = String::from_utf8(app_icon_svg(accent).expect("recoloured svg")).unwrap();
        assert!(gold.contains(&css_hex(BRAND_GOLD)));
        assert!(blue.contains(&css_hex(accent)));
        assert!(!blue.contains(&css_hex(BRAND_GOLD)));
        assert!(blue.contains("fill:#1c1c1d"), "the dark shield stays");
    }
}
