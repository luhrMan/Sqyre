//! [`sqyre_scroll_area`]: only-`egui` `ScrollArea` with Sqyre defaults.

use eframe::egui;
use egui::scroll_area::{DragScroll, ScrollSource};
use egui::ScrollArea;

/// Only-`egui` `ScrollArea`, pre-configured with Sqyre defaults.
///
/// `drag` controls click-drag scrolling; pass [`DragScroll::Never`] to disable.
pub fn sqyre_scroll_area(drag: DragScroll) -> ScrollArea {
    ScrollArea::vertical().scroll_source(ScrollSource {
        drag,
        ..Default::default()
    })
}
