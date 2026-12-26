//! The forms on show: each edits a draft only while it shows (`fields.md`).

#[cfg(test)]
mod tests;

use sqyre_domain::Action;
use sqyre_ui::{Path, Segment};

use crate::view::macros::{MacroCenterKind, RefPickerView};
use crate::view::PageKind;
use crate::SqyreApp;

/// Where the right panel's action form is: the selected action's on the
/// Macros page, a type's default in Settings.
pub(crate) const ACTION_FORM: &[Segment] = &[Segment::Named("page"), Segment::Named("form")];

/// How much of a page the window shows.
#[derive(Clone, Copy)]
pub(crate) struct Showing {
    /// It is the page on show.
    pub(crate) page: bool,
    pub(crate) right_panel: bool,
    /// A question about unsaved edits covers the toolbar's popup.
    pub(crate) asking: bool,
}

impl SqyreApp {
    /// Open the draft of every form on show and drop those of the rest,
    /// once their unsaved edits were asked about. Runs after each intent
    /// and before each frame is built.
    pub(crate) fn sync_forms(&mut self) {
        // The popups go with the toolbar they hang from.
        if self.page != PageKind::Macros
            || !self.macros.shows(MacroCenterKind::Tree)
            || self.macros.selected().is_none()
            || self.core.platform.bridges.recording.status().is_some()
        {
            self.macros.close_popup();
        }
        self.hold_unsaved();
        self.macros
            .sync_forms(&self.core, self.showing(PageKind::Macros));
        let showing = self.showing(PageKind::Data);
        self.data.sync_form(&self.core, showing);
        self.sync_names();
        self.settings
            .sync_form(&self.core, self.page == PageKind::Settings);
        let form = ACTION_FORM
            .iter()
            .fold(Path::root(), |at, segment| at.child(*segment));
        let edited = self.macros.edited_action();
        let edited = edited.map(|action| Path::action(action.id));
        self.core
            .cx
            .set_form_scope(edited.map(|edited| (form, edited)));
        if self.leaving.is_none() {
            self.shown = Some(self.place());
        }
    }

    /// Give the open form's fields what they offer and show of the library.
    pub(crate) fn sync_fields(&mut self) {
        self.macros
            .sync_fields(&mut self.core, self.settings.open_default());
        if self.page == PageKind::Data {
            self.data.sync_fields(&mut self.core);
        }
    }

    /// Whether the YAML Builder is the middle view.
    pub(crate) fn yaml_shown(&self) -> bool {
        self.page == PageKind::Macros && self.macros.shows(MacroCenterKind::YamlBuilder)
    }

    pub(crate) fn showing(&self, page: PageKind) -> Showing {
        Showing {
            page: self.page == page,
            right_panel: self.core.settings.value.ui.right_panel_open,
            asking: self.leaving.is_some(),
        }
    }

    /// Edit the action whose form shows; `change` says whether it did.
    pub(crate) fn edit_form_action(&mut self, change: impl FnOnce(&mut Action) -> bool) {
        if self.settings.open_default().is_some() {
            self.settings.edit_default(&mut self.core, change);
        } else {
            self.macros.edit_action(change);
        }
    }

    /// The open reference picker, where the form it stands in for would be:
    /// an action's or an action default's.
    pub(crate) fn ref_picker(&mut self) -> Option<RefPickerView> {
        if self.page == PageKind::Macros && self.macros.shows(MacroCenterKind::Variables) {
            return None;
        }
        let default = self.settings.open_default();
        self.macros.ref_picker(&self.core, default)
    }

    /// Write what was picked at `path`, in the open reference picker, into
    /// the form it stands in for.
    pub(crate) fn pick_reference(&mut self, path: &Path) {
        let default = self.settings.open_default();
        if let Some(edit) = self.macros.picked_ref(&self.core, default, path) {
            self.edit_form_action(|action| edit.write(action));
        }
    }
}
