//! Sqyre egui-native constructors (sqyre-lite).
//!
//! Only `egui` natives are used. Natives that appear more than once are
//! extracted here so future edits apply everywhere. Shared layouts in
//! [`layout`]; the concrete page implementation in [`construction`]; reusable
//! widget constructors in [`widgets`]; navigation, UI variables, and theme live here.

pub mod construction;
pub mod layout;
pub mod nav;
pub mod theme;
pub mod ui_vars;
pub mod widgets;

pub use layout::sqyre_main_page;
pub use layout::sqyre_side_panel;
pub use widgets::{
    pair_icon, pair_label, pair_labeled, pair_leading, pair_slots, sqyre_frameless_button,
    sqyre_list, sqyre_panel_top, sqyre_scroll_area, sqyre_separator,
};
