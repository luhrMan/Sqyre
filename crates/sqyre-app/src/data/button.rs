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
    current: String,
    /// The macro picked, until it is carried out.
    picked: Option<String>,
}

/// The macro field as the page shows it.
pub(crate) struct Shown<'a> {
    pub(crate) current: &'a str,
    pub(crate) picked: &'a mut Option<String>,
}

impl ButtonMacro {
    /// Follow a library change: `entity` is edited now.
    pub(super) fn refresh(&mut self, library: &Library, entity: DataSelection) {
        if let Some(name) = selection_name(library, entity) {
            self.current = name;
        }
    }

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

    pub(super) fn view(&mut self) -> Shown<'_> {
        Shown {
            current: &self.current,
            picked: &mut self.picked,
        }
    }
}
