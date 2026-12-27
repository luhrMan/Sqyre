//! [`Count`]: how many passes a loop makes.

use crate::{
    looks_like_arithmetic, resolve_scalar_int, varref, ResolveError, ScalarValue, VariableStore,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A loop's count: a whole number (0 runs nothing) or a number expression
/// (a variable such as `{n}`, or arithmetic over variables) evaluated when
/// the loop starts. Reading cannot fail: anything else (a negative or
/// fractional number, true/false, other text) is kept as written in
/// [`Count::Malformed`], and validate reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Count {
    Times(u32),
    Expr(String),
    Malformed(String),
}

impl Count {
    /// `text` read as a count; see the type docs.
    pub fn parse(text: &str) -> Self {
        let t = text.trim();
        if let Ok(n) = t.parse::<i64>() {
            return u32::try_from(n)
                .map_or_else(|_| Self::Malformed(text.to_string()), Self::Times);
        }
        if varref::contains(t) || looks_like_arithmetic(t) {
            return Self::Expr(text.to_string());
        }
        Self::Malformed(text.to_string())
    }

    /// The number of passes, evaluating an expression against `vars`.
    pub fn evaluate(&self, vars: &VariableStore) -> Result<u32, CountError> {
        match self {
            Self::Times(n) => Ok(*n),
            Self::Expr(text) => {
                let n = resolve_scalar_int(&ScalarValue::String(text.clone()), vars)?;
                u32::try_from(n).map_err(|_| CountError::Negative { value: n })
            }
            Self::Malformed(text) => Err(CountError::NotACount { text: text.clone() }),
        }
    }
}

/// Why a count gave no number of passes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CountError {
    #[error("count is {value}; it must be 0 or more")]
    Negative { value: i32 },
    #[error("{text:?} is not a count")]
    NotACount { text: String },
    #[error(transparent)]
    Resolve(#[from] ResolveError),
}

impl Serialize for Count {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Times(n) => serializer.serialize_u32(*n),
            Self::Expr(text) | Self::Malformed(text) => serializer.serialize_str(text),
        }
    }
}

impl<'de> Deserialize<'de> for Count {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match ScalarValue::deserialize(deserializer)? {
            ScalarValue::Int(n) => {
                u32::try_from(n).map_or_else(|_| Self::Malformed(n.to_string()), Self::Times)
            }
            ScalarValue::String(text) => Self::parse(&text),
            other => Self::Malformed(other.as_display()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_is_a_whole_number_or_an_expression() {
        assert_eq!(Count::parse("3"), Count::Times(3));
        assert_eq!(Count::parse(" 0 "), Count::Times(0));
        assert_eq!(Count::parse("{n}"), Count::Expr("{n}".into()));
        assert_eq!(Count::parse("{n}*2"), Count::Expr("{n}*2".into()));
        assert_eq!(Count::parse("4/2"), Count::Expr("4/2".into()));
        for text in ["-1", "many", "${", "99999999999"] {
            assert_eq!(Count::parse(text), Count::Malformed(text.into()), "{text}");
        }
    }

    #[test]
    fn evaluating_gives_passes_or_says_why_not() {
        let mut vars = VariableStore::new();
        vars.set("n", ScalarValue::Int(4));
        vars.set("none", ScalarValue::Int(0));
        vars.set("debt", ScalarValue::Int(-2));
        assert_eq!(Count::Times(3).evaluate(&vars), Ok(3));
        assert_eq!(Count::parse("{n}*2").evaluate(&vars), Ok(8));
        assert_eq!(Count::parse("{none}").evaluate(&vars), Ok(0));
        assert_eq!(
            Count::parse("{debt}").evaluate(&vars),
            Err(CountError::Negative { value: -2 })
        );
        assert_eq!(
            Count::parse("{debt}")
                .evaluate(&vars)
                .unwrap_err()
                .to_string(),
            "count is -2; it must be 0 or more"
        );
        for unbounded in ["10/{none}", "{none}/{none}"] {
            assert_eq!(
                Count::parse(unbounded).evaluate(&vars),
                Err(CountError::Resolve(ResolveError::OutOfRange {
                    value: if unbounded == "10/{none}" {
                        "inf"
                    } else {
                        "NaN"
                    }
                    .into()
                }))
            );
        }
        assert!(matches!(
            Count::parse("{missing}").evaluate(&vars),
            Err(CountError::Resolve(_))
        ));
        assert_eq!(
            Count::parse("many")
                .evaluate(&vars)
                .unwrap_err()
                .to_string(),
            "\"many\" is not a count"
        );
    }

    #[test]
    fn wire_round_trip() {
        for (yaml, back) in [
            ("3", "3"),
            ("'3'", "3"),
            ("'{n}'", "'{n}'"),
            ("-1", "'-1'"),
            ("2.5", "'2.5'"),
            ("true", "'true'"),
            ("many", "many"),
        ] {
            let count: Count = serde_yaml::from_str(yaml).unwrap();
            assert_eq!(
                serde_yaml::to_string(&count).unwrap().trim(),
                back,
                "{yaml}"
            );
        }
    }
}
