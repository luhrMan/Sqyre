//! The embedded brand shield SVG, rasterized for the window icon
//! and the toolbar's brand button.
//!
//! Copied from `sqyre-next-overlay`'s `assets.rs` (itself copied
//! from `sqyre-ui` at `f40e66e1`); the stepper SVGs and the PNG
//! logo stay with the old tree until the switch-over.

/// Sqyre app icon (shield + S).
pub(crate) const APP_ICON_SVG: &[u8] = include_bytes!("../assets/sqyre.svg");

/// Rasterize [`APP_ICON_SVG`] to unpremultiplied RGBA at `size`×`size`.
pub(crate) fn app_icon_rgba(size: u32) -> Option<(Vec<u8>, u32, u32)> {
    svg_rgba(APP_ICON_SVG, size)
}

/// The shield with the S knocked out (its coverage subtracted), so
/// the trace spinner can paint an animated S back into the hollow
/// while a macro runs.
pub(crate) fn brand_shell_rgba(size: u32) -> Option<(Vec<u8>, u32, u32)> {
    let (mut rgba, w, h) = app_icon_rgba(size)?;
    debug_assert_eq!(w, h, "brand shell coverage assumes a square app icon");
    let cov = sqyre_next_theme::brand_s::s_shield_coverage(w);
    for (px, &c) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(cov.iter()) {
        px[3] = px[3].saturating_sub(c);
    }
    Some((rgba, w, h))
}

/// Rasterize an SVG to unpremultiplied RGBA fitted inside `size`×`size`.
pub(crate) fn svg_rgba(svg: &[u8], size: u32) -> Option<(Vec<u8>, u32, u32)> {
    if size == 0 {
        return None;
    }
    let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default()).ok()?;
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

/// tiny-skia stores premultiplied RGBA; native faces and egui expect straight alpha.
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

    #[test]
    fn app_icon_svg_embedded() {
        assert!(std::str::from_utf8(APP_ICON_SVG).unwrap().contains("<svg"));
    }

    #[test]
    fn app_icon_rasterizes() {
        let (rgba, w, h) = app_icon_rgba(64).expect("rasterize");
        assert_eq!((w, h), (64, 64));
        assert_eq!(rgba.len(), 64 * 64 * 4);
        assert!(rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
    }

    #[test]
    fn brand_shell_knocks_out_the_s() {
        let (full, w, h) = app_icon_rgba(128).expect("rasterize shield");
        let (shell, sw, sh) = brand_shell_rgba(128).expect("rasterize shell");
        assert_eq!((sw, sh), (w, h));
        let alpha =
            |px: &[u8]| -> u64 { px.as_chunks::<4>().0.iter().map(|p| u64::from(p[3])).sum() };
        assert!(
            alpha(&full) > alpha(&shell) && alpha(&shell) > 0,
            "the shell keeps the shield but loses the S's ink"
        );
    }
}
