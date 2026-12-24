//! The point or search area the window shows, outlined where it is on
//! the desktop (`desktop-marks.md`).

use sqyre_domain::{kind, CoordRef, EntityKind, ProgramEntityKind};
use sqyre_overlay::outline_geometry::marker_rect;
use sqyre_ports::DesktopRect;

use crate::data::draft::{DataDesired, DataDraft};
use crate::data::entities::{data_target_at, DataTarget};
use crate::overlay::{area_rect, placed_area, placed_point, point_place};
use crate::view::data::{DataSelection, DataTab};
use crate::view::PageKind;
use crate::SqyreApp;

impl SqyreApp {
    /// What to outline now: the place under the pointer, else the one
    /// being edited. None while the box would be in the way: a macro
    /// runs, a place is being recorded, or Sqyre is hidden.
    pub(crate) fn previewed_place(&self) -> Option<DesktopRect> {
        let bridges = &self.core.platform.bridges;
        if !self.core.settings.value.ui.preview_desktop_outline
            || self.running.is_some()
            || self.tray_hidden
            || bridges.screen_click.is_armed()
            || bridges.recording.is_armed()
        {
            return None;
        }
        match self.page {
            PageKind::Data => self.previewed_option().or_else(|| self.previewed_entity()),
            PageKind::Macros => self.previewed_option(),
            PageKind::Settings => None,
        }
    }

    /// The Points or Search Areas tab's place, as its form has it.
    fn previewed_entity(&self) -> Option<DesktopRect> {
        let hovered = self.hovered_row.as_ref().and_then(data_target_at);
        let hovered = hovered.and_then(|target| match target {
            DataTarget::Point(_, id) => Some(DataSelection::Point(id)),
            DataTarget::SearchArea(_, id) => Some(DataSelection::SearchArea(id)),
            _ => None,
        });
        // Not Screen Cap's: the box would be in its picture.
        let shown = |selection: &DataSelection| {
            selection.tab() == self.data_tab
                && matches!(self.data_tab, DataTab::Points | DataTab::SearchAreas)
        };
        let selection = hovered.filter(shown).or(self.selected_data.filter(shown))?;
        let library = self.core.library.handle.library();
        let (_, program) = library.programs().by_id(self.selected_program?)?;
        let draft = self.data_draft.as_ref();
        let draft = draft.filter(|draft| draft.edits() == DataDesired::Entity(selection));
        let ctx = self.place_ctx();
        program
            .coordinates
            .values()
            .find_map(|recorded| match selection {
                DataSelection::Point(id) => {
                    let (_, saved) = recorded.points.by_id(id)?;
                    let point = match draft {
                        Some(DataDraft::Point(open)) => &open.draft.value,
                        _ => saved,
                    };
                    let (x, y) = placed_point(recorded.scale, point, &ctx)?;
                    Some(marker_rect(x, y))
                }
                DataSelection::SearchArea(id) => {
                    let (_, saved) = recorded.search_areas.by_id(id)?;
                    let area = match draft {
                        Some(DataDraft::SearchArea(open)) => &open.draft.value,
                        _ => saved,
                    };
                    let (left, top, right, bottom) = placed_area(recorded.scale, area, &ctx)?;
                    Some(DesktopRect::from_corners(left, top, right, bottom))
                }
                _ => None,
            })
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
                let (x, y) = point_place(library, &target, &self.place_ctx())?;
                Some(marker_rect(x, y))
            }
            EntityKind::Of(ProgramEntityKind::SearchArea) => {
                let CoordRef::Entity(target) = CoordRef::<kind::SearchArea>::parse(wire) else {
                    return None;
                };
                area_rect(library, &target.area, &self.place_ctx())
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
