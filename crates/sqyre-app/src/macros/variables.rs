//! The Variables view: the selected macro's declared variables and the
//! form of the one picked, what a run sets, and the built-ins.

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, EntityId, EntityName, VariableDecl};
use sqyre_persist::{Library, Op};
use sqyre_ui::{Command, Path, ProblemMark, Segment};
use sqyre_validate::ValidateError;

use super::{macro_in, MacroId};
use crate::core::{Core, Platform, Report};
use crate::draft_slot::DraftSlot;
use crate::gate::Gate;
use crate::view::macros::{variable_path, VariableFormView, VariableRow, VariablesCenterView};

type VariableId = EntityId<kind::Variable>;

/// The Variables view. Which macro is selected is told to it.
pub(crate) struct Variables {
    open: Open,
    /// The running macro's variables, read while the view shows.
    runtime: Vec<(String, String)>,
    /// `(name, description)`, for the monitors there were at startup.
    builtins: Vec<(String, &'static str)>,
}

/// What belongs to the loaded library; a reload starts it anew.
#[derive(Default)]
struct Open {
    selected: Option<VariableId>,
    /// The selected variable being edited, while its view shows.
    draft: DraftSlot<VariableDecl>,
    /// The macro's declared variables, listed again when they change.
    declared: Vec<VariableRow>,
}

/// What the view shows, to come back to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Place {
    selected: Option<VariableId>,
}

impl Variables {
    pub(crate) fn new(monitor_count: usize) -> Self {
        Self {
            open: Open::default(),
            runtime: Vec::new(),
            builtins: sqyre_domain::builtin_variable_catalog(monitor_count)
                .into_iter()
                .map(|info| (info.name.as_str().to_string(), info.description))
                .collect(),
        }
    }

    /// Start anew, for a freshly loaded library.
    pub(crate) fn reload(&mut self, report: &Report) {
        self.close_form(report);
        self.open = Open::default();
    }

    /// Follow a library change. A selected variable that `macro_` does not
    /// declare is dropped; edits of one that changed elsewhere stay.
    pub(crate) fn refresh(&mut self, core: &Core, macro_: Option<MacroId>) {
        self.list_declared(core, macro_);
        if self.open.draft.rebase(core.library.handle.library()) {
            if let Some(draft) = self.open.draft.get() {
                core.report.problems.lock().warning(
                    variable_path(draft.target().id()),
                    "This variable changed elsewhere; your edits still apply on top of the new version",
                );
            }
        }
    }

    /// List the variables of `macro_`, just selected, with none picked: no
    /// variables for a macro that does not load. An open form keeps its
    /// edits until they were asked about.
    pub(crate) fn show_macro(&mut self, core: &Core, macro_: Option<MacroId>) {
        self.open.selected = None;
        self.list_declared(core, macro_);
    }

    fn list_declared(&mut self, core: &Core, macro_: Option<MacroId>) {
        self.open.declared = macro_in(core.library.handle.library(), macro_)
            .map(|macro_| {
                macro_
                    .variable_decls
                    .entries()
                    .map(|(id, name, decl)| VariableRow {
                        id,
                        name: name.as_str().to_string(),
                        kind_label: decl.type_.label().to_string(),
                        problem: (!sqyre_validate::number_variable_start_ok(decl)).then(|| {
                            ProblemMark::error(
                                variable_path(id).child(Segment::Field("initialvalue")),
                                "The starting value is not a number",
                            )
                        }),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let selected = self.open.selected;
        if selected.is_some_and(|id| !self.open.declared.iter().any(|row| row.id == id)) {
            self.open.selected = None;
            self.close_form(&core.report);
        }
    }

    pub(crate) fn select(&mut self, id: VariableId) {
        self.open.selected = Some(id);
    }

    pub(crate) fn deselect(&mut self) {
        self.open.selected = None;
    }

    pub(crate) fn place(&self) -> Place {
        Place {
            selected: self.open.selected,
        }
    }

    /// Go back to `place`; a refresh follows.
    pub(crate) fn go_to(&mut self, place: Place) {
        self.open.selected = place.selected;
    }

    /// Edit the selected variable while its `view` shows.
    pub(crate) fn sync_form(&mut self, core: &Core, view: bool) {
        let library = core.library.handle.library();
        let open = &mut self.open;
        if !(view && open.selected.is_some_and(|id| open.draft.open(library, id))) {
            self.close_form(&core.report);
        }
    }

    /// Drop the form's draft, and the problems of its edits.
    pub(crate) fn close_form(&mut self, report: &Report) {
        if let Some(id) = self.open.draft.close() {
            report.forget(&variable_path(id));
        }
    }

    /// A field of the form changed. Whether a form was open to change.
    pub(crate) fn edited(&mut self, report: &Report) -> bool {
        self.open.draft.measure();
        let Some(draft) = self.open.draft.get() else {
            return false;
        };
        let scope = variable_path(draft.target().id());
        report.forget(&scope);
        if let Some(error) = self.start_error() {
            report.error(scope, error.to_string());
        }
        true
    }

    /// Why the edited starting value cannot be saved, when it cannot.
    fn start_error(&self) -> Option<ValidateError> {
        let draft = self.open.draft.get()?;
        if sqyre_validate::number_variable_start_ok(&draft.value) {
            return None;
        }
        let name = EntityName::new(self.edited_name());
        Some(ValidateError::NumberVariableStart { name })
    }

    pub(crate) fn save(&mut self, core: &mut Core) {
        if !self.is_dirty() {
            return;
        }
        let Some(draft) = self.open.draft.get().cloned() else {
            return;
        };
        let scope = variable_path(draft.target().id());
        // This draft's own gate: an unusable start keeps the draft for
        // fixing (the walk shows the row's problem; saving elsewhere
        // would not rewrite it either way).
        if let Some(error) = self.start_error() {
            core.report.error(scope, error.to_string());
            return;
        }
        if self.open.draft.commit(core, draft, &scope) {
            self.sync_form(core, true);
        }
    }

    /// Whether `command` can act on the variable at `path`.
    pub(crate) fn may(
        &self,
        path: &Path,
        command: Command,
        library: &Library,
        macro_: Option<MacroId>,
        gate: &Gate,
    ) -> bool {
        let has_target = match command {
            Command::Save => self.is_dirty(),
            Command::Delete => path.variable_id().is_some_and(|id| {
                macro_in(library, macro_)
                    .is_some_and(|macro_| macro_.variable_decls.by_id(id).is_some())
            }),
            Command::New
            | Command::Duplicate
            | Command::Rename
            | Command::ToggleFavorite
            | Command::ToggleHotkey
            | Command::Copy
            | Command::Cut
            | Command::Move
            | Command::Undo
            | Command::Redo
            | Command::RunMacro
            | Command::StopRun
            | Command::DismissWarnings => false,
        };
        has_target && gate.may_change()
    }

    /// Whether the form holds edits to save.
    pub(crate) fn is_dirty(&self) -> bool {
        self.open.draft.is_dirty()
    }

    /// Whether the form is still the selected variable's.
    pub(crate) fn form_is_selected(&self) -> bool {
        self.open.draft.is_of(self.open.selected)
    }

    /// Whether `library` no longer holds the variable being edited.
    pub(crate) fn edits_gone_in(&self, library: &Library) -> bool {
        self.open.draft.is_gone_from(library)
    }

    /// The edited variable in words, as a question names it.
    pub(crate) fn describe_edits(&self) -> String {
        format!("variable “{}”", self.edited_name())
    }

    fn edited_name(&self) -> &str {
        let mut rows = self.open.declared.iter();
        let row = rows.find(|row| self.open.draft.is_of(Some(row.id)));
        row.map_or("", |row| row.name.as_str())
    }

    /// Where a shortcut acts: the selected variable, when there is one.
    pub(crate) fn shortcut_path(&self) -> Option<Path> {
        self.open.selected.map(variable_path)
    }

    /// Read what the running macro has set.
    pub(crate) fn read_runtime(&mut self, platform: &Platform) {
        let values = platform.shared.live_vars.snapshot().into_iter();
        self.runtime = values
            .map(|(name, value)| (name.as_str().to_string(), value))
            .collect();
    }

    /// The view's lists, and the form beside them.
    pub(crate) fn view(&mut self) -> (VariablesCenterView<'_>, VariableFormView<'_>) {
        let dirty = self.is_dirty();
        let open = &mut self.open;
        let center = VariablesCenterView {
            declared: &open.declared,
            selected: open.selected,
            runtime: &self.runtime,
            builtins: &self.builtins,
        };
        let form = VariableFormView {
            draft: open.draft.get_mut(),
            variable_id: open.selected,
            dirty,
        };
        (center, form)
    }
}

/// Deleting variable `id` of `macro_`, and the question to ask first.
pub(crate) fn delete_op(
    library: &Library,
    macro_: Option<MacroId>,
    id: VariableId,
) -> Option<(Op, String)> {
    let target = library.target::<kind::Variable>(id)?;
    let name = macro_in(library, macro_)
        .and_then(|macro_| macro_.variable_decls.by_id(id))
        .map_or("variable", |(name, _)| name.as_str());
    Some((Op::delete(target), format!("Delete variable {name}?")))
}
