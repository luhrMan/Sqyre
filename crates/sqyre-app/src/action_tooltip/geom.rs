//! Shared tip geometry tokens and width caps (view + edit).

/// Largest fraction of the constrain width a tip may cover.
/// Tips shrink to their content below this cap.
pub(super) const TIP_MAX_WIDTH_FRACTION: f32 = 0.50;

/// Comfortable prose column inside a view tip. Wrap-capable content
/// (descriptions, captions, status text) claims at most this — letting it
/// measure against `tip_max_width` made every tip balloon to half the window.
/// Not a dialog floor (no matching `FLOATER_MIN_*`); named content policy.
pub(super) const TIP_WRAP_W: f32 = 380.0;

/// Short-line / body floor — shared compact floater width (was a parallel 200).
pub(super) fn tip_min_w() -> f32 {
    crate::widgets::FLOATER_MIN_COMPACT[0]
}

/// Leading-icon allowance when measuring tip type/param rows as text.
pub(super) const TIP_ICON_CHROME: f32 = crate::theme::SPACE_12 * 3.0;

/// Offset from pointer to tip origin along the open direction.
pub(super) const TIP_POINTER_ALONG: f32 = crate::theme::SPACE_12 + crate::theme::SPACE_2;
/// Inset when the tip opens to the left of the pointer.
pub(super) const TIP_POINTER_BACK: f32 = crate::theme::SPACE_8;
/// Fallback tip anchor when no pointer is available; min scroll/body slop.
pub(super) const TIP_FALLBACK_ORIGIN: f32 = crate::theme::SPACE_8 * 5.0;

/// Shared width cap for view and edit tips so mode switches don't jump size.
///
/// Half the egui constrain rect (window/viewport), with `FLOATER_MIN_COMPACT`
/// as the floor on narrow windows.
pub(super) fn tip_max_width(screen_w: f32) -> f32 {
    (screen_w * TIP_MAX_WIDTH_FRACTION).max(crate::widgets::FLOATER_MIN_COMPACT[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tip_max_width_scales_with_viewport() {
        let floor = crate::widgets::FLOATER_MIN_COMPACT[0];
        // Narrow viewport: still at least the floater floor.
        assert_eq!(tip_max_width(300.0), floor);
        // Otherwise half the constrain width.
        assert!((tip_max_width(1200.0) - 600.0).abs() < 0.5);
        assert!((tip_max_width(4000.0) - 2000.0).abs() < 0.5);
    }

    #[test]
    fn tip_geometry_uses_shared_tokens() {
        assert_eq!(tip_min_w(), crate::widgets::FLOATER_MIN_COMPACT[0]);
        assert_eq!(
            TIP_POINTER_ALONG,
            crate::theme::SPACE_12 + crate::theme::SPACE_2
        );
        assert_eq!(TIP_POINTER_BACK, crate::theme::SPACE_8);
        assert_eq!(TIP_FALLBACK_ORIGIN, crate::theme::SPACE_8 * 5.0);
        assert_eq!(TIP_ICON_CHROME, crate::theme::SPACE_12 * 3.0);
    }
}
