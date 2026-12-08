//! Buttons, fields, chips, menus, and other shared egui controls.

pub(crate) mod autocomplete;
mod button;
mod button_rows;
mod checkbox;
pub mod context_menu;
pub mod controls;
pub mod empty_state;
pub mod fields;
mod glow;
mod icon_button;
pub(crate) mod image_view;
pub(crate) mod match_settings;
pub(crate) mod num_entry;
pub(crate) mod pill;
mod popups;
mod spinner;
pub mod status_banner;
pub mod tags;
#[cfg(test)]
pub(crate) mod test_util;
mod text_edit;
pub(crate) mod texture;

pub(crate) use context_menu::{
    context_menu_popup, menu_item, menu_item_danger, rect_context_menu, rect_danger_menu,
    response_context_menu,
};
pub(crate) use controls::{
    entity_pick_button, image_icon_button, mouse_button_picker, pick_icon_button,
    press_state_column, press_state_toggle, status_badge,
};
pub use controls::{status_icon, Severity};
pub use empty_state::{empty_state, EmptyCta, EmptyStateAction};
pub(crate) use empty_state::{list_vacancy, list_vacancy_copy};
pub(crate) use fields::{
    combo_enum, combo_str, drag_field, fill_row, labeled_searchable_combo, name_edit_width,
    num_text_field, refocus_search, search_field, search_row, search_slot_width,
    searchable_combo_popup, show_combo_ui, text_field, ComboUiOpts, FieldLabel, NumFieldOpts,
    SearchFieldOpts, SearchTrailing, SearchableComboOpts, W_TEXT, W_VAR,
};
pub(crate) use match_settings::configure_match_blur_drag;
pub(crate) use num_entry::{num_entry, NumEntry};
pub(crate) use popups::{
    button_parent_popup, button_popup, pinned_tip, suggestion_list_popup, suggestion_popup,
    SUGGEST_POPUP_MAX_H,
};
pub(crate) use spinner::{brand_spinner, paint_trace_spinner};
pub use spinner::{loading_line, SPINNER_TICK};
pub(crate) use tags::{tag_chip_editor, tag_chip_list, tag_draft_editor, TagChipOptions};

pub(crate) use button::{install_control_row_height, Button, ButtonTone};
pub(crate) use button_rows::{
    confirm_cancel_buttons, confirm_cancel_row, confirm_choice_row, consume_escape, dismiss_row,
    escape_clears, right_button_row, save_row, ConfirmCancel, ConfirmChoice, ConfirmKind,
};
pub(crate) use checkbox::Checkbox;
pub(crate) use glow::{dirty_action_button, glow_halo_shapes, glow_pulse_if};
pub(crate) use icon_button::{
    clear_icon_button_took_pointer, icon_btn_side, note_icon_button_took_pointer,
    paint_icon_button_chrome, paint_keyboard_focus_ring, take_icon_button_took_pointer, IconToggle,
    PHOSPHOR_FILL_FAMILY,
};
pub(crate) use text_edit::{TextEdit, TextWidth};
