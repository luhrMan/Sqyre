//! Shared egui widgets used across panels.

mod action_icons;
pub mod context_menu;
pub(crate) mod controls;
pub mod dialogs;
pub mod elide;
pub mod empty_state;
pub mod fields;
pub mod headers;
pub mod list_row;
pub mod match_settings;
pub mod num_entry;
pub mod num_or_var;
pub mod overflow;
mod pair;
mod row_ids;
pub mod scroll;
pub mod sections;
mod spinner;
pub mod tags;
#[cfg(test)]
pub(crate) mod test_util;
pub mod wrap;

pub(crate) use action_icons::{action_glyph_font, action_icon_side, VectorIcon};
pub use context_menu::{
    context_menu_popup, menu_item_danger, parent_popup, rect_context_menu, rect_danger_menu,
    register_nested_popup, response_context_menu, response_danger_menu, row_context_menu,
};
pub use controls::{
    add_button, clear_icon_button, entity_pick_button, error_badge, error_icon, icon_toggle,
    image_icon_button, mouse_button_picker, nav_button, pick_icon_button, press_state_column,
    press_state_toggle, record_icon_button, remove_icon_button, warn_badge, warn_icon, IconToggle,
    PHOSPHOR_FILL_FAMILY,
};
#[cfg(feature = "native-runtime")]
pub use dialogs::show_modal_popup;
pub use dialogs::{
    clamp_row_right_to_clip, confirm_window, consume_escape, dialog_constrain_rect, dismiss_row,
    fill_resize_body, fit_dialog_popup, show_floater, visible_content_width, visible_height,
    visible_width, FloaterOpts, ViewportScaleEvent, ViewportScaleState, FLOATER_MIN_COMPACT,
    FLOATER_MIN_EDITOR, FLOATER_MIN_MODAL, FLOATER_MIN_PALETTE, FLOATER_MIN_PICKER,
    SUGGEST_POPUP_MAX_H,
};
pub use empty_state::{empty_state, list_vacancy, list_vacancy_copy, EmptyCta, EmptyStateAction};
pub use fields::{
    combo_condition_operator, combo_enum, combo_str, combo_str_labeled, drag_field,
    drag_field_enabled, fill_row, hint_labeled_text_edit, labeled_searchable_combo,
    name_edit_width, name_text_field, num_text_edit, num_text_field_opts, reset_focus_search,
    search_field, searchable_combo_popup, show_combo_ui, text_field, text_field_opts, ComboUiOpts,
    HintLabeledEditOpts, NumFieldOpts, SearchFieldOpts, SearchTrailing, SearchableComboOpts,
    TextFieldOpts, W_TEXT, W_VAR,
};
pub use headers::{count_suffix, count_text, heading_with_count, title_with_count};
pub use list_row::{
    content_width_after_button_pad, list_selectable_row, row_min_size, text_budget_with_leading,
};
pub use match_settings::configure_match_blur_drag;
pub use num_entry::{num_entry, NumEntry};
pub(crate) use num_or_var::{
    apply_num_or_var_choice, non_literal, num_or_var_hover, num_or_var_menu, take_var_focus,
    variable_entry,
};
pub use num_or_var::{num_or_var_field, NumOrVarOpts};
pub use overflow::text_width;
pub(crate) use pair::pair_slots;
pub use pair::{pair_icon, pair_labeled, pair_leading, pair_row_height, PAIR_SLOT_GAP};
pub use row_ids::{remove_row_id, stable_row_ids};
pub use scroll::{
    enable_dense_row_extend, scroll_vertical, show_dialog_scroll, show_dialog_scroll_mod,
    show_overflow, show_scroll_edge, show_scroll_edge_fit, SCROLL_SOURCE_NO_DRAG,
};
pub use sections::{
    advanced_section, collapsible_header, collapsible_section, collapsing_state,
    float_bottom_right, list_item_separator, section_separator, tinted_section,
};
pub(crate) use spinner::{brand_spinner, loading_line};
pub use sqyre_widgets::{
    cancel_icon_button, confirm_cancel_row, confirm_choice_row, confirm_icon_button,
    dirty_action_button, icon_btn_side, icon_button, menu_item, save_row, ConfirmCancel,
    ConfirmChoice, ConfirmKind, IconButton, SaveCancel,
};
pub(crate) use sqyre_widgets::{
    glow_halo_shapes, glow_pulse_if, paint_keyboard_focus_ring, right_button_row,
};
pub use tags::{tag_chip_editor, tag_chip_list, tag_draft_editor, TagChipOptions};
pub use wrap::{
    with_dense_spacing, with_interact_height, with_item_spacing, wrap_unit, wrapped_row,
};
