//! App shell, side panels, dialogs, rows, sections, scroll areas, and focus navigation.

pub mod dialogs;
pub mod focus_nav;
pub mod headers;
pub mod list_row;
pub mod list_view;
pub mod metrics;
mod pair;
mod row_ids;
pub mod scroll;
mod scroll_helpers;
pub mod sections;
pub mod shell;
pub mod window_frame;
pub mod wrap;

pub use dialogs::show_modal_popup;
pub use dialogs::{
    clamp_row_right_to_clip, confirm_window, dialog_constrain_rect, dismiss_row, fill_resize_body,
    fit_dialog_popup, show_floater, visible_content_width, visible_height, visible_width,
    FloaterOpts, ViewportScaleEvent, ViewportScaleState, FLOATER_MIN_COMPACT, FLOATER_MIN_MODAL,
    FLOATER_MIN_PALETTE, FLOATER_MIN_PICKER, SUGGEST_POPUP_MAX_H,
};
pub use egui::scroll_area::DragScroll;
pub use headers::{count_suffix, count_text, heading_with_count, title_with_count};
pub use list_row::{
    content_width_after_button_pad, list_selectable_row, row_min_size, text_budget_with_leading,
};
pub use list_view::{
    expand_collapse_all_button, focus_list, set_all_groups_open, ListDrop, ListKey, ListMove,
    ListOrder, ListResponse, ListRow, ListView, RowBadge, RowLeading, RowSize,
};
pub use pair::pair_slots;
pub use pair::{pair_icon, pair_labeled, pair_leading, pair_row_height};
pub use row_ids::{remove_row_id, stable_row_ids};
pub use scroll::{sqyre_scroll_area, ScrollAxis, SCROLL_SOURCE_NO_DRAG};
pub use scroll_helpers::{enable_dense_row_extend, show_dialog_scroll_mod, show_overflow};
pub use sections::{
    advanced_section, collapsible_header, collapsible_section, collapsing_state,
    list_item_separator, section_separator,
};
pub use shell::{
    float_bottom_right, sqyre_main_page, sqyre_side_panel, sqyre_top_toolbar, PanelSlots,
    ShellPage, ShellSlots, ToolbarSlots, MAX_SIDE_FRAC, MIN_SIDE_FRAC, SIDE_DEFAULT_W,
};
pub use wrap::{with_interact_height, wrap_unit, wrapped_row};
