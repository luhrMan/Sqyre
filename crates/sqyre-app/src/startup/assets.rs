//! App identity and native window icon.

use sqyre_ui::assets::app_icon_rgba;

/// Freedesktop application id; must match `com.sqyre.app.desktop` for GNOME/Wayland icons.
pub const APP_ID: &str = "com.sqyre.app";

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
    fn app_icon_loads() {
        let icon = app_icon();
        assert!(icon.width > 0 && icon.height > 0);
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    }
}
