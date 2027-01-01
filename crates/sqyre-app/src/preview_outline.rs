//! The places the window shows or names, outlined where they are on
//! the desktop (`desktop-marks.md`).

use sqyre_ports::DesktopRect;
use sqyre_ui::PlaceRef;

use crate::placement::{place_rect, PlaceCtx};
use crate::view::summary::named_places;
use crate::view::PageKind;
use crate::SqyreApp;

impl SqyreApp {
    /// What to outline now: the places under the pointer, else those being
    /// edited. None while the boxes would be in the way: a macro runs, a
    /// place is being recorded, or Sqyre is hidden.
    pub(crate) fn previewed_places(&self) -> Vec<DesktopRect> {
        let bridges = &self.core.platform.bridges;
        if !self.core.settings.value.ui.preview_desktop_outline
            || self.run.is_running()
            || self.tray_hidden
            || bridges.screen_click.is_armed()
            || bridges.recording.is_armed()
        {
            return Vec::new();
        }
        let hovered = self.hovered_outlines();
        if !hovered.is_empty() {
            return hovered;
        }
        // A find in the Logs is pointed at or kept: it goes before a form.
        if self.logs.outlined_find(&self.core.platform).is_some() {
            return Vec::new();
        }
        let action = match self.page {
            PageKind::Data => return self.data.edited_places(&self.core),
            PageKind::Macros => self.macros.edited_action(),
            PageKind::Settings => self.settings.open_default(),
        };
        self.outlines(&action.map(named_places).unwrap_or_default())
    }

    /// Where what is under the pointer is, or the places it names. A prompt
    /// names some over any page.
    fn hovered_outlines(&self) -> Vec<DesktopRect> {
        let named = self.outlines(&self.hovered_places);
        if named.is_empty() && self.page == PageKind::Data {
            return self.data.hovered_places(&self.core);
        }
        named
    }

    fn outlines(&self, places: &[PlaceRef]) -> Vec<DesktopRect> {
        if places.is_empty() {
            return Vec::new();
        }
        let library = self.core.library.handle.library();
        let ctx = PlaceCtx::now(&self.core);
        let rects = places.iter();
        rects
            .filter_map(|place| place_rect(library, place, &ctx))
            .collect()
    }
}

#[cfg(test)]
mod tests;
