//! Where what the Data Editor shows is on the desktop.

use sqyre_ports::outline_geometry::marker_rect;
use sqyre_ports::DesktopRect;

use super::atlas::{atlas_members, member_place};
use super::draft::DataDraft;
use super::ProgramId;
use crate::core::Core;
use crate::overlay::placed_button;
use crate::placement::{place_rect, placed_area, placed_point, PlaceCtx};
use crate::view::data::DataSelection;

/// Where `entity` of `program` is, as `draft` has it, else as saved: an
/// atlas is where each of its members is.
pub(super) fn places_of(
    core: &Core,
    program: ProgramId,
    entity: DataSelection,
    draft: Option<&DataDraft>,
) -> Vec<DesktopRect> {
    let library = core.library.handle.library();
    let Some((name, program)) = library.programs().by_id(program) else {
        return Vec::new();
    };
    let ctx = PlaceCtx::now(core);
    let mut recordings = program.coordinates.values();
    let place = match entity {
        DataSelection::Point(id) => recordings.find_map(|recorded| {
            let (_, saved) = recorded.points.by_id(id)?;
            let point = if let Some(DataDraft::Point(open)) = draft {
                &open.draft.value
            } else {
                saved
            };
            let (x, y) = placed_point(recorded, point, &ctx)?;
            Some(marker_rect(x, y))
        }),
        DataSelection::SearchArea(id) => recordings.find_map(|recorded| {
            let (_, saved) = recorded.search_areas.by_id(id)?;
            let area = if let Some(DataDraft::SearchArea(open)) = draft {
                &open.draft.value
            } else {
                saved
            };
            let (left, top, right, bottom) = placed_area(recorded, area, &ctx)?;
            Some(DesktopRect::from_corners(left, top, right, bottom))
        }),
        DataSelection::OverlayButton(id) => {
            let saved = program.overlay_buttons.by_id(id).map(|(_, saved)| saved);
            let button = if let Some(DataDraft::OverlayButton(open)) = draft {
                Some(&open.draft.value)
            } else {
                saved
            };
            button.map(|button| placed_button(library, button, &ctx))
        }
        DataSelection::Atlas(id) => {
            let members = atlas_members(program, id, draft).iter();
            let places = members.filter_map(|member| member_place(name, &member.target));
            return places
                .filter_map(|place| place_rect(library, &place, &ctx))
                .collect();
        }
        DataSelection::Item(_) | DataSelection::MousePath(_) | DataSelection::Mask(_) => None,
    };
    place.into_iter().collect()
}
