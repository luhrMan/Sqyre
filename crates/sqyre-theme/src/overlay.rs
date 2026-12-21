//! Pixel sizes the native overlay hosts paint with: tooltip padding
//! and type, menu row geometry, chip strokes. These belong to the
//! overlay's own rasterizer, not the egui spacing scales, so they are
//! one named metrics value here instead of literals at paint sites.
//! Values are the inventory of the old rasterizer's constants
//! (`raster.rs` at the copy commit).

/// Overlay popup sizes, in logical pixels (scaled by the rasterizer).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayMetrics {
    /// Tooltip horizontal padding.
    pub tip_pad_x: f32,
    /// Tooltip vertical padding.
    pub tip_pad_y: f32,
    /// Widest tooltip text line before wrapping.
    pub tip_max_text_w: f32,
    /// Tooltip and menu text size.
    pub tip_font_px: f32,
    /// Tooltip supersampling factor (rasterized at this multiple, then
    /// downsampled).
    pub tip_ssaa: u32,
    /// Tooltip and menu panel corner radius.
    pub corner_px: f32,
    /// Tooltip panel border width.
    pub tip_border_w: f32,
    /// Menu row height.
    pub menu_row_h: f32,
    /// Menu horizontal padding (panel margins included).
    pub menu_pad_x: f32,
    /// Menu vertical padding.
    pub menu_pad_y: f32,
    /// Menu title band height.
    pub menu_title_h: f32,
    /// Widest menu panel.
    pub menu_max_w: f32,
    /// Narrowest menu panel.
    pub menu_min_w: f32,
    /// Gap between the last row and the Cancel row.
    pub menu_gap: f32,
    /// Extra height under the Cancel row.
    pub menu_bottom_extra: f32,
    /// Row chip corner radius.
    pub chip_radius: f32,
    /// Chip border width at rest.
    pub chip_border_w_idle: f32,
    /// Chip border width hovered or pressed.
    pub chip_border_w_active: f32,
    /// Row chip inset from the panel edge (each side).
    pub menu_row_inset: i32,
    /// Extra space under the menu title text.
    pub menu_title_dy: f32,
}

impl OverlayMetrics {
    /// The inventoried overlay popup sizes.
    pub const fn brand() -> Self {
        Self {
            tip_pad_x: 11.0,
            tip_pad_y: 7.0,
            tip_max_text_w: 280.0,
            tip_font_px: 13.0,
            tip_ssaa: 2,
            corner_px: 7.0,
            tip_border_w: 1.0,
            menu_row_h: 18.0,
            menu_pad_x: 12.0,
            menu_pad_y: 8.0,
            menu_title_h: 22.0,
            menu_max_w: 360.0,
            menu_min_w: 180.0,
            menu_gap: 6.0,
            menu_bottom_extra: 4.0,
            chip_radius: 5.0,
            chip_border_w_idle: 1.2,
            chip_border_w_active: 2.0,
            menu_row_inset: 6,
            menu_title_dy: 2.0,
        }
    }
}

impl Default for OverlayMetrics {
    fn default() -> Self {
        Self::brand()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brand_metrics_are_the_inventoried_ones() {
        let m = OverlayMetrics::brand();
        assert_eq!(m.tip_font_px, 13.0);
        assert_eq!(m.menu_row_h, 18.0);
        assert_eq!(m.menu_max_w, 360.0);
        assert_eq!(m.tip_ssaa, 2);
        assert_eq!(OverlayMetrics::default(), m);
    }
}
