//! One colour value, owned by the theme and named by no egui type.

/// A colour at a chosen wash alpha: the tint ramp derived from one
/// base colour (today's accent wash/tint/hover family).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tint(Color);

impl Tint {
    pub const fn new(color: Color) -> Self {
        Self(color)
    }

    pub const fn color(self) -> Color {
        self.0
    }

    /// The base colour at unmultiplied alpha `alpha`.
    pub const fn at(self, alpha: u8) -> Color {
        self.0.with_alpha(alpha)
    }
}

/// Text on fills brighter than Rec.601 luminance 140.
pub const TEXT_ON_LIGHT: Color = Color::gray(30);
/// Hovered text, headings, text on dark fills.
pub const TEXT_STRONG: Color = Color::gray(240);

/// An unmultiplied RGBA colour. Only the theme constructs one from raw
/// channels; callers read channels and derive alphas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Color {
    r: u8,
    g: u8,
    b: u8,
    a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn gray(v: u8) -> Self {
        Self {
            r: v,
            g: v,
            b: v,
            a: 255,
        }
    }

    pub const fn r(&self) -> u8 {
        self.r
    }

    pub const fn g(&self) -> u8 {
        self.g
    }

    pub const fn b(&self) -> u8 {
        self.b
    }

    pub const fn a(&self) -> u8 {
        self.a
    }

    /// `[r, g, b, a]`, unmultiplied.
    pub const fn to_rgba(&self) -> [u8; 4] {
        [self.r, self.g, self.b, self.a]
    }

    /// This colour at unmultiplied alpha `a`, whatever its own alpha was.
    pub const fn with_alpha(&self, a: u8) -> Self {
        Self { a, ..*self }
    }

    /// This hue with its strongest channel at `peak`.
    pub(crate) fn at_peak(&self, peak: u8) -> Self {
        let top = self.r.max(self.g).max(self.b).max(1) as f32;
        let scale = |v: u8| (v as f32 * peak as f32 / top).round() as u8;
        Self {
            r: scale(self.r),
            g: scale(self.g),
            b: scale(self.b),
            a: self.a,
        }
    }

    /// The line colour of a tree guide in this hue (`lists.md`): a
    /// fill dark enough to hold text is too dim for a thin line.
    pub fn guide(&self) -> Self {
        self.at_peak(190)
    }

    /// [`Self::guide`] for the guide the selected row hangs from.
    pub fn guide_selected(&self) -> Self {
        self.at_peak(255)
    }

    /// This hue as a fill behind [`TEXT_STRONG`]: no brighter than lets
    /// the text read (4.5 to 1).
    pub fn text_fill(&self) -> Self {
        let top = self.r.max(self.g).max(self.b);
        (0..=top)
            .rev()
            .map(|peak| self.at_peak(peak))
            .find(|fill| fill.contrast_ratio(&TEXT_STRONG) >= 4.5)
            .unwrap_or(*self)
    }

    /// Relative luminance (WCAG), alpha ignored.
    pub fn luminance(&self) -> f32 {
        fn linear(v: u8) -> f32 {
            let s = v as f32 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    /// WCAG contrast ratio against `other`, in `[1, 21]`.
    pub fn contrast_ratio(&self, other: &Self) -> f32 {
        let (hi, lo) = if self.luminance() >= other.luminance() {
            (self.luminance(), other.luminance())
        } else {
            (other.luminance(), self.luminance())
        };
        (hi + 0.05) / (lo + 0.05)
    }

    /// Foreground that reads on this colour as a fill (Rec.601 luminance).
    pub fn readable_on(&self) -> Self {
        let lum = 0.299 * self.r as f32 + 0.587 * self.g as f32 + 0.114 * self.b as f32;
        if lum > 140.0 {
            TEXT_ON_LIGHT
        } else {
            TEXT_STRONG
        }
    }

    /// The outline of what lies on this colour as a fill, in a colour that
    /// may be close to it: [`Self::readable_on`], softened.
    pub fn outline_on(&self) -> Self {
        self.readable_on().with_alpha(0xB3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_alpha_keeps_channels() {
        let c = Color::rgba(200, 100, 50, 128).with_alpha(64);
        assert_eq!(c.to_rgba(), [200, 100, 50, 64]);
    }

    #[test]
    fn contrast_ratio_is_symmetric_and_bounded() {
        let black = Color::rgb(0, 0, 0);
        let white = Color::rgb(255, 255, 255);
        assert!((black.contrast_ratio(&white) - 21.0).abs() < 0.5);
        assert_eq!(black.contrast_ratio(&black), 1.0);
    }

    #[test]
    fn readable_on_switches_at_luminance_140() {
        assert_eq!(Color::gray(200).readable_on(), TEXT_ON_LIGHT);
        assert_eq!(Color::gray(20).readable_on(), TEXT_STRONG);
    }
}
