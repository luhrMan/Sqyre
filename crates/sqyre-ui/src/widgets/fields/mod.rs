//! Labeled form field helpers shared by action edit, variables, and data editor.

mod combo;
pub(crate) mod searchable;
mod text;

#[cfg(test)]
mod tests;

pub(crate) use combo::{
    combo_condition_operator, combo_enum, combo_str, combo_str_labeled, show_combo_ui, ComboUiOpts,
};
pub(crate) use searchable::{
    labeled_searchable_combo, searchable_combo_popup, FieldLabel, SearchableComboOpts,
};
pub(crate) use text::{
    drag_field, drag_field_enabled, fill_row, hint_labeled_text_edit, name_edit_width,
    name_text_field, num_text_edit, num_text_field_opts, reset_focus_search, search_field,
    text_field, text_field_opts, HintLabeledEditOpts, NumFieldOpts, SearchFieldOpts,
    SearchTrailing, TextFieldOpts, W_TEXT, W_VAR,
};

pub(crate) use text::{finite_room, name_edit_floor, name_edit_width_limited};
