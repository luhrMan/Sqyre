//! App shell, side panels, dialogs, rows, sections, scroll areas, and focus navigation.

pub mod dialogs;
pub mod focus_nav;
mod footer;
pub(crate) mod list_nav;
pub(crate) mod list_row;
pub(crate) mod list_view;
pub mod metrics;
mod pair;
pub(crate) mod replace_confirm;
mod row_ids;
mod scroll;
mod search_list;
pub(crate) mod section;
pub(crate) mod separators;
pub mod shell;
mod trailing;
mod viewport;
pub mod window_frame;
pub mod wrap;

pub(crate) use dialogs::{
    dialog_constrain_rect, show_floater, FloaterOpts, FLOATER_MIN_COMPACT, FLOATER_MIN_MODAL,
    FLOATER_MIN_PALETTE, FLOATER_MIN_PICKER,
};
pub use dialogs::{modal_open, sync_viewport_scale};
pub(crate) use dialogs::{paint_ref_lines, prompt_id, show_prompt, Answers, ConfirmState};
pub(crate) use egui::scroll_area::DragScroll;
pub(crate) use footer::Footer;
pub(crate) use list_row::{list_selectable_row, row_min_size, text_budget_with_leading};
pub(crate) use list_view::{
    expand_collapse_all_button, focus_list, section_nav, ListOrder, ListRow, ListView, RowSize,
};
pub use pair::pair_row_height;
pub(crate) use pair::pair_slots;
pub(crate) use pair::{pair_labeled, pair_leading};
pub use replace_confirm::ReplaceConfirm;
pub(crate) use replace_confirm::{replace_of, REPLACE_ANSWERS};
pub(crate) use row_ids::{remove_row_id, stable_row_ids};
pub use scroll::show_overflow;
pub(crate) use scroll::{
    enable_dense_row_extend, popup_scroll_max_height, show_dialog_scroll_mod, sqyre_scroll_area,
    ScrollAxis, SCROLL_SOURCE_NO_DRAG,
};
pub(crate) use search_list::{search_list, SearchListOpts};
pub(crate) use section::{card, card_frame, wrapped_card};
pub(crate) use section::{collapsing_state, count_suffix, count_text, Disclosure, Section};
pub(crate) use separators::{list_item_separator, section_separator, stroke_separator};
pub(crate) use shell::{float_bottom_right, page_body};
pub use shell::{
    sqyre_main_page, sqyre_top_toolbar, PageExit, PanelSlots, ShellPage, ShellSlots, ToolbarSlots,
};
pub(crate) use trailing::{align_right, fill_row, trailing_fill};
pub(crate) use viewport::{
    clamp_row_right_to_clip, clipped_child, visible_content_width, visible_height, visible_width,
};
pub(crate) use wrap::{with_interact_height, wrap_unit, wrapped_row};
