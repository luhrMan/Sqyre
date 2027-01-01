//! Text roles and glyph-font choices, as data for the ui crate to build
//! egui text styles from (today's `theme/fonts.rs` ratios).

/// Font family name of the Phosphor (regular) glyphs.
pub const PHOSPHOR_FAMILY: &str = "phosphor";
/// Font family name of the Phosphor fill glyphs (same codepoints).
pub const PHOSPHOR_FILL_FAMILY: &str = "phosphor-fill";

/// Which Phosphor variant a glyph paints in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphFont {
    Regular,
    Fill,
}

impl GlyphFont {
    pub const fn family(self) -> &'static str {
        match self {
            Self::Regular => PHOSPHOR_FAMILY,
            Self::Fill => PHOSPHOR_FILL_FAMILY,
        }
    }
}

/// One text style role. Sizes derive from the base size the theme was
/// built with (today's persisted UI font size, 12 by default).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRole {
    /// The count in a bubble on a button.
    Tiny,
    Small,
    Body,
    Button,
    /// Also sizes the window title bar, so the multiplier stays modest.
    Heading,
    Monospace,
}

impl TextRole {
    /// Point size for this role at base size `base`; `mono_base` sizes
    /// `Monospace` (the theme falls back to `base` when unset).
    pub fn size(self, base: f32, mono_base: f32) -> f32 {
        match self {
            Self::Tiny => (base * 0.65).round(),
            Self::Small => (base * 0.85).round(),
            Self::Body | Self::Button => base,
            Self::Heading => (base * 1.15).round(),
            Self::Monospace => mono_base,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_sizes_follow_todays_ratios() {
        assert_eq!(TextRole::Tiny.size(12.0, 12.0), 8.0);
        assert_eq!(TextRole::Small.size(12.0, 12.0), 10.0);
        assert_eq!(TextRole::Body.size(12.0, 12.0), 12.0);
        assert_eq!(TextRole::Button.size(12.0, 12.0), 12.0);
        assert_eq!(TextRole::Heading.size(12.0, 12.0), 14.0);
        assert_eq!(TextRole::Monospace.size(12.0, 9.0), 9.0);
    }
}
