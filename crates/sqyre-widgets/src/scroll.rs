//! One scroll-area constructor (sqyre-lite scroll defaults, shared).
//!
//! Condenses `dialog_scroll` / `show_scroll_edge` / `show_dialog_scroll` /
//! `show_dialog_scroll_mod` into a single builder; call `.show(ui, …)`.
//! `show_overflow` measured fit→scroll stays a separate helper.

use egui::scroll_area::{DragScroll, ScrollSource};
use egui::ScrollArea;

/// Scroll axis selection for [`sqyre_scroll_area`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollAxis {
    /// Vertical only.
    #[default]
    Vertical,
    /// Both axes (dialog / form bodies; H-bar when content is wider).
    Both,
}

/// Scroll source for areas that implement their own drag-scroll (e.g. macro tree).
pub const SCROLL_SOURCE_NO_DRAG: ScrollSource = ScrollSource {
    scroll_bar: true,
    drag: DragScroll::Never,
    mouse_wheel: true,
};

/// **The** scroll-area constructor. `drag` controls click-drag scrolling;
/// `ScrollAxis::Both` fills a capped viewport without expanding the parent.
pub fn sqyre_scroll_area(axis: ScrollAxis, drag: DragScroll) -> ScrollArea {
    let base = match axis {
        ScrollAxis::Vertical => ScrollArea::vertical(),
        ScrollAxis::Both => ScrollArea::both().auto_shrink([false, false]),
    };
    base.scroll_source(ScrollSource {
        drag,
        ..Default::default()
    })
}
