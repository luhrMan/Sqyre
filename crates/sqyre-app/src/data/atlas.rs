//! The atlas form's lists: where its members are, and what can be added.

use sqyre_domain::{AtlasMember, AtlasTarget, Coordinates};
use sqyre_persist::Library;
use sqyre_ui::Path;

use super::draft::DataDraft;
use super::ProgramId;
use crate::view::data::{AtlasCandidateRow, DataSelection};

/// The lists of the atlas selected, from its form's draft.
#[derive(Default)]
pub(super) struct AtlasLists {
    /// What the selected program's recording has that is no member.
    candidates: Vec<AtlasCandidateRow>,
    /// Each member's own path, when the recording has it.
    members: Vec<Option<Path>>,
}

/// The lists as the page shows them.
pub(crate) struct Shown<'a> {
    pub(crate) candidates: &'a [AtlasCandidateRow],
    pub(crate) members: &'a [Option<Path>],
}

impl AtlasLists {
    /// List what `entity` holds, when it is an atlas, and may hold, out of
    /// `recorded`.
    pub(super) fn derive(
        &mut self,
        library: &Library,
        program_id: Option<ProgramId>,
        entity: Option<DataSelection>,
        draft: Option<&DataDraft>,
        recorded: Option<&Coordinates>,
    ) {
        *self = Self::default();
        let (Some(program_id), Some(DataSelection::Atlas(atlas))) = (program_id, entity) else {
            return;
        };
        let program = library.programs().by_id(program_id);
        let saved = program.and_then(|(_, program)| program.atlases.by_id(atlas));
        let members: &[AtlasMember] = if let Some(DataDraft::Atlas(open)) = draft {
            &open.draft.value.members
        } else {
            saved.map_or(&[], |(_, atlas)| &atlas.members)
        };
        let path = |target: &AtlasTarget| -> Option<Path> {
            let entity = match target {
                AtlasTarget::Point(name) => DataSelection::Point(recorded?.points.id(name.key())?),
                AtlasTarget::SearchArea(name) => {
                    DataSelection::SearchArea(recorded?.search_areas.id(name.key())?)
                }
            };
            Some(entity.path(program_id))
        };
        self.members = members.iter().map(|member| path(&member.target)).collect();
        let Some(recorded) = recorded else {
            return;
        };
        let areas = recorded.search_areas.entries().map(|(id, name, _)| {
            let target = AtlasTarget::SearchArea(name.clone());
            (target, DataSelection::SearchArea(id))
        });
        let points = recorded.points.entries().map(|(id, name, _)| {
            let target = AtlasTarget::Point(name.clone());
            (target, DataSelection::Point(id))
        });
        self.candidates = areas
            .chain(points)
            .filter(|(target, _)| members.iter().all(|member| &member.target != target))
            .map(|(target, entity)| AtlasCandidateRow {
                label: target.to_string(),
                target,
                entity_path: entity.path(program_id),
            })
            .collect();
    }

    pub(super) fn view(&self) -> Shown<'_> {
        Shown {
            candidates: &self.candidates,
            members: &self.members,
        }
    }
}
