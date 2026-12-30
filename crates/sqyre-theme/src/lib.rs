#![forbid(unsafe_code)]

//! Sqyre look as data (I16): the palette, scales and text roles every
//! pixel size and colour comes from. This crate names no egui type;
//! `sqyre-ui` builds the one `egui::Style` and font definitions
//! from a [`Theme`].

pub mod app_icon;
mod blink;
/// Brand-"S" spinner geometry, owned here as data (Decision 7).
pub mod brand_s;
mod color;
mod overlay;
mod palette;
mod scale;
mod text;

pub use blink::Blink;
pub use color::{Color, Tint, TEXT_ON_LIGHT, TEXT_STRONG};
pub use overlay::OverlayMetrics;
pub use palette::{ActionPastels, ChipColors, OverlayChrome, Palette, BRAND_CREAM, BRAND_GOLD};
pub use scale::{Density, Line, Marker, Picture, Radius, Size, Space, SURFACE_INSET};
pub use text::{GlyphFont, TextRole, PHOSPHOR_FAMILY, PHOSPHOR_FILL_FAMILY};

/// The default UI font size in points (today's persisted default).
pub const DEFAULT_FONT_SIZE: f32 = 12.0;

/// How the main window itself looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowLook {
    /// A line in the accent colour just inside the window.
    pub border: bool,
    /// The desktop draws the title bar and resize borders.
    pub decorations: bool,
}

impl Default for WindowLook {
    fn default() -> Self {
        Self {
            border: true,
            decorations: true,
        }
    }
}

/// One whole look: a palette plus the base font sizes text roles
/// derive from. Built only here; settings will construct one from the
/// persisted appearance preferences.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    palette: Palette,
    base_size: f32,
    mono_size: f32,
    density: Density,
    mono_ui: bool,
    line_wrap: bool,
    zoom: f32,
    window: WindowLook,
}

impl Theme {
    /// The brand look: gold accent at the default sizes.
    pub fn brand() -> Self {
        Self::new(Palette::brand(), DEFAULT_FONT_SIZE, 0.0, Density::Normal)
    }

    /// A look for `palette` at the given base sizes. A `mono_size` of 0
    /// (unset) or below 8 falls back the way today's appearance code
    /// does: unset means the base size, set means at least 8.
    pub fn new(palette: Palette, base_size: f32, mono_size: f32, density: Density) -> Self {
        let mono_size = if mono_size > 0.0 {
            mono_size.max(8.0)
        } else {
            base_size
        };
        Self {
            palette,
            base_size,
            mono_size,
            density,
            mono_ui: false,
            line_wrap: true,
            zoom: 1.0,
            window: WindowLook::default(),
        }
    }

    /// This look with all of its text in the monospace font, or not.
    #[must_use]
    pub fn with_mono_ui(self, mono_ui: bool) -> Self {
        Self { mono_ui, ..self }
    }

    /// This look with long lines broken to fit their box, or not.
    #[must_use]
    pub fn with_line_wrap(self, line_wrap: bool) -> Self {
        Self { line_wrap, ..self }
    }

    /// This look with everything `zoom` times its size.
    #[must_use]
    pub fn with_zoom(self, zoom: f32) -> Self {
        Self { zoom, ..self }
    }

    /// This look in a window of its own look.
    #[must_use]
    pub fn with_window(self, window: WindowLook) -> Self {
        Self { window, ..self }
    }

    /// The brand look with a different accent.
    pub fn with_accent(accent: Color) -> Self {
        Self::new(
            Palette::new(accent),
            DEFAULT_FONT_SIZE,
            0.0,
            Density::Normal,
        )
    }

    pub const fn palette(&self) -> &Palette {
        &self.palette
    }

    /// Point size of a text role in this look.
    pub fn text_size(&self, role: TextRole) -> f32 {
        role.size(self.base_size, self.mono_size)
    }

    /// Whether all text is in the monospace font.
    pub const fn mono_ui(&self) -> bool {
        self.mono_ui
    }

    /// Whether a multi-line box breaks long lines to fit; if not, it
    /// scrolls sideways.
    pub const fn line_wrap(&self) -> bool {
        self.line_wrap
    }

    /// How many times its size everything is.
    pub const fn zoom(&self) -> f32 {
        self.zoom
    }

    /// How the window itself looks.
    pub const fn window(&self) -> WindowLook {
        self.window
    }

    /// This look's spacing density.
    pub const fn density(&self) -> Density {
        self.density
    }

    /// A space step at this look's density.
    pub const fn space(&self, step: Space) -> f32 {
        step.points(self.density)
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
        let t = Theme::new(Palette::brand(), 14.0, 0.0, Density::Normal);
        assert_eq!(t.text_size(TextRole::Monospace), 14.0);
        let t = Theme::new(Palette::brand(), 14.0, 5.0, Density::Normal);
        assert_eq!(t.text_size(TextRole::Monospace), 8.0);
    }
}
