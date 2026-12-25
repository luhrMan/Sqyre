//! The forms on show: each edits a draft only while it shows (`fields.md`).

#[cfg(test)]
mod tests;

use sqyre_domain::Action;
use sqyre_ui::{Path, Segment};

use crate::data::draft::DataDesired;
use crate::data::entities::name_in;
use crate::macros::Showing;
use crate::view::data::program_path;
use crate::view::macros::MacroCenterKind;
use crate::view::PageKind;
use crate::SqyreApp;

/// Where the right panel's action form is: the selected action's on the
/// Macros page, a type's default in Settings.
pub(crate) const ACTION_FORM: &[Segment] = &[Segment::Named("page"), Segment::Named("form")];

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
            self.tree_popup = None;
        }
        self.hold_unsaved();
        if self.action_form_shown() {
            self.ensure_draft();
        } else {
            self.close_action_draft();
        }
        // While the question shows, the popup it is about is only covered.
        if self.leaving.is_none() && self.meta_popup != self.tree_popup {
            self.meta_popup = self.tree_popup;
            self.close_meta_draft();
        }
        self.ensure_meta_draft();
        self.macros.sync_forms(&self.core, self.macros_showing());
        if self.data_form_shown() {
            self.ensure_data_draft();
        } else {
            self.close_data_draft();
        }
        self.sync_names();
        self.settings
            .sync_form(&self.core, self.page == PageKind::Settings);
        let form = ACTION_FORM
            .iter()
            .fold(Path::root(), |at, segment| at.child(*segment));
        let edited = self.draft.get().map(|draft| Path::action(draft.value.id));
        self.core
            .cx
            .set_form_scope(edited.map(|edited| (form, edited)));
        if self.leaving.is_none() {
            self.shown = Some(self.place());
        }
    }

    fn right_panel_open(&self) -> bool {
        self.core.settings.value.ui.right_panel_open
    }

    /// Whether the selected action's form has the right panel. A field's
    /// picker standing in for it is part of it.
    pub(crate) fn action_form_shown(&self) -> bool {
        self.page == PageKind::Macros
            && !self.macros.shows(MacroCenterKind::Variables)
            && self.right_panel_open()
    }

    /// Whether the YAML Builder is the middle view.
    pub(crate) fn yaml_shown(&self) -> bool {
        self.page == PageKind::Macros && self.macros.shows(MacroCenterKind::YamlBuilder)
    }

    pub(crate) fn macros_showing(&self) -> Showing {
        Showing {
            page: self.page == PageKind::Macros,
            right_panel: self.right_panel_open(),
        }
    }

    /// A program's form is in the middle, an entity's in the right panel.
    pub(crate) fn data_form_shown(&self) -> bool {
        self.page == PageKind::Data
            && match self.desired_data() {
                Some(DataDesired::Program(_)) => true,
                Some(DataDesired::Entity(_)) => self.right_panel_open(),
                None => false,
            }
    }

    /// Drop the selected action's draft, and the problems of its edits.
    pub(crate) fn close_action_draft(&mut self) {
        if let Some(id) = self.draft.close() {
            self.core.report.forget(&Path::action(id));
        }
    }

    /// Drop the macro settings' draft, and the problems of its edits.
    pub(crate) fn close_meta_draft(&mut self) {
        if let Some(id) = self.meta_draft.close() {
            self.core.report.forget(&Path::macro_(id));
        }
    }

    /// Drop the Data Editor's draft, and the problems of its edits.
    pub(crate) fn close_data_draft(&mut self) {
        let Some(draft) = self.data_draft.take().filter(|draft| draft.is_dirty()) else {
            return;
        };
        let scope = match draft.edits() {
            DataDesired::Program(id) => Some(program_path(id)),
            // The selection may have moved on, so ask the library.
            DataDesired::Entity(entity) => self
                .core
                .library
                .handle
                .library()
                .programs()
                .entries()
                .find(|(_, _, program)| name_in(program, entity).is_some())
                .map(|(program, _, _)| entity.path(program)),
        };
        if let Some(scope) = scope {
            self.core.report.forget(&scope);
        }
    }

    /// The action whose form shows, as it is being edited.
    pub(crate) fn form_action(&self) -> Option<&Action> {
        let default = self.settings.open_default();
        default.or_else(|| self.draft.get().map(|draft| &draft.value))
    }

    /// Edit the action whose form shows; `change` says whether it did.
    pub(crate) fn edit_form_action(&mut self, change: impl FnOnce(&mut Action) -> bool) {
        if self.settings.open_default().is_some() {
            self.settings.edit_default(&mut self.core, change);
        } else if let Some(draft) = self.draft.get_mut() {
            if change(&mut draft.value) {
                self.draft.measure();
            }
        }
    }
}
