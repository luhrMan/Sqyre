//! The Macros page as it is drawn: its parts put into its three panels.

use sqyre_persist::Library;
use sqyre_ports::HighlightSnapshot;
use sqyre_ui::{Command, Path};

use super::{MacroPage, Shown};
use crate::gate::Gate;
use crate::view::macros::{
    broken_path, MacroCenterKind, MacroCenterView, MacroPageView, RefPickerView, RightFormView,
};

/// The selected macro, and what can be done to it now.
pub(crate) struct Selected {
    pub(crate) path: Option<Path>,
    pub(crate) can_run: bool,
    rename_enabled: bool,
    /// One that does not load: its name and why.
    broken: Option<(String, String)>,
    broken_delete_enabled: bool,
}

/// What the page shows that other parts of the app hold.
pub(crate) struct Around {
    pub(crate) selected: Selected,
    /// What a run highlights in the tree.
    pub(crate) run: HighlightSnapshot,
    /// The path and the question of a delete that waits for an answer.
    pub(crate) confirm_delete: Option<(Path, String)>,
    /// While recording: how many events were captured so far.
    pub(crate) recording_events: Option<usize>,
    /// The picker of a field, in place of the action's form.
    pub(crate) ref_picker: Option<RefPickerView>,
}

impl MacroPage {
    pub(crate) fn describe_selected(&self, library: &Library, gate: &Gate) -> Selected {
        let path = self.selected().map(Path::macro_);
        let may = |path: &Path, command| self.may(path, command, library, gate);
        let broken = self.selected_broken().and_then(|name| {
            let mut broken = library.broken_macros().iter();
            let found = broken.find(|held| held.name() == name)?;
            Some((name.as_str().to_string(), found.error().to_string()))
        });
        Selected {
            can_run: self.selected_can_run(),
            rename_enabled: path.as_ref().is_some_and(|path| may(path, Command::Rename)),
            broken_delete_enabled: broken.is_some()
                && path.is_none()
                && may(&broken_path(), Command::Delete),
            broken,
            path,
        }
    }
}

impl<'a> Shown<'a> {
    pub(crate) fn into_page(self, around: Around) -> MacroPageView<'a> {
        let Selected {
            path,
            can_run: _,
            rename_enabled,
            broken,
            broken_delete_enabled,
        } = around.selected;
        MacroPageView {
            list: self.list,
            center: MacroCenterView {
                rows: self.rows,
                selected_actions: self.selected_actions,
                run: around.run,
                macro_path: path.unwrap_or_default(),
                rename_text: self.name,
                rename_enabled,
                confirm_delete: around.confirm_delete,
                broken,
                broken_delete_enabled,
                popup: self.popup,
                meta_dirty: self.meta_dirty,
                meta: self.meta,
                view: self.center,
                yaml: self.yaml,
                ai: self.ai,
                recording_events: around.recording_events,
                variables: self.variables,
            },
            form: if self.center == MacroCenterKind::Variables {
                RightFormView::Variable(self.variable_form)
            } else if let Some(picker) = around.ref_picker {
                RightFormView::RefPicker(picker)
            } else {
                RightFormView::Action(self.action_form)
            },
        }
    }
}
