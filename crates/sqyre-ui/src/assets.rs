//! Embedded brand art (app shield, S-stroke steppers) and SVG→RGBA rasterization.

/// Sqyre app icon (shield + S). Packaging rasterizes this file to `sqyre.png` / `sqyre.ico`.
pub const APP_ICON_SVG: &[u8] = include_bytes!("../assets/sqyre.svg");

/// Rasterize [`APP_ICON_SVG`] to unpremultiplied RGBA at `size`×`size`.
pub fn app_icon_rgba(size: u32) -> Option<(Vec<u8>, u32, u32)> {
    svg_rgba(APP_ICON_SVG, size)
}

/// Upper stroke of the brand "S" — increment glyph on numeric entry steppers.
pub(crate) const STEPPER_UP_SVG: &[u8] = include_bytes!("../assets/sqyre-stepper-up.svg");

/// Lower stroke of the brand "S" — decrement glyph on numeric entry steppers.
pub(crate) const STEPPER_DOWN_SVG: &[u8] = include_bytes!("../assets/sqyre-stepper-down.svg");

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

/// tiny-skia stores premultiplied RGBA; OS tray / egui IconData expect straight alpha.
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

/// Decoded raster brand logo (`assets/sqyre.png`, RGBA8), loaded once;
/// `(0, 0, [])` if the embedded PNG fails to decode.
pub fn brand_logo_rgba() -> &'static (u32, u32, Vec<u8>) {
    static LOGO: std::sync::OnceLock<(u32, u32, Vec<u8>)> = std::sync::OnceLock::new();
    LOGO.get_or_init(|| {
        let bytes = include_bytes!("../assets/sqyre.png");
        match image::load_from_memory(bytes) {
            Ok(img) => {
                let rgba = img.into_rgba8();
                (rgba.width(), rgba.height(), rgba.into_raw())
            }
            Err(_) => (0, 0, Vec::new()),
        }
    })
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
    fn stepper_svgs_rasterize() {
        for svg in [STEPPER_UP_SVG, STEPPER_DOWN_SVG] {
            let (rgba, w, h) = svg_rgba(svg, 32).expect("rasterize");
            assert_eq!((w, h), (32, 32));
            assert!(rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
        }
    }
}
