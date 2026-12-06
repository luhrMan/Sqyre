//! App shell, side panels, scroll areas, and focus navigation.

pub mod focus_nav;
pub mod scroll;
pub mod shell;

pub use egui::scroll_area::DragScroll;
pub use scroll::{sqyre_scroll_area, ScrollAxis, SCROLL_SOURCE_NO_DRAG};
pub use shell::{
    float_bottom_right, sqyre_main_page, sqyre_side_panel, sqyre_top_toolbar, PanelSlots,
    ShellSlots, ToolbarSlots, MAX_SIDE_FRAC, MIN_SIDE_FRAC, SIDE_DEFAULT_W,
};
