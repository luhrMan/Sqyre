//! Labeled form field helpers shared by action edit, variables, and data editor.

mod combo;
pub(crate) mod searchable;
mod text;

#[cfg(test)]
mod tests;

pub(crate) use combo::{combo_enum, combo_str, show_combo_ui, ComboUiOpts};
pub(crate) use searchable::{labeled_searchable_combo, SearchableComboOpts};
pub(crate) use text::{
    bounded_field, drag_field, name_edit_width, num_text_field, refocus_search, search_row,
    text_field, NumFieldOpts, SearchFieldOpts, SearchTrailing, W_TEXT, W_VAR,
};

/// Leading icon, label, and hover tip of a labeled field.
#[derive(Clone, Copy)]
pub(crate) struct FieldLabel<'a> {
    pub icon: &'a str,
    pub label: &'a str,
    pub help: &'a str,
}

impl<'a> FieldLabel<'a> {
    pub(crate) const fn new(icon: &'a str, label: &'a str, help: &'a str) -> Self {
        Self { icon, label, help }
    }

    /// Labeled as `field`'s spec labels it.
    pub(crate) const fn of(
        icon: &'a str,
        field: &'a sqyre_domain::FieldSpec,
        help: &'a str,
    ) -> Self {
        Self::new(icon, field.label, help)
    }
}

pub(crate) use text::{finite_room, name_edit_floor, name_edit_width_limited};
