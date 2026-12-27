//! The Macros page as it is drawn: its parts put into its three panels.

use sqyre_persist::{Library, UndoState};
use sqyre_ports::HighlightSnapshot;
use sqyre_ui::{Command, Path};

use super::{MacroPage, Shown};
use crate::gate::Gate;
use crate::view::macros::{
    broken_path, MacroCenterKind, MacroCenterView, MacroPageView, RightFormView, RunButton,
};

/// The selected macro, and what can be done to it now.
pub(crate) struct Selected {
    pub(crate) path: Option<Path>,
    can_run: bool,
    /// One that does not load: its name and why.
    broken: Option<(String, String)>,
    broken_delete_enabled: bool,
}

/// What the page shows that other parts of the app hold.
pub(crate) struct Around<'a> {
    pub(crate) selected: Selected,
    /// What a run highlights in the tree.
    pub(crate) run: HighlightSnapshot,
    /// Run has a halo while it can be pressed (a setting).
    pub(crate) run_glow: bool,
    pub(crate) gate: &'a Gate,
    /// What Undo and Redo would do now.
    pub(crate) undo: UndoState,
    /// The path and the question of a delete that waits for an answer.
    pub(crate) confirm_delete: Option<(Path, String)>,
    /// While recording: how many events were captured so far.
    pub(crate) recording_events: Option<usize>,
}

impl MacroPage {
    pub(crate) fn describe_selected(&self, library: &Library, gate: &Gate) -> Selected {
        let path = self.selected().map(Path::macro_);
        let may = |path: &Path, command| self.may(path, command, library, gate);
        let broken = self.selected_broken().and_then(|name| {
            let found = library.broken_macro(name)?;
            Some((name.as_str().to_string(), found.error().to_string()))
        });
        Selected {
            can_run: self.selected_can_run(),
            broken_delete_enabled: broken.is_some()
                && path.is_none()
                && may(&broken_path(), Command::Delete),
            broken,
            path,
        }
    }
}

impl<'a> Shown<'a> {
    pub(crate) fn into_page(self, around: Around<'_>) -> MacroPageView<'a> {
        let Selected {
            path,
            can_run,
            broken,
            broken_delete_enabled,
        } = around.selected;
        MacroPageView {
            list: self.list,
            center: MacroCenterView {
                rows: self.rows,
                selected_rows: self.selected_rows,
                run: around.run,
                macro_path: path.unwrap_or_default(),
                run_button: RunButton {
                    running: around.gate.running,
                    can_run,
                    glow: around.run_glow,
                },
                may_change: around.gate.may_change(),
                undo: around.undo,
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
            } else {
                RightFormView::Action(self.action_form)
            },
        }
    }
}
