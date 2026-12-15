#![forbid(unsafe_code)]

//! Sqyre look as data (I16): the palette, scales and text roles every
//! pixel size and colour comes from. This crate names no egui type;
//! `sqyre-next-ui` builds the one `egui::Style` and font definitions
//! from a [`Theme`].

/// Brand-"S" spinner geometry, owned here as data (Decision 7).
pub mod brand_s;
mod color;
mod overlay;
mod palette;
mod scale;
mod text;

pub use color::{Color, Tint, TEXT_ON_LIGHT, TEXT_STRONG};
pub use overlay::OverlayMetrics;
pub use palette::{ActionPastels, ChipColors, OverlayChrome, Palette, BRAND_CREAM, BRAND_GOLD};
pub use scale::{Line, Radius, Size, Space};
pub use text::{GlyphFont, TextRole, PHOSPHOR_FAMILY, PHOSPHOR_FILL_FAMILY};

/// The default UI font size in points (today's persisted default).
pub const DEFAULT_FONT_SIZE: f32 = 12.0;

/// One whole look: a palette plus the base font sizes text roles
/// derive from. Built only here; settings will construct one from the
/// persisted appearance preferences.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    palette: Palette,
    base_size: f32,
    mono_size: f32,
}

impl Theme {
    /// The brand look: gold accent at the default sizes.
    pub fn brand() -> Self {
        Self::new(Palette::brand(), DEFAULT_FONT_SIZE, 0.0)
    }

    /// A look for `palette` at the given base sizes. A `mono_size` of 0
    /// (unset) or below 8 falls back the way today's appearance code
    /// does: unset means the base size, set means at least 8.
    pub fn new(palette: Palette, base_size: f32, mono_size: f32) -> Self {
        let mono_size = if mono_size > 0.0 {
            mono_size.max(8.0)
        } else {
            base_size
        };
        Self {
            palette,
            base_size,
            mono_size,
        }
    }

    /// The brand look with a different accent.
    pub fn with_accent(accent: Color) -> Self {
        Self::new(Palette::new(accent), DEFAULT_FONT_SIZE, 0.0)
    }

    pub const fn palette(&self) -> &Palette {
        &self.palette
    }

    /// Point size of a text role in this look.
    pub fn text_size(&self, role: TextRole) -> f32 {
        role.size(self.base_size, self.mono_size)
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::brand()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_size_falls_back_to_base_when_unset() {
        let t = Theme::new(Palette::brand(), 14.0, 0.0);
        assert_eq!(t.text_size(TextRole::Monospace), 14.0);
        let t = Theme::new(Palette::brand(), 14.0, 5.0);
        assert_eq!(t.text_size(TextRole::Monospace), 8.0);
    }
}
