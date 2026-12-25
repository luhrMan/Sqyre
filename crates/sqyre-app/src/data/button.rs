//! The overlay button form's macro: a button has its macro's name, so
//! picking another macro renames it.

use sqyre_persist::Library;
use sqyre_ui::Path;

use super::entities::selection_name;
use super::ProgramId;
use crate::confirms::PendingRename;
use crate::view::data::DataSelection;

/// The macro field of the overlay button form.
#[derive(Default)]
pub(super) struct ButtonMacro {
    /// The macro picked, until it is carried out.
    picked: Option<String>,
}

impl ButtonMacro {
    /// The rename the pick asks for, and where, unless `entity` has that
    /// macro already. A button's kind has no rename op, so it lands as
    /// delete + create under the new macro's name in one commit, asking
    /// first when that macro already has a button (`entities.md`).
    pub(super) fn take_pick(
        &mut self,
        library: &Library,
        program: ProgramId,
        entity: DataSelection,
    ) -> Option<(PendingRename, Path)> {
        let picked = self.picked.take()?;
        let DataSelection::OverlayButton(button) = entity else {
            return None;
        };
        if selection_name(library, entity).as_deref() == Some(picked.as_str()) {
            return None;
        }
        let rename = PendingRename::OverlayButton {
            program,
            button,
            picked,
        };
        Some((rename, entity.path(program)))
    }

    /// Where the field puts what is picked.
    pub(super) fn view(&mut self) -> &mut Option<String> {
        &mut self.picked
    }
}
