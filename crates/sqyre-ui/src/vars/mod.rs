//! Variable references in fields: pills, validated var-ref edits, number-or-variable entries.

pub(crate) mod num_or_var;
pub(crate) mod pills;

use sqyre_domain::KnownVariableNames;

/// Known variable names and theme mode used when painting var pills.
#[derive(Clone, Copy)]
pub struct VarTheme<'a> {
    pub known_vars: &'a KnownVariableNames,
    pub is_dark: bool,
}

/// True when the whole (trimmed) pill value is a single `{name}`
/// var ref, using the real `sqyre_domain::varref` expansion grammar (identifier-like
/// names only, escapes like `{{name}}` excluded) rather than brace shape alone.
pub(crate) fn looks_like_var_ref(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return false;
    }
    match sqyre_domain::varref::segments(t).as_slice() {
        [seg] => seg.is_ref && seg.text.len() == t.len(),
        _ => false,
    }
}
