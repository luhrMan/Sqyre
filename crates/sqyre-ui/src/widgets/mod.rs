//! Buttons, fields, chips, menus, and other shared egui controls.

mod action_icons;
mod button_rows;
pub mod context_menu;
pub mod controls;
pub mod empty_state;
pub mod fields;
mod glow;
mod icon_button;
pub(crate) mod image_view;
pub(crate) mod match_settings;
pub mod minimal_toggle;
pub mod nav;
pub(crate) mod num_entry;
pub(crate) mod pill;
mod popups;
mod spinner;
pub mod status_banner;
pub mod tags;
#[cfg(test)]
pub(crate) mod test_util;

pub(crate) use action_icons::{action_glyph_font, action_icon_side, VectorIcon};
pub(crate) use context_menu::{
    context_menu_popup, menu_item_danger, rect_context_menu, rect_danger_menu,
    response_context_menu,
};
pub use controls::error_icon;
pub(crate) use controls::{
    add_button, entity_pick_button, error_badge, image_icon_button, mouse_button_picker,
    pick_icon_button, press_state_column, press_state_toggle, record_icon_button,
    remove_icon_button, warn_badge, warn_icon,
};
pub use empty_state::{empty_state, EmptyCta, EmptyStateAction};
pub(crate) use empty_state::{list_vacancy, list_vacancy_copy};
pub(crate) use fields::{
    combo_condition_operator, combo_enum, combo_str, combo_str_labeled, drag_field,
    drag_field_enabled, fill_row, hint_labeled_text_edit, labeled_searchable_combo,
    name_edit_width, name_text_field, num_text_edit, num_text_field_opts, reset_focus_search,
    search_field, searchable_combo_popup, show_combo_ui, text_field, text_field_opts, ComboUiOpts,
    HintLabeledEditOpts, NumFieldOpts, SearchFieldOpts, SearchTrailing, SearchableComboOpts,
    TextFieldOpts, W_TEXT, W_VAR,
};
pub(crate) use match_settings::configure_match_blur_drag;
pub(crate) use num_entry::{num_entry, NumEntry};
pub(crate) use popups::{
    button_popup, parent_popup, suggestion_list_popup, suggestion_popup, SUGGEST_POPUP_MAX_H,
};
pub(crate) use spinner::{brand_spinner, paint_trace_spinner};
pub use spinner::{loading_line, SPINNER_TICK};
pub(crate) use tags::{tag_chip_editor, tag_chip_list, tag_draft_editor, TagChipOptions};

pub(crate) use nav::{sqyre_frameless_button, sqyre_frameless_button_selected};

pub(crate) use button_rows::{
    confirm_cancel_row, confirm_choice_row, consume_escape, dismiss_row, right_button_row,
    save_row, ConfirmCancel, ConfirmChoice, ConfirmKind,
};
pub(crate) use glow::{dirty_action_button, glow_halo_shapes, glow_pulse_if};
pub(crate) use icon_button::{
    cancel_icon_button, clear_icon_button, clear_icon_button_took_pointer, confirm_icon_button,
    icon_btn_side, icon_button, icon_toggle, note_icon_button_took_pointer,
    paint_icon_button_chrome, paint_keyboard_focus_ring, take_icon_button_took_pointer, IconButton,
    IconToggle, PHOSPHOR_FILL_FAMILY,
};
