//! Embedded app icon.

/// Freedesktop application id; must match `com.sqyre.app.desktop` for GNOME/Wayland icons.
pub const APP_ID: &str = "com.sqyre.app";

/// Sqyre app icon SVG (crate-local `assets/icons/`).
pub const APP_ICON_SVG: &[u8] = include_bytes!("../assets/icons/sqyre.svg");

/// Rasterize the brand SVG to unpremultiplied RGBA at `size`×`size`.
pub fn app_icon_rgba(size: u32) -> Option<(Vec<u8>, u32, u32)> {
    sqyre_ui::assets::svg_rgba(APP_ICON_SVG, size)
}

/// Native window / taskbar icon from the brand SVG.
pub fn app_icon() -> egui::IconData {
    match app_icon_rgba(256) {
        Some((rgba, width, height)) => egui::IconData {
            rgba,
            width,
            height,
        },
        None => egui::IconData::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_icon_svg_embedded() {
        assert!(!APP_ICON_SVG.is_empty());
        assert!(std::str::from_utf8(APP_ICON_SVG).unwrap().contains("<svg"));
    }

    #[test]
    fn app_icon_rasterizes() {
        let (rgba, w, h) = app_icon_rgba(64).expect("rasterize");
        assert_eq!((w, h), (64, 64));
        assert_eq!(rgba.len(), 64 * 64 * 4);
        // Brand yellow / dark fills should produce some opaque pixels.
        assert!(rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
    }

    #[test]
    fn app_icon_loads() {
        let icon = app_icon();
        assert!(icon.width > 0 && icon.height > 0);
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    }
}
