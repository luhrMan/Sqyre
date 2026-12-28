//! Where a point or search area of the Data Editor is on the desktop.

use sqyre_ports::outline_geometry::marker_rect;
use sqyre_ports::DesktopRect;

use super::draft::DataDraft;
use super::ProgramId;
use crate::core::Core;
use crate::placement::{placed_area, placed_point, PlaceCtx};
use crate::view::data::DataSelection;

/// Where `entity` of `program` is, as `draft` has it, else as saved.
pub(super) fn place_of(
    core: &Core,
    program: ProgramId,
    entity: DataSelection,
    draft: Option<&DataDraft>,
) -> Option<DesktopRect> {
    let library = core.library.handle.library();
    let (_, program) = library.programs().by_id(program)?;
    let ctx = PlaceCtx::now(core);
    let mut recordings = program.coordinates.values();
    recordings.find_map(|recorded| match entity {
        DataSelection::Point(id) => {
            let (_, saved) = recorded.points.by_id(id)?;
            let point = if let Some(DataDraft::Point(open)) = draft {
                &open.draft.value
            } else {
                saved
            };
            let (x, y) = placed_point(recorded, point, &ctx)?;
            Some(marker_rect(x, y))
        }
        DataSelection::SearchArea(id) => {
            let (_, saved) = recorded.search_areas.by_id(id)?;
            let area = if let Some(DataDraft::SearchArea(open)) = draft {
                &open.draft.value
            } else {
                saved
            };
            let (left, top, right, bottom) = placed_area(recorded, area, &ctx)?;
            Some(DesktopRect::from_corners(left, top, right, bottom))
        }
        DataSelection::Item(_)
        | DataSelection::Mask(_)
        | DataSelection::Atlas(_)
        | DataSelection::OverlayButton(_) => None,
    })
}
