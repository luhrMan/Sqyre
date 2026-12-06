//! Sqyre egui-native constructors (sqyre-lite).
//!
//! Only `egui` natives are used. Natives that appear more than once are
//! extracted here so future edits apply everywhere. Layouts live in
//! [`layout`]; reusable widgets, navigation, UI variables, and theme live here.

pub mod frameless_button;
pub mod layout;
pub mod list;
pub mod nav;
pub mod panel_top;
pub mod scroll_area;
pub mod theme;
pub mod ui_vars;

pub use frameless_button::sqyre_frameless_button;
pub use layout::{sqyre_main_page, sqyre_side_panel};
pub use list::sqyre_list;
pub use panel_top::sqyre_panel_top;
pub use scroll_area::sqyre_scroll_area;
