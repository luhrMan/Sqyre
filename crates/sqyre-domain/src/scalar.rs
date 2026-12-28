//! Scalar values and coordinate refs (serde wire: untagged YAML scalars / strings).

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Operand / count / time value: literal number or string (often `{var}`).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum ScalarValue {
    Int(i64),
    Float(f64),
    String(String),
    Bool(bool),
    #[default]
    Null,
}

impl Serialize for ScalarValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Null => serializer.serialize_none(),
            Self::Bool(b) => serializer.serialize_bool(*b),
            Self::Int(i) => serializer.serialize_i64(*i),
            Self::Float(f) => serializer.serialize_f64(*f),
            Self::String(s) => serializer.serialize_str(s),
        }
    }
}

impl<'de> Deserialize<'de> for ScalarValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let v = serde_yaml::Value::deserialize(deserializer)?;
        Ok(Self::from_yaml_value(&v))
    }
}

/// The whole number nearest `value`: the pixel a decimal coordinate means,
/// in a run as in the editor and on the desktop. `None` when it is no
/// number or none that fits.
pub(crate) fn nearest_whole(value: f64) -> Option<i32> {
    whole(value.round())
}

/// `value` with its decimals cut off, when it is a number that fits.
pub(crate) fn whole(value: f64) -> Option<i32> {
    let value = value.trunc();
    let fits = value >= f64::from(i32::MIN) && value <= f64::from(i32::MAX);
    fits.then_some(value as i32)
}

impl ScalarValue {
    /// Convert from a YAML value (used by persist program codecs).
    pub fn from_yaml_value(v: &serde_yaml::Value) -> Self {
        match v {
            serde_yaml::Value::Null => Self::Null,
            serde_yaml::Value::Bool(b) => Self::Bool(*b),
            serde_yaml::Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    Self::Int(i)
                } else if let Some(u) = n.as_u64() {
                    Self::Int(u as i64)
                } else if let Some(f) = n.as_f64() {
                    if f.fract() == 0.0 && f.abs() <= i64::MAX as f64 {
                        Self::Int(f as i64)
                    } else {
                        Self::Float(f)
                    }
                } else {
                    Self::Null
                }
            }
            serde_yaml::Value::String(s) => Self::String(s.clone()),
            other => Self::String(format!("{other:?}")),
        }
    }

    /// The literal integer this value is, when it is one: an
    /// `Int`, or a `Float` rounded. Text (`{var}`, expressions)
    /// and booleans are not literals.
    pub fn as_literal_i32(&self) -> Option<i32> {
        match self {
            Self::Int(n) => i32::try_from(*n).ok(),
            Self::Float(f) => nearest_whole(*f),
            Self::String(_) | Self::Bool(_) | Self::Null => None,
        }
    }

    pub fn as_display(&self) -> String {
        match self {
            Self::Null => String::new(),
            Self::Bool(b) => b.to_string(),
            Self::Int(i) => i.to_string(),
            Self::Float(f) => f.to_string(),
            Self::String(s) => s.clone(),
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    /// Parse a free-text edit field into a scalar (coords, Set values, etc.).
    ///
    /// Empty → [`Null`]; integer → [`Int`]; float → [`Float`];
    /// `true`/`false` (case-insensitive) → [`Bool`]; otherwise [`String`].
    pub fn parse_edit(text: &str) -> Self {
        let t = text.trim();
        if t.is_empty() {
            return Self::Null;
        }
        if let Ok(i) = t.parse::<i64>() {
            return Self::Int(i);
        }
        if let Ok(f) = t.parse::<f64>() {
            return Self::Float(f);
        }
        if t.eq_ignore_ascii_case("true") {
            return Self::Bool(true);
        }
        if t.eq_ignore_ascii_case("false") {
            return Self::Bool(false);
        }
        Self::String(t.to_string())
    }
}

/// Delimiter between program and entity in coordinate / target refs.
pub const PROGRAM_DELIMITER: &str = "~";

/// Scale-aware "did this float actually change" compare: `f32::EPSILON` is the
/// spacing around 1.0, so an absolute threshold misses real diffs in sub-1.0
/// values (thin border widths, 0–1 ratios) and over-fires on large magnitudes.
pub fn f32_changed(a: f32, b: f32) -> bool {
    (a - b).abs() > f32::EPSILON * a.abs().max(b.abs())
}

/// Seeded `General` program holding well-known Points, Search Areas, and Collections.
pub const GENERAL_PROGRAM: &str = "General";

/// The Quick Access hub's overlay button name in [`GENERAL_PROGRAM`].
/// Buttons are named after macros, so no macro may take it.
pub const QUICK_ACCESS_HUB_NAME: &str = "Quick Access Hub";

/// The icon id that paints the brand shield instead of a glyph (the
/// hub button's locked face).
pub const QUICK_ACCESS_HUB_ICON: &str = "sqyre-brand";

/// Program holding the points and search areas that recordings and screen
/// picks make; closing the app removes the ones nothing names.
pub const TEMPORARY_PROGRAM: &str = "temporary";

/// The icon variant every item starts with: its first image.
pub const ORIGINAL_VARIANT: &str = "Original";

/// `General` point that resolves to detection match coordinates (`{foundX}` / `{foundY}`).
pub const IMAGE_SEARCH_REFERENCE: &str = "Image Search Reference";

/// `General` point that resolves to the ForEachCell center (`{CellX}` / `{CellY}`).
pub const CELL_COORDINATES: &str = "Cell Coordinates";

/// `General` search area that resolves to the current ForEachCell bounds.
pub const CELL_BOUNDS: &str = "Cell Bounds";

/// `General` search area: centered square covering 25% of monitor 1's area.
///
/// Blank Image Search / OCR / Find Pixel actions point here so new detections
/// start region-first instead of full-desktop.
pub const DEFAULT_SEARCH_AREA: &str = "Monitor 1 Center Square";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_edit_bool_and_numbers() {
        assert_eq!(ScalarValue::parse_edit("true"), ScalarValue::Bool(true));
        assert_eq!(ScalarValue::parse_edit("False"), ScalarValue::Bool(false));
        assert_eq!(ScalarValue::parse_edit(" 7 "), ScalarValue::Int(7));
        assert_eq!(ScalarValue::parse_edit("1.25"), ScalarValue::Float(1.25));
        assert_eq!(ScalarValue::parse_edit(""), ScalarValue::Null);
    }

    #[test]
    fn scalar_yaml_roundtrip() {
        for v in [
            ScalarValue::Null,
            ScalarValue::Bool(true),
            ScalarValue::Int(42),
            ScalarValue::Float(1.5),
            ScalarValue::String("{x}".into()),
        ] {
            let ser = serde_yaml::to_value(&v).unwrap();
            let de: ScalarValue = serde_yaml::from_value(ser).unwrap();
            assert_eq!(de, v);
        }
    }

    #[test]
    fn float_changed_scales_with_magnitude() {
        assert!(!f32_changed(0.0, 0.0));
        assert!(!f32_changed(1.0, 1.0));
        assert!(f32_changed(0.0, f32::EPSILON));
        // Sub-1.0 values: the spacing there is finer than EPSILON, so a real
        // diff must still register where an absolute EPSILON check would not.
        assert!(f32_changed(0.25, 0.25 + f32::EPSILON / 2.0));
        assert!(!f32_changed(0.25, 0.25 + f32::EPSILON / 8.0));
        // Large magnitudes: one-ULP noise at 1024 stays clean.
        assert!(!f32_changed(1024.0, 1024.0 + f32::EPSILON * 1024.0));
        assert!(f32_changed(1024.0, 1024.0 + f32::EPSILON * 4096.0));
    }
}
