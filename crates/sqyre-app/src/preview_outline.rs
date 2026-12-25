//! The point or search area the window shows, outlined where it is on
//! the desktop (`desktop-marks.md`).

use sqyre_domain::{kind, CoordRef, EntityKind, ProgramEntityKind};
use sqyre_ports::outline_geometry::marker_rect;
use sqyre_ports::DesktopRect;

use crate::placement::{area_rect, point_place, PlaceCtx};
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
        match self.page {
            PageKind::Data => {
                let option = self.previewed_option();
                option.or_else(|| self.data.outlined_place(&self.core))
            }
            PageKind::Macros => self.previewed_option(),
            PageKind::Settings => None,
        }
    }

    /// The place under the pointer in an open picker.
    fn previewed_option(&self) -> Option<DesktopRect> {
        let (kind, wire) = self.hovered_option.as_ref()?;
        let library = self.core.library.handle.library();
        match kind {
            EntityKind::Of(ProgramEntityKind::Point) => {
                let CoordRef::Entity(target) = CoordRef::<kind::Point>::parse(wire) else {
                    return None;
                };
                let (x, y) = point_place(library, &target, &PlaceCtx::now(&self.core))?;
                Some(marker_rect(x, y))
            }
            EntityKind::Of(ProgramEntityKind::SearchArea) => {
                let CoordRef::Entity(target) = CoordRef::<kind::SearchArea>::parse(wire) else {
                    return None;
                };
                area_rect(library, &target.area, &PlaceCtx::now(&self.core))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
