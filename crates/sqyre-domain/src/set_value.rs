//! Set-variable value resolution.

use crate::scalar::{nearest_whole, whole};
use crate::{
    evaluate_expression, numeric_to_scalar, NameKey, ResolveError, ScalarValue, VariableStore,
};

type Result<T> = std::result::Result<T, ResolveError>;

pub fn text_has_var_ref(text: &str) -> bool {
    crate::varref::contains(text)
}

/// Whether text will be evaluated as arithmetic at runtime.
pub fn looks_like_arithmetic(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return false;
    }
    if t.contains(['+', '*', '/', '^', '(', ')']) {
        return true;
    }
    let bytes = t.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b != b'-' {
            continue;
        }
        if i == 0 {
            return true;
        }
        let prev = bytes[i - 1];
        let next = bytes.get(i + 1).copied().unwrap_or(0);
        if is_expr_number_char(prev) || is_expr_number_char(next) || prev == b')' || next == b'(' {
            return true;
        }
    }
    let lower = t.to_ascii_lowercase();
    for (fn_name, _) in crate::expr::FUNCTIONS {
        if lower.contains(&format!("{fn_name}(")) {
            return true;
        }
    }
    t.contains("~pi") || t.contains("~e")
}

fn is_expr_number_char(b: u8) -> bool {
    b.is_ascii_digit() || b == b'.'
}

/// Expand `{references}` once. Values that themselves contain refs are left as-is.
pub fn expand_variable_refs(text: &str, vars: &VariableStore) -> Result<String> {
    if !crate::varref::contains(text) {
        return Ok(crate::varref::unescape_plain(text));
    }
    let segs = crate::varref::segments(text);
    if segs.is_empty() {
        return Ok(crate::varref::unescape_plain(text));
    }
    let mut out = String::new();
    for seg in segs {
        if !seg.is_ref {
            out.push_str(&crate::varref::unescape_plain(&seg.text));
            continue;
        }
        let val =
            vars.get(&NameKey::of(&seg.name))
                .ok_or_else(|| ResolveError::UnresolvedVariable {
                    name: seg.name.clone(),
                })?;
        out.push_str(&val.as_display());
    }
    Ok(out)
}

/// Resolve `{references}` in plain text; errors on unresolved or nested refs.
pub fn resolve_variables_in_text(text: &str, vars: &VariableStore) -> Result<String> {
    let out = expand_variable_refs(text, vars)?;
    if crate::varref::contains(&out) {
        return Err(ResolveError::NestedReference {
            text: text.to_string(),
        });
    }
    Ok(out)
}

/// Resolve a Set action value: literals, text, `{refs}`, and arithmetic expressions.
pub fn resolve_set_variable_value(
    value: &ScalarValue,
    vars: &VariableStore,
) -> Result<ScalarValue> {
    match value {
        ScalarValue::Bool(b) => Ok(ScalarValue::Bool(*b)),
        ScalarValue::Int(_) | ScalarValue::Float(_) | ScalarValue::Null => Ok(value.clone()),
        ScalarValue::String(s) => resolve_set_variable_string(s, vars),
    }
}

fn resolve_set_variable_string(text: &str, vars: &VariableStore) -> Result<ScalarValue> {
    let resolved = resolve_variables_in_text(text, vars)?;
    if resolved.is_empty() {
        return Ok(ScalarValue::String(String::new()));
    }
    if looks_like_arithmetic(&resolved) {
        if let Ok(f) = evaluate_expression(text, vars) {
            return Ok(numeric_to_scalar(f));
        }
    }
    if let Ok(i) = resolved.trim().parse::<i64>() {
        return Ok(ScalarValue::Int(i));
    }
    if let Ok(f) = resolved.trim().parse::<f64>() {
        return Ok(ScalarValue::Float(f));
    }
    Ok(ScalarValue::String(resolved))
}

fn out_of_range(value: impl std::fmt::Display) -> ResolveError {
    ResolveError::OutOfRange {
        value: value.to_string(),
    }
}

/// Resolve a scalar to `i32`: literals, `{refs}`, and arithmetic expressions,
/// whose decimals are cut off; one that does not fit is an error. For wait times, loop counts, rows; a
/// coordinate is [`resolve_coordinate`]'s.
pub fn resolve_scalar_int(v: &ScalarValue, vars: &VariableStore) -> Result<i32> {
    match v {
        ScalarValue::Int(i) => i32::try_from(*i).map_err(|_| out_of_range(i)),
        ScalarValue::Float(f) => whole(*f).ok_or_else(|| out_of_range(f)),
        ScalarValue::Bool(b) => Ok(if *b { 1 } else { 0 }),
        ScalarValue::Null => Ok(0),
        ScalarValue::String(s) => match number_text(s, vars)? {
            NumberText::Evaluated(f) => whole(f).ok_or_else(|| out_of_range(f)),
            NumberText::Plain(text) => text
                .parse()
                .map_err(|_| ResolveError::ParseInt { value: text }),
        },
    }
}

/// Resolve a point's or search area's coordinate: as [`resolve_scalar_int`],
/// but a decimal is the pixel nearest it, and a `{ref}` may hold one.
pub fn resolve_coordinate(v: &ScalarValue, vars: &VariableStore) -> Result<i32> {
    let exact = match v {
        ScalarValue::Float(f) => *f,
        ScalarValue::String(s) => match number_text(s, vars)? {
            NumberText::Evaluated(f) => f,
            NumberText::Plain(text) => match text.parse::<f64>() {
                Ok(f) if f.is_finite() => f,
                _ => return Err(ResolveError::ParseInt { value: text }),
            },
        },
        ScalarValue::Int(_) | ScalarValue::Bool(_) | ScalarValue::Null => {
            return resolve_scalar_int(v, vars)
        }
    };
    nearest_whole(exact).ok_or_else(|| out_of_range(exact))
}

/// What a number field's text comes to once its `{refs}` are read.
enum NumberText {
    /// Arithmetic, worked out.
    Evaluated(f64),
    /// Text with nothing to work out, trimmed.
    Plain(String),
}

fn number_text(text: &str, vars: &VariableStore) -> Result<NumberText> {
    let trimmed = text.trim();
    // Source may already be an expression with `{refs}` (evaluate_expression expands them).
    if looks_like_arithmetic(trimmed) {
        return Ok(NumberText::Evaluated(evaluate_expression(trimmed, vars)?));
    }
    let resolved = resolve_variables_in_text(trimmed, vars)?;
    let resolved = resolved.trim();
    // A lone `{ref}` can expand to an expression (e.g. builtin-built formulas).
    if looks_like_arithmetic(resolved) {
        return Ok(NumberText::Evaluated(evaluate_expression(resolved, vars)?));
    }
    Ok(NumberText::Plain(resolved.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_plain_text_and_refs() {
        let mut vars = VariableStore::new();
        vars.set("x", ScalarValue::Int(5));
        let v = resolve_set_variable_value(&ScalarValue::String("{x}".into()), &vars).unwrap();
        assert_eq!(v, ScalarValue::Int(5));

        let v = resolve_set_variable_value(&ScalarValue::String("plain".into()), &vars).unwrap();
        assert_eq!(v, ScalarValue::String("plain".into()));
    }

    /// A decimal coordinate is the nearest pixel however it is written; a
    /// count's decimals are cut off.
    #[test]
    fn a_decimal_coordinate_is_the_nearest_pixel() {
        let mut vars = VariableStore::new();
        vars.set("x", ScalarValue::Float(100.7));
        let text = |s: &str| ScalarValue::String(s.into());
        for (value, pixel) in [
            (ScalarValue::Int(100), 100),
            (ScalarValue::Float(100.7), 101),
            (ScalarValue::Float(100.4), 100),
            (ScalarValue::Float(-0.7), -1),
            (text("{x}"), 101),
            (text("{x} * 2"), 201),
            (text("201 / 2"), 101),
            (ScalarValue::Null, 0),
        ] {
            assert_eq!(
                resolve_coordinate(&value, &vars).unwrap(),
                pixel,
                "{value:?}"
            );
            if let Some(literal) = value.as_literal_i32() {
                assert_eq!(literal, pixel, "the editor agrees on {value:?}");
            }
        }
        assert_eq!(resolve_scalar_int(&text("201 / 2"), &vars).unwrap(), 100);
        assert!(resolve_scalar_int(&text("{x}"), &vars).is_err());
        for bad in ["left", "inf", ""] {
            assert!(resolve_coordinate(&text(bad), &vars).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_number_that_does_not_fit_is_an_error() {
        let mut vars = VariableStore::new();
        vars.set("n", ScalarValue::Int(0));
        for value in [
            ScalarValue::String("10 / {n}".into()),
            ScalarValue::String("{n} / {n}".into()),
            ScalarValue::String("3000000 * 1000".into()),
            ScalarValue::Int(5_000_000_000),
            ScalarValue::Float(-3e9),
            ScalarValue::Float(f64::NAN),
        ] {
            for resolve in [resolve_scalar_int, resolve_coordinate] {
                let got = resolve(&value, &vars);
                assert!(
                    matches!(got, Err(ResolveError::OutOfRange { .. })),
                    "{value:?}: {got:?}"
                );
            }
            assert_eq!(value.as_literal_i32(), None, "{value:?}");
        }
        let largest = ScalarValue::Float(f64::from(i32::MAX) + 0.4);
        assert_eq!(resolve_scalar_int(&largest, &vars), Ok(i32::MAX));
        assert_eq!(resolve_coordinate(&largest, &vars), Ok(i32::MAX));
    }

    #[test]
    fn expand_unescapes_literal_refs() {
        let mut vars = VariableStore::new();
        vars.set("x", ScalarValue::Int(5));
        assert_eq!(
            expand_variable_refs("show ${x} and {x}", &vars).unwrap(),
            "show ${x} and 5"
        );
        assert_eq!(
            expand_variable_refs("braces {{x}} vs {x}", &vars).unwrap(),
            "braces {x} vs 5"
        );
    }

    #[test]
    fn evaluates_arithmetic_expressions() {
        let mut vars = VariableStore::new();
        vars.set("x", ScalarValue::Int(5));
        let v = resolve_set_variable_value(&ScalarValue::String("1+{x}".into()), &vars).unwrap();
        assert_eq!(v, ScalarValue::Int(6));
    }

    #[test]
    fn looks_like_arithmetic_detects_ops_and_fns() {
        assert!(looks_like_arithmetic("1+2"));
        assert!(!looks_like_arithmetic("hello"));
        assert!(looks_like_arithmetic("sqrt(4)"));
    }

    #[test]
    fn resolve_scalar_int_evaluates_arithmetic_after_refs() {
        let mut vars = VariableStore::new();
        vars.set("ox", ScalarValue::Int(2560));
        vars.set("w", ScalarValue::Int(1920));
        // Expression with refs (typical point formula).
        assert_eq!(
            resolve_scalar_int(&ScalarValue::String("{ox}+({w}/2)".into()), &vars).unwrap(),
            3520
        );
        // Already-expanded expression (builtin resolution left a formula string).
        assert_eq!(
            resolve_scalar_int(&ScalarValue::String("2560+(1920/2)".into()), &vars).unwrap(),
            3520
        );
        // Ref whose value is itself an expression.
        vars.set("formula", ScalarValue::String("2560+(1920/2)".into()));
        assert_eq!(
            resolve_scalar_int(&ScalarValue::String("{formula}".into()), &vars).unwrap(),
            3520
        );
    }
}
