//! Hex color parsing shared by vision (find-pixel), persist (settings), and
//! UI chrome; [`Rgb`] and [`ColorSource`], the colour field types.

use crate::varref;
use crate::{kind, EntityName};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// An opaque colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const WHITE: Self = Self::new(0xff, 0xff, 0xff);

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// `#RGB`, `#RRGGBB` or `#AARRGGBB`, with or without `#`, any case.
    pub fn parse(text: &str) -> Option<Self> {
        let [r, g, b, _] = parse_hex_color(text)?;
        Some(Self::new(r, g, b))
    }

    /// The wire text: `rrggbb`, lowercase, without `#` (YAML would read
    /// ` #…` as a comment).
    pub fn to_wire(self) -> String {
        format!("{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.to_wire())
    }
}

/// Written as its wire text; reading anything but a colour fails.
impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_wire())
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text)
            .ok_or_else(|| serde::de::Error::custom(format!("\"{text}\" is not a colour")))
    }
}

/// A colour field: a literal colour or one whole `{variable}` whose value
/// is a colour when the macro runs. Reading cannot fail: other text is
/// kept as written in [`ColorSource::Malformed`] for validate to report.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ColorSource {
    /// Emptied by the user.
    #[default]
    Unset,
    Rgb(Rgb),
    Var(EntityName<kind::Variable>),
    Malformed(String),
}

impl ColorSource {
    pub fn parse(text: &str) -> Self {
        if text.trim().is_empty() {
            return Self::Unset;
        }
        if let Some(name) = varref::whole(text) {
            return Self::Var(EntityName::<kind::Variable>::new(name));
        }
        Rgb::parse(text).map_or_else(|| Self::Malformed(text.to_string()), Self::Rgb)
    }

    pub fn is_unset(&self) -> bool {
        matches!(self, Self::Unset)
    }

    /// The wire text; empty when unset.
    pub fn to_wire(&self) -> String {
        match self {
            Self::Unset => String::new(),
            Self::Rgb(rgb) => rgb.to_wire(),
            Self::Var(name) => format!("{{{}}}", name.as_str()),
            Self::Malformed(text) => text.clone(),
        }
    }
}

impl From<Rgb> for ColorSource {
    fn from(rgb: Rgb) -> Self {
        Self::Rgb(rgb)
    }
}

impl Serialize for ColorSource {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_wire())
    }
}

impl<'de> Deserialize<'de> for ColorSource {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::parse(&String::deserialize(deserializer)?))
    }
}

/// Format RGBA as `#rrggbb` (alpha ignored).
pub fn format_hex_color(rgba: [u8; 4]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgba[0], rgba[1], rgba[2])
}

/// Strip `#` and leading AA when 8 hex digits; return lowercase RGB body.
///
/// Does not validate length — callers that need a real color should use
/// [`parse_hex_color`].
pub fn normalize_hex_rgb(hex: &str) -> String {
    let mut h = hex.trim().trim_start_matches('#').to_ascii_lowercase();
    if h.len() == 8 {
        h = h[2..].to_string();
    }
    h
}

/// Parse `#RGB`, `#RRGGBB`, or `#AARRGGBB` into RGBA (alpha forced to 255).
pub fn parse_hex_color(hex: &str) -> Option<[u8; 4]> {
    let h = normalize_hex_rgb(hex);
    if h.len() == 3 {
        let r = u8::from_str_radix(&h[0..1].repeat(2), 16).ok()?;
        let g = u8::from_str_radix(&h[1..2].repeat(2), 16).ok()?;
        let b = u8::from_str_radix(&h[2..3].repeat(2), 16).ok()?;
        return Some([r, g, b, 255]);
    }
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some([r, g, b, 255])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hex_strips_alpha_and_short_form() {
        assert_eq!(parse_hex_color("#ff112233"), Some([0x11, 0x22, 0x33, 255]));
        assert_eq!(parse_hex_color("aabbcc"), Some([0xaa, 0xbb, 0xcc, 255]));
        assert_eq!(parse_hex_color("#abc"), Some([0xaa, 0xbb, 0xcc, 255]));
        assert_eq!(parse_hex_color("not-hex"), None);
    }

    #[test]
    fn a_colour_is_a_literal_or_one_variable() {
        let white = ColorSource::Rgb(Rgb::WHITE);
        for text in ["ffffff", "#FFF", "#FFFFFF", "#00ffffff"] {
            assert_eq!(ColorSource::parse(text), white, "{text}");
        }
        assert_eq!(white.to_wire(), "ffffff");
        assert_eq!(Rgb::new(0, 0xab, 1).to_string(), "#00ab01");
        assert_eq!(
            ColorSource::parse("{Shade}"),
            ColorSource::Var(EntityName::<kind::Variable>::new("Shade"))
        );
        assert_eq!(ColorSource::parse("{Shade}").to_wire(), "{Shade}");
        assert_eq!(ColorSource::parse(""), ColorSource::Unset);
        assert!(ColorSource::default().is_unset());
        assert_eq!(ColorSource::from(Rgb::WHITE), white);
        for text in ["red", "#{Shade}", "ff{Shade}"] {
            assert_eq!(
                ColorSource::parse(text),
                ColorSource::Malformed(text.into())
            );
            assert_eq!(ColorSource::parse(text).to_wire(), text);
        }
    }

    #[test]
    fn colour_wire_round_trip() {
        for (text, back) in [
            ("'#FFF'", "ffffff"),
            ("00ff00", "00ff00"),
            ("''", "''"),
            ("'{c}'", "'{c}'"),
        ] {
            let c: ColorSource = serde_yaml::from_str(text).unwrap();
            assert_eq!(serde_yaml::to_string(&c).unwrap().trim(), back, "{text}");
        }
    }

    #[test]
    fn format_roundtrips_rgb() {
        assert_eq!(format_hex_color([0xab, 0xcd, 0xef, 255]), "#abcdef");
    }
}
