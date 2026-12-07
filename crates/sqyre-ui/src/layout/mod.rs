//! App shell, side panels, dialogs, rows, sections, scroll areas, and focus navigation.

pub mod dialogs;
pub mod focus_nav;
pub(crate) mod headers;
pub(crate) mod list_row;
pub(crate) mod list_view;
pub mod metrics;
mod pair;
mod row_ids;
pub mod scroll;
mod scroll_helpers;
pub mod sections;
pub mod shell;
mod viewport;
pub mod window_frame;
pub mod wrap;

pub(crate) use dialogs::show_modal_popup;
pub(crate) use dialogs::{
    confirm_window, dialog_constrain_rect, fill_resize_body, fit_dialog_popup, show_floater,
    FloaterOpts, FLOATER_MIN_COMPACT, FLOATER_MIN_MODAL, FLOATER_MIN_PALETTE, FLOATER_MIN_PICKER,
    SUGGEST_POPUP_MAX_H,
};
pub use dialogs::{ViewportScaleEvent, ViewportScaleState};
pub(crate) use egui::scroll_area::DragScroll;
pub(crate) use headers::{count_suffix, count_text, heading_with_count, title_with_count};
pub(crate) use list_row::{list_selectable_row, row_min_size, text_budget_with_leading};
pub(crate) use list_view::{
    expand_collapse_all_button, focus_list, ListOrder, ListRow, ListView, RowBadge, RowSize,
};
pub use pair::pair_row_height;
pub(crate) use pair::pair_slots;
pub(crate) use pair::{pair_icon, pair_labeled, pair_leading};
pub(crate) use row_ids::{remove_row_id, stable_row_ids};
pub(crate) use scroll::{sqyre_scroll_area, ScrollAxis, SCROLL_SOURCE_NO_DRAG};
pub use scroll_helpers::show_overflow;
pub(crate) use scroll_helpers::{enable_dense_row_extend, show_dialog_scroll_mod};
pub(crate) use sections::{
    advanced_section, collapsible_header, collapsible_section, collapsing_state,
    list_item_separator, section_separator,
};
pub(crate) use shell::float_bottom_right;
pub use shell::{
    sqyre_main_page, sqyre_top_toolbar, PanelSlots, ShellPage, ShellSlots, ToolbarSlots,
};
pub(crate) use viewport::{
    clamp_row_right_to_clip, visible_content_width, visible_height, visible_width,
};
pub(crate) use wrap::{with_interact_height, wrap_unit, wrapped_row};
