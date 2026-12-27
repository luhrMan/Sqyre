//! The place the window shows or names, outlined where it is on
//! the desktop (`desktop-marks.md`).

use sqyre_domain::CoordRef;
use sqyre_ports::outline_geometry::marker_rect;
use sqyre_ports::DesktopRect;
use sqyre_ui::PlaceRef;

use crate::placement::{area_rect, placed_spot, point_place, PlaceCtx};
use crate::view::PageKind;
use crate::SqyreApp;

impl SqyreApp {
    /// What to outline now: the place under the pointer, else the one
    /// being edited. None while the box would be in the way: a macro
    /// runs, a place is being recorded, or Sqyre is hidden.
    pub(crate) fn previewed_place(&self) -> Option<DesktopRect> {
        let bridges = &self.core.platform.bridges;
        if !self.core.settings.value.ui.preview_desktop_outline
            || self.run.is_running()
            || self.tray_hidden
            || bridges.screen_click.is_armed()
            || bridges.recording.is_armed()
        {
            return None;
        }
        // A prompt names places over any page.
        self.hovered_outline().or_else(|| match self.page {
            PageKind::Data => self.data.outlined_place(&self.core),
            PageKind::Macros | PageKind::Settings => None,
        })
    }

    /// The place that what is under the pointer names.
    fn hovered_outline(&self) -> Option<DesktopRect> {
        let place = self.hovered_place.as_ref()?;
        let library = self.core.library.handle.library();
        let ctx = PlaceCtx::now(&self.core);
        let (x, y) = match place {
            PlaceRef::Point(CoordRef::Entity(target)) => point_place(library, target, &ctx)?,
            PlaceRef::Area(CoordRef::Entity(target)) => {
                return area_rect(library, &target.area, &ctx);
            }
            PlaceRef::Spot(spot) => placed_spot(spot, &ctx)?,
            PlaceRef::Point(_) | PlaceRef::Area(_) => return None,
        };
        Some(marker_rect(x, y))
    }
}

#[cfg(test)]
mod tests;
