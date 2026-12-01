//! Shared capture-overlay chrome atoms (recording HUD, screen-pick loupe bar, …).
//!
//! Product shells stay separate; only stroke/corner weights live here so loupe and
//! HUD do not invent parallel 1px / 6px ladders.

/// Hairline accent stroke (pair/dialog chrome uses the same 1px weight).
pub const HAIRLINE: f32 = 1.0;
/// Rounded panel / bar corner (`SPACE_4` + `SPACE_2`).
pub const PANEL_CORNER: u8 = (crate::theme::SPACE_4 + crate::theme::SPACE_2) as u8;

#[cfg(test)]
mod tests {
    #[test]
    fn overlay_chrome_uses_shared_tokens() {
        assert_eq!(super::HAIRLINE, 1.0);
        assert_eq!(
            super::PANEL_CORNER,
            (crate::theme::SPACE_4 + crate::theme::SPACE_2) as u8
        );
    }
}
