//! Loupe / bar metrics for Android screen pick.
//!
//! Lives outside `screen_pick` so token tests compile on desktop CI (the pick
//! UI itself is `cfg(android)`). Corner and stroke weights come from the
//! `sqyre_ui::theme` radius / stroke scales.

use sqyre_ui::theme::{RADIUS_SM, STROKE_FOCUS, STROKE_HAIRLINE};

/// Loupe edge length (tool policy — not a spacing-scale step).
pub const LOUPE_SIDE: f32 = 128.0;
/// Magnification inside the loupe (tool policy).
pub const LOUPE_ZOOM: f32 = 4.0;
/// Crosshair / loupe-flip radius (`8.0` + `2.0`).
pub const RING_RADIUS: f32 = 8.0 + 2.0;
/// Loupe frame corner radius (`radius-sm`).
pub const LOUPE_CORNER: f32 = RADIUS_SM as f32;
/// Loupe accent stroke width (`stroke-focus`: glass frame).
pub const LOUPE_STROKE: f32 = STROKE_FOCUS;
/// Underlay outline weight outside the accent hairline.
pub const OUTLINE_UNDERLAY: f32 = 2.0 + STROKE_HAIRLINE;

#[cfg(test)]
mod tests {
    #[test]
    fn loupe_chrome_uses_theme_scales() {
        assert_eq!(super::RING_RADIUS, 8.0 + 2.0);
        assert_eq!(super::LOUPE_CORNER, 4.0);
        assert_eq!(super::LOUPE_STROKE, 2.0);
        assert_eq!(super::OUTLINE_UNDERLAY, 3.0);
        // Tool policy — intentionally off the 2/4/8/12 spacing ladder.
        assert_eq!(super::LOUPE_SIDE, 128.0);
        assert_eq!(super::LOUPE_ZOOM, 4.0);
    }
}
