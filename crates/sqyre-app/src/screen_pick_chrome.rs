//! Loupe / bar metrics for Android screen pick.
//!
//! Lives outside `screen_pick` so token tests compile on desktop CI (the pick
//! UI itself is `cfg(android)`). Shared stroke/corner atoms live in
//! [`crate::overlay_chrome`].

/// Loupe edge length (tool policy — not a spacing-scale step).
pub const LOUPE_SIDE: f32 = 128.0;
/// Magnification inside the loupe (tool policy).
pub const LOUPE_ZOOM: f32 = 4.0;
/// Crosshair / loupe-flip radius (`8.0` + `2.0`).
pub const RING_RADIUS: f32 = 8.0 + 2.0;
/// Loupe frame corner radius.
pub const LOUPE_CORNER: f32 = 4.0;
/// Loupe accent stroke width (thicker than overlay hairline — glass frame).
pub const LOUPE_STROKE: f32 = 2.0;
/// Underlay outline weight outside the accent hairline.
pub const OUTLINE_UNDERLAY: f32 = 2.0 + crate::overlay_chrome::HAIRLINE;

#[cfg(test)]
mod tests {
    #[test]
    fn loupe_chrome_uses_shared_tokens() {
        assert_eq!(super::RING_RADIUS, 8.0 + 2.0);
        assert_eq!(super::LOUPE_CORNER, 4.0);
        assert_eq!(super::LOUPE_STROKE, 2.0);
        assert_eq!(
            super::OUTLINE_UNDERLAY,
            2.0 + crate::overlay_chrome::HAIRLINE
        );
        // Tool policy — intentionally off the 2/4/8/12 spacing ladder.
        assert_eq!(super::LOUPE_SIDE, 128.0);
        assert_eq!(super::LOUPE_ZOOM, 4.0);
        // Bar chrome uses the shared overlay panel corner / hairline.
        assert_eq!(crate::overlay_chrome::PANEL_CORNER, 6.0 as u8);
        assert_eq!(crate::overlay_chrome::HAIRLINE, 1.0);
    }
}
