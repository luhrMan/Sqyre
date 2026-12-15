//! The embedded brand shield SVG, rasterized for button faces.
//!
//! Copied from `sqyre-ui`'s `assets.rs` at `f40e66e1`, trimmed to the
//! shield raster the native faces paint; the stepper SVGs and the PNG
//! logo stay with the old tree until the switch-over.

/// Sqyre app icon (shield + S).
pub(crate) const APP_ICON_SVG: &[u8] = include_bytes!("../assets/sqyre.svg");

/// Rasterize [`APP_ICON_SVG`] to unpremultiplied RGBA at `size`×`size`.
pub(crate) fn app_icon_rgba(size: u32) -> Option<(Vec<u8>, u32, u32)> {
    svg_rgba(APP_ICON_SVG, size)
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

/// tiny-skia stores premultiplied RGBA; native faces expect straight alpha.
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
}
