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
