//! Loupe / bar metrics for Android screen pick.
//!
//! Lives outside `screen_pick` so token tests compile on desktop CI (the pick
//! UI itself is `cfg(android)`). Shared stroke/corner atoms live in
//! [`crate::overlay_chrome`].

/// Loupe edge length (tool policy — not a spacing-scale step).
pub const LOUPE_SIDE: f32 = 128.0;
/// Magnification inside the loupe (tool policy).
pub const LOUPE_ZOOM: f32 = 4.0;
/// Crosshair / loupe-flip radius (`SPACE_8` + `SPACE_2`).
pub const RING_RADIUS: f32 = crate::theme::SPACE_8 + crate::theme::SPACE_2;
/// Loupe frame corner radius.
pub const LOUPE_CORNER: f32 = crate::theme::SPACE_4;
/// Loupe accent stroke width (thicker than overlay hairline — glass frame).
pub const LOUPE_STROKE: f32 = crate::theme::SPACE_2;
/// Underlay outline weight outside the accent hairline.
pub const OUTLINE_UNDERLAY: f32 = crate::theme::SPACE_2 + crate::overlay_chrome::HAIRLINE;

#[cfg(test)]
mod tests {
    #[test]
    fn loupe_chrome_uses_shared_tokens() {
        assert_eq!(
            super::RING_RADIUS,
            crate::theme::SPACE_8 + crate::theme::SPACE_2
        );
        assert_eq!(super::LOUPE_CORNER, crate::theme::SPACE_4);
        assert_eq!(super::LOUPE_STROKE, crate::theme::SPACE_2);
        assert_eq!(
            super::OUTLINE_UNDERLAY,
            crate::theme::SPACE_2 + crate::overlay_chrome::HAIRLINE
        );
        // Tool policy — intentionally off the 2/4/8/12 spacing ladder.
        assert_eq!(super::LOUPE_SIDE, 128.0);
        assert_eq!(super::LOUPE_ZOOM, 4.0);
        // Bar chrome uses the shared overlay panel corner / hairline.
        assert_eq!(
            crate::overlay_chrome::PANEL_CORNER,
            (crate::theme::SPACE_4 + crate::theme::SPACE_2) as u8
        );
        assert_eq!(crate::overlay_chrome::HAIRLINE, 1.0);
    }
}
