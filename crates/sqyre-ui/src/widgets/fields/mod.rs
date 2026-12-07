//! Labeled form field helpers shared by action edit, variables, and data editor.

mod combo;
pub(crate) mod searchable;
mod text;

#[cfg(test)]
mod tests;

pub(crate) use combo::{combo_enum, combo_str, combo_str_labeled, show_combo_ui, ComboUiOpts};
pub(crate) use searchable::{
    labeled_searchable_combo, searchable_combo_popup, SearchableComboOpts,
};
pub(crate) use text::{
    drag_field, fill_row, hint_labeled_text_edit, name_edit_width, num_text_edit, num_text_field,
    reset_focus_search, search_field, text_field, HintLabeledEditOpts, NumFieldOpts,
    SearchFieldOpts, SearchTrailing, TextWidth, W_TEXT, W_VAR,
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
}

pub(crate) use text::{finite_room, name_edit_floor, name_edit_width_limited};
