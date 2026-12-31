//! [`Rgb`] and [`ColorSource`], the colour field types.

use crate::text_serde::text_serde;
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
        let digits = text.trim().trim_start_matches('#');
        // Also keeps the slices below between characters.
        if !digits.is_ascii() {
            return None;
        }
        let digits = if digits.len() == 8 {
            &digits[2..]
        } else {
            digits
        };
        let channel = |at: usize| u8::from_str_radix(&digits[at * 2..at * 2 + 2], 16).ok();
        let short = |at: usize| u8::from_str_radix(&digits[at..at + 1].repeat(2), 16).ok();
        match digits.len() {
            3 => Some(Self::new(short(0)?, short(1)?, short(2)?)),
            6 => Some(Self::new(channel(0)?, channel(1)?, channel(2)?)),
            _ => None,
        }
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

text_serde!(ColorSource, to_wire, |text| Self::parse(&text));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_read_in_each_spelling() {
        let blue = Some(Rgb::new(0x11, 0x22, 0x33));
        assert_eq!(Rgb::parse("#ff112233"), blue);
        assert_eq!(Rgb::parse("112233"), blue);
        assert_eq!(Rgb::parse(" #123 "), blue);
        assert_eq!(Rgb::parse("AABBCC"), Some(Rgb::new(0xaa, 0xbb, 0xcc)));
        for not in [
            "not-hex",
            "",
            "#12",
            "\u{e9}1",
            "a\u{e9}aaaaa",
            "\u{e9}\u{e9}\u{e9}",
        ] {
            assert_eq!(Rgb::parse(not), None, "{not:?}");
        }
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
}
