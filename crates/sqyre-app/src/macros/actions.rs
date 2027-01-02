//! The action tree and the selected action's form: its rows and selection,
//! the action's draft, inserting and moving actions, and the variable names
//! their fields use.

#[cfg(test)]
mod tests;

mod search;
mod targets;

pub(crate) use targets::item_groups;
use targets::target_groups;

use std::collections::HashMap;

use sqyre_domain::{
    kind, Action, ActionKind, EntityId, InsertSlot, KnownVariableNames, Macro, NameKey, TreeNodeRef,
};
use sqyre_persist::{InTree, Library, Op};
use sqyre_ui::{Command, Path, Problem, ProblemMark, TreeMove, TreeNode, TreeRow};
use sqyre_validate::{validate_action, FieldWarning, ValidateError, VariableWarnings};

use super::{error_at, macro_in, saved_problems, warning_at, MacroId};
use crate::catalog::suggestions;
use crate::core::{Core, Report};
use crate::draft_slot::DraftSlot;
use crate::forms::ACTION_FORM;
use crate::gate::Gate;
use crate::parts::cannot_read;
use crate::view::macros::{ActionFormView, TreeSearchView};

type ActionId = EntityId<kind::Action>;

/// The action tree and the form of its selected action. Which macro is
/// selected is told to it.
#[derive(Default)]
pub(super) struct Actions {
    open: Open,
    /// Whether the form shows, not just waits in a closed panel.
    pub(super) form_open: bool,
}

/// What belongs to the loaded library; a reload starts it anew.
#[derive(Default)]
struct Open {
    /// The row whose form shows: an Else shows its action's.
    selected: Option<TreeNode>,
    /// The rows last selected together, which count while the form's is
    /// one of them.
    together: Vec<TreeNode>,
    /// The selected action being edited, while its page and view show.
    draft: DraftSlot<Action>,
    /// The number of the error that says why the draft cannot be saved.
    refused: Option<u64>,
    /// The macro's tree, listed again when it changes.
    rows: Vec<TreeRow>,
    /// The macro whose tree that is.
    of: Option<MacroId>,
    /// What is typed in the tree's search.
    query: String,
    /// The rows that finds, while there is one.
    found: Option<Vec<TreeRow>>,
    /// The names of the rows, each once, for the search to suggest.
    names: Vec<String>,
    /// What is wrong with its actions as saved, listed with `rows`.
    saved: Vec<Problem>,
    /// The action whose row stands for each action that has none, for being
    /// inside a hidden Else.
    hidden_in: HashMap<ActionId, ActionId>,
    /// The generation of the problems that `rows` are marked with, once they
    /// are.
    marked: Option<u64>,
    /// Where a paste asked for in one of the tree's menus goes, till it
    /// comes.
    paste_at: Option<PasteAt>,
}

/// Where a paste goes that did not come yet: the clipboard's text comes a
/// frame after it was asked for, or never when there is none.
struct PasteAt {
    row: Option<TreeNode>,
    /// The frame it comes in began.
    due: bool,
}

/// What is selected in the tree, to come back to.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Place {
    selected: Option<TreeNode>,
    together: Vec<TreeNode>,
}

impl Place {
    /// Select no action: those there were are gone.
    pub(super) fn deselect(&mut self) {
        self.selected = None;
    }
}

/// `root` and every action under it, in tree order.
fn action_ids(root: &Action) -> Vec<ActionId> {
    let mut ids = Vec::new();
    root.walk(&mut |action| ids.push(action.id));
    ids
}

/// The actions among `rows` that are inside no other of them.
fn outermost<'a>(root: &'a Action, rows: &[TreeNode]) -> Vec<&'a Action> {
    let actions = rows.iter().filter_map(|row| row.action());
    root.outermost(&actions.collect::<Vec<_>>())
}

/// The root of `macro_`, its first action.
fn root_in(library: &Library, macro_: Option<MacroId>) -> Option<&Action> {
    macro_in(library, macro_).map(|macro_| &macro_.root)
}

/// Every action of `macro_` inside a hidden Else, with the outermost action
/// that hides it.
fn hidden_in(macro_: &Macro) -> HashMap<ActionId, ActionId> {
    let mut hidden = HashMap::new();
    macro_.root.walk(&mut |action| {
        if action.else_folder_visible() {
            return;
        }
        for kid in action.else_children().unwrap_or(&[]) {
            for id in action_ids(kid) {
                hidden.entry(id).or_insert(action.id);
            }
        }
    });
    hidden
}

fn validate(value: &Action, macro_: Option<&Macro>) -> Result<(), ValidateError> {
    sqyre_validate::validate_action_tree_persist(value, macro_)
}

/// A change that an action's row menu makes (`action-tree.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowChange {
    AddElse,
    HideElse,
    ToggleDisabled,
}

impl RowChange {
    /// The change that is the control `field`.
    pub(crate) fn of(field: &str) -> Option<Self> {
        Some(match field {
            "add-else" => Self::AddElse,
            "hide-else" => Self::HideElse,
            "toggle-disabled" => Self::ToggleDisabled,
            _ => return None,
        })
    }
}

impl Actions {
    /// Start anew, for a freshly loaded library.
    pub(super) fn reload(&mut self, report: &Report) {
        self.close_form(report);
        self.open = Open::default();
    }

    /// Select no action, dropping the edits of the one there was.
    pub(super) fn deselect(&mut self, report: &Report) {
        self.open.selected = None;
        self.close_form(report);
    }

    /// Show the tree of `macro_`, just selected, with no action picked: an
    /// empty one for a macro that does not load. An open form keeps its
    /// edits until they were asked about.
    pub(super) fn show_macro(&mut self, core: &Core, macro_: Option<MacroId>) {
        self.open.selected = None;
        self.rebuild_rows(core, macro_);
    }

    fn rebuild_rows(&mut self, core: &Core, macro_: Option<MacroId>) {
        let found = macro_in(core.library.handle.library(), macro_);
        self.open.rows = found
            .map(|macro_| targets::tree_rows(macro_, &core.library))
            .unwrap_or_default();
        let under_root = self.open.rows.iter().skip(1);
        self.open.names = suggestions(under_root.map(|row| row.label.as_str()));
        // A search is of one macro's actions.
        if self.open.of != macro_ {
            self.open.of = macro_;
            self.end_search();
        }
        self.search();
        self.open.saved = macro_
            .map(|id| saved_problems(core, id))
            .unwrap_or_default();
        self.open.hidden_in = found.map(hidden_in).unwrap_or_default();
        self.open.marked = None;
    }

    /// Follow a library change. A selected action that `macro_` no longer
    /// has is dropped, and an Else that no longer shows gives way to its
    /// action; edits of one that changed elsewhere stay.
    pub(super) fn refresh(&mut self, core: &Core, macro_: Option<MacroId>) {
        self.rebuild_rows(core, macro_);
        let Open {
            rows,
            selected,
            together,
            ..
        } = &mut self.open;
        let hidden = |node: &TreeNode| {
            matches!(node, TreeNode::Else(_)) && !rows.iter().any(|row| row.node == *node)
        };
        together.retain(|node| !hidden(node));
        if let Some(node) = selected.as_mut().filter(|node| hidden(node)) {
            *node = TreeNode::Action(node.owner());
        }
        let library = core.library.handle.library();
        let root = root_in(library, macro_);
        let gone = |id| root.is_none_or(|root| root.find_by_id(id).is_none());
        if self.selected().is_some_and(gone) {
            self.deselect(&core.report);
        }
        if self.open.draft.rebase(library) {
            if let Some(draft) = self.open.draft.get() {
                core.report.problems.lock().warning(
                    Path::action(draft.target().id()),
                    "This action changed elsewhere; your edits still apply on top of the new version",
                );
            }
        }
    }

    /// Mark the rows with the problems at their actions and on any field of
    /// them (I17), when those changed or the rows are new.
    pub(super) fn mark_problems(&mut self, core: &Core) {
        /// Mark the row at `pos` and every row below it, its Else and
        /// that one's included; what it is marked with.
        fn mark_row<'a>(
            rows: &mut [TreeRow],
            problems: &[(ActionId, &'a Problem)],
            pos: &mut usize,
        ) -> Vec<&'a Problem> {
            let index = *pos;
            *pos += 1;
            // An Else row has only what is below it: what is wrong
            // with its action is on the action's row.
            let action = rows[index].node.action();
            let mut here: Vec<_> = problems
                .iter()
                .filter(|(at, _)| Some(*at) == action)
                .map(|(_, problem)| *problem)
                .collect();
            rows[index].problem = ProblemMark::of(here.iter().copied());
            while rows.get(*pos).is_some_and(|row| rows[index].holds(row)) {
                here.extend(mark_row(rows, problems, pos));
            }
            rows[index].closed_problem = ProblemMark::of(here.iter().copied());
            here
        }
        let problems = core.report.problems.lock();
        let generation = Some(problems.generation());
        if self.open.marked == generation {
            return;
        }
        self.open.marked = generation;
        let Open {
            rows,
            saved,
            hidden_in,
            ..
        } = &mut self.open;
        let of_actions: Vec<(ActionId, &Problem)> = saved
            .iter()
            .chain(problems.iter())
            .filter_map(|problem| {
                let id = problem.scope.action_id()?;
                Some((hidden_in.get(&id).copied().unwrap_or(id), problem))
            })
            .collect();
        // The first row is the root, which holds all the others.
        if !rows.is_empty() {
            mark_row(rows, &of_actions, &mut 0);
        }
        drop(problems);
        self.search();
    }

    /// Find the rows that what is typed in the search asks for.
    pub(super) fn search(&mut self) {
        self.open.found = search::found(&self.open.rows, &self.open.query);
    }

    /// Show the whole tree again.
    fn end_search(&mut self) {
        self.open.query.clear();
        self.open.found = None;
    }

    /// Select several rows; the form stays on its row while that is one
    /// of them.
    pub(super) fn select(&mut self, rows: Vec<TreeNode>) {
        if !self.open.selected.is_some_and(|row| rows.contains(&row)) {
            self.open.selected = rows.first().copied();
        }
        self.open.together = rows;
    }

    /// The action whose form shows.
    pub(super) fn selected(&self) -> Option<ActionId> {
        self.open.selected.map(TreeNode::owner)
    }

    /// The row whose form shows.
    pub(super) fn selected_row(&self) -> Option<TreeNode> {
        self.open.selected
    }

    /// Every selected row, the form's first. The list counts only while it
    /// holds the form's row: whatever else selects a row selects it alone.
    pub(super) fn selection(&self) -> Vec<TreeNode> {
        let Some(form) = self.open.selected else {
            return Vec::new();
        };
        let mut rows = vec![form];
        if self.open.together.contains(&form) {
            let rest = self.open.together.iter().copied();
            rows.extend(rest.filter(|row| *row != form));
        }
        rows
    }

    pub(super) fn place(&self) -> Place {
        Place {
            selected: self.open.selected,
            together: self.open.together.clone(),
        }
    }

    /// Go back to `place`; a refresh follows.
    pub(super) fn go_to(&mut self, place: Place) {
        self.open.selected = place.selected;
        self.open.together = place.together;
    }

    /// Edit the selected action while its `view` shows; one the library no
    /// longer holds is not selected either.
    pub(super) fn sync_form(&mut self, core: &Core, view: bool) {
        if !view {
            self.close_form(&core.report);
            return;
        }
        let library = core.library.handle.library();
        let selected = self.selected();
        if !selected.is_some_and(|id| self.open.draft.open(library, id)) {
            self.deselect(&core.report);
        }
    }

    /// Drop the form's draft, and the problems of its edits.
    pub(super) fn close_form(&mut self, report: &Report) {
        if let Some(id) = self.open.draft.close() {
            self.forget_edits(report, id);
        }
    }

    /// Drop the problems of the edits to action `id`.
    fn forget_edits(&mut self, report: &Report, id: ActionId) {
        report.forget(&Path::action(id));
        if let Some(refused) = self.open.refused.take() {
            report.problems.lock().drop_reported(refused);
        }
    }

    /// Say at the field of action `id` that `error` is in why its edits
    /// cannot be saved.
    fn refuse(&mut self, report: &Report, id: ActionId, error: &ValidateError) {
        self.forget_edits(report, id);
        let refused = report.problems.lock().report(error_at(id, error));
        self.open.refused = Some(refused);
    }

    /// The selected action as its open form has it.
    pub(super) fn edited_action(&self) -> Option<&Action> {
        self.open.draft.get().map(|draft| &draft.value)
    }

    /// The action whose form shows: `default`, the action default being
    /// edited, else the selected one, as its open form has it.
    pub(super) fn form_on_show<'a>(&'a self, default: Option<&'a Action>) -> Option<&'a Action> {
        default.or_else(|| self.edited_action().filter(|_| self.form_open))
    }

    /// Edit the action in the open form; `change` says whether it did.
    /// Whether there was a form.
    pub(super) fn edit_open(&mut self, change: impl FnOnce(&mut Action) -> bool) -> bool {
        let Some(draft) = self.open.draft.get_mut() else {
            return false;
        };
        if change(&mut draft.value) {
            self.open.draft.measure();
        }
        true
    }

    /// Whether `path` is one of the form's fields. What it holds is checked
    /// then, and why it cannot be saved is reported.
    pub(super) fn edited(&mut self, core: &Core, macro_: Option<MacroId>, path: &Path) -> bool {
        if !path.segments().starts_with(ACTION_FORM) {
            return false;
        }
        if let Some(draft) = self.open.draft.get() {
            let id = draft.target().id();
            let macro_ = macro_in(core.library.handle.library(), macro_);
            match validate(&draft.value, macro_) {
                Ok(()) => self.forget_edits(&core.report, id),
                Err(error) => self.refuse(&core.report, id, &error),
            }
            self.open.draft.measure();
        }
        true
    }

    /// Show every hidden Else that holds `action`, so its row is in the tree,
    /// and end a search that leaves it out.
    pub(super) fn uncover(&mut self, core: &mut Core, macro_: MacroId, action: ActionId) {
        let row = TreeNode::Action(action);
        let found = self.open.found.as_ref();
        if found.is_some_and(|found| !found.iter().any(|found| found.node == row)) {
            self.end_search();
        }
        for _ in 0..32 {
            let hider = {
                let library = core.library.handle.library();
                let Some((_, found)) = library.macros().by_id(macro_) else {
                    return;
                };
                hidden_in(found).get(&action).copied()
            };
            let Some(hider) = hider else {
                return;
            };
            self.change_row(core, hider, RowChange::AddElse, false);
        }
    }

    /// Make `row`'s change to action `id`. It goes into the form while that
    /// is `shown` for the action (they save together), else it is one commit.
    pub(super) fn change_row(
        &mut self,
        core: &mut Core,
        id: ActionId,
        row: RowChange,
        shown: bool,
    ) {
        let change = |action: &mut Action| {
            match row {
                RowChange::AddElse => {
                    action.enable_else_folder();
                }
                RowChange::HideElse => {
                    action.disable_else_folder();
                }
                RowChange::ToggleDisabled => action.flags.disabled = !action.flags.disabled,
            }
            true
        };
        if self.selected() == Some(id) && shown && self.edit_open(change) {
            return;
        }
        core.update::<Action>(id, &Path::action(id), |action| {
            change(action);
        });
    }

    pub(super) fn save(&mut self, core: &mut Core, macro_: Option<MacroId>) {
        if !self.is_dirty() {
            return;
        }
        let Some(draft) = self.open.draft.get().cloned() else {
            return;
        };
        let id = draft.target().id();
        // Ordinary validation failures keep the draft for fixing.
        let macro_ = macro_in(core.library.handle.library(), macro_);
        if let Err(error) = validate(&draft.value, macro_) {
            self.refuse(&core.report, id, &error);
            return;
        }
        if self.open.draft.commit(core, draft, &Path::action(id)) {
            self.sync_form(core, true);
        }
    }

    /// Whether the form holds edits to save.
    pub(super) fn is_dirty(&self) -> bool {
        self.open.draft.is_dirty()
    }

    /// Whether the form is still the selected action's.
    pub(super) fn form_is_selected(&self) -> bool {
        self.open.draft.is_of(self.selected())
    }

    /// Whether `library` no longer holds the action being edited.
    pub(super) fn edits_gone_in(&self, library: &Library) -> bool {
        self.open.draft.is_gone_from(library)
    }

    /// The edited action in words, as a question names it.
    pub(super) fn describe_edits(&self) -> String {
        let name = self.edited_action().map(Action::display_name);
        format!("action “{}”", name.unwrap_or_default())
    }

    /// Whether `command` can act on the actions `path` stands for.
    pub(super) fn may(
        &self,
        path: &Path,
        command: Command,
        library: &Library,
        macro_: Option<MacroId>,
        gate: &Gate,
    ) -> bool {
        let any = || !self.actions_at(library, macro_, path).is_empty();
        match command {
            Command::Copy => any(),
            Command::Cut | Command::Delete => any() && gate.may_change(),
            Command::Move => self.nudge_at(library, macro_, path).is_some() && gate.may_change(),
            Command::Save => self.is_dirty() && gate.may_change(),
            Command::New
            | Command::Duplicate
            | Command::Rename
            | Command::ToggleFavorite
            | Command::ToggleHotkey
            | Command::Undo
            | Command::Redo
            | Command::RunMacro
            | Command::StopRun
            | Command::DismissWarnings => false,
        }
    }

    /// The actions a command at `path` acts on: every selected one when the
    /// path's row is selected, else that row's. Each brings what is inside
    /// it. An Else is none: it stays with its action.
    fn actions_at<'a>(
        &self,
        library: &'a Library,
        macro_: Option<MacroId>,
        path: &Path,
    ) -> Vec<&'a Action> {
        let row = TreeNode::at(path);
        let (Some(row), Some(root)) = (row, root_in(library, macro_)) else {
            return Vec::new();
        };
        let mut rows = self.selection();
        if !rows.contains(&row) {
            rows = vec![row];
        }
        outermost(root, &rows)
    }

    /// The keyboard move `path` names: an action plus a
    /// `Field("move-up")` / `Field("move-down")` segment, one place
    /// along its list. Actions of different lists do not move together.
    fn nudge_at(
        &self,
        library: &Library,
        macro_: Option<MacroId>,
        path: &Path,
    ) -> Option<TreeMove> {
        let up = path.has_field("move-up");
        if up == path.has_field("move-down") {
            return None;
        }
        let actions = self.actions_at(library, macro_, path);
        let ids: Vec<_> = actions.iter().map(|a| a.id).collect();
        let (sources, to, slot) = root_in(library, macro_)?.sibling_nudge_plan(&ids, up)?;
        Some(TreeMove { sources, to, slot })
    }

    /// Make the keyboard move `path` names.
    pub(super) fn nudge(&self, core: &mut Core, macro_: Option<MacroId>, path: &Path) {
        if let Some(moved) = self.nudge_at(core.library.handle.library(), macro_, path) {
            move_actions(core, &moved);
        }
    }

    /// Deleting the actions `path` stands for, and the question to ask
    /// first.
    pub(super) fn delete_ops(
        &self,
        library: &Library,
        macro_: Option<MacroId>,
        path: &Path,
    ) -> Option<(Vec<Op>, String)> {
        let actions = self.actions_at(library, macro_, path);
        let message = match actions[..] {
            [] => return None,
            [action] => format!("Delete action {}?", action.display_name()),
            _ => format!("Delete {} actions?", actions.len()),
        };
        let targets = actions.iter().map(|a| library.target::<kind::Action>(a.id));
        let ops: Option<Vec<Op>> = targets.map(|t| Some(Op::delete(t?))).collect();
        Some((ops?, message))
    }

    /// Put the actions at `path` on the clipboard as YAML, so they paste
    /// into any macro and read in any text field. Whether they are there.
    pub(super) fn copy(&self, core: &Core, macro_: Option<MacroId>, path: &Path) -> bool {
        let actions = self.actions_at(core.library.handle.library(), macro_, path);
        match sqyre_serialize::encode_actions(&actions) {
            Ok(text) => {
                core.cx.copy_text(text);
                true
            }
            Err(error) => {
                core.report
                    .error(path.clone(), format!("Could not copy: {error}"));
                false
            }
        }
    }

    /// Put the next paste where a new action goes while `row` alone is
    /// selected, or at the macro's end for none.
    pub(super) fn paste_at(&mut self, row: Option<TreeNode>) {
        self.open.paste_at = Some(PasteAt { row, due: false });
    }

    /// Forget where a paste goes once the frame it was due in is over.
    pub(super) fn poll_paste(&mut self) {
        self.open.paste_at.take_if(|at| at.due);
        if let Some(at) = &mut self.open.paste_at {
            at.due = true;
        }
    }

    /// Add the actions `text` holds to `macro_`, where the menu that asked
    /// for them says, else at the selected place.
    pub(super) fn paste(&mut self, core: &mut Core, macro_: MacroId, text: &str) {
        let by = match self.open.paste_at.take() {
            Some(at) => at.row.into_iter().collect(),
            None => self.selection(),
        };
        let scope = Path::macro_(macro_);
        let refused = match sqyre_serialize::decode_actions(text) {
            Ok(actions) if !actions.is_empty() => {
                let into = macro_in(core.library.handle.library(), Some(macro_));
                let mut checked = actions.iter();
                match checked.find_map(|action| validate(action, into).err()) {
                    Some(error) => format!("Could not paste: {error}"),
                    None => {
                        if self.insert(core, macro_, &by, Vec::new(), actions) {
                            core.report.forget(&scope);
                        }
                        return;
                    }
                }
            }
            _ => "The clipboard holds no actions".to_string(),
        };
        core.report.passing(scope, refused);
    }

    /// Where new actions go by the rows `by`, the form's first: into the one
    /// branch or Else, after the last action in its list, or at the macro's
    /// end when there is none.
    fn insert_place(root: &Action, by: &[TreeNode]) -> (TreeNodeRef, InsertSlot) {
        match outermost(root, by)[..] {
            [branch] if branch.is_branch() => (TreeNodeRef::Action(branch.id), InsertSlot::Last),
            [.., last] => (
                root.containing_list(last.id)
                    .unwrap_or(TreeNodeRef::Action(root.id)),
                InsertSlot::After(last.id),
            ),
            [] => {
                let row = by.first().copied();
                let branch = row.filter(|row| matches!(row, TreeNode::Else(_)));
                let list = branch.map_or(TreeNodeRef::Action(root.id), TreeNode::list);
                (list, InsertSlot::Last)
            }
        }
    }

    /// Add `actions` to `macro_` at the place the rows `by` say, in order,
    /// and select them. One commit, `first` done before them in it. Whether it landed.
    pub(super) fn insert(
        &mut self,
        core: &mut Core,
        macro_: MacroId,
        by: &[TreeNode],
        first: Vec<Op>,
        mut actions: Vec<Action>,
    ) -> bool {
        let Some(root) = root_in(core.library.handle.library(), Some(macro_)) else {
            return false;
        };
        let (parent, slot) = Self::insert_place(root, by);
        let before = action_ids(root);
        // Each lands right after the same action, so the last goes first.
        if matches!(slot, InsertSlot::After(_)) {
            actions.reverse();
        }
        let mut ops = first;
        ops.extend(
            actions
                .into_iter()
                .map(|action| Op::create::<Action>(InTree { parent, slot }, action)),
        );
        let landed = core.commit(ops, &Path::macro_(macro_));
        if landed {
            // It may not find them.
            self.end_search();
            self.select_created(core.library.handle.library(), macro_, &before);
        }
        landed
    }

    /// Select what a commit added to `macro_`, whose actions were `before`:
    /// the commit gives each its own identity.
    fn select_created(&mut self, library: &Library, macro_: MacroId, before: &[ActionId]) {
        let Some(root) = root_in(library, Some(macro_)) else {
            return;
        };
        let mut made = action_ids(root);
        made.retain(|id| !before.contains(id));
        let made = root
            .outermost(&made)
            .into_iter()
            .map(|a| TreeNode::Action(a.id));
        self.select(made.collect());
    }

    /// Unknown-variable warnings on the fields of the macro's actions
    /// (fields.md: shown on the field, never blocking a
    /// save), synced like the settings problems: those of the saved
    /// actions were found when the macro was last checked, and only the
    /// action with unsaved edits is checked here. Runs on commits and
    /// intent batches, never per frame.
    pub(super) fn warn_unknown_variables(&self, core: &mut Core, macro_: Option<MacroId>) {
        let mut desired: Vec<(Path, String)> = Vec::new();
        let library = core.library.handle.library();
        if let Some((id, macro_)) = macro_.zip(macro_in(library, macro_)) {
            let edited = self.edited_action().filter(|_| self.is_dirty());
            let edited = edited.zip(self.selected());
            let mut warn = |id, warning: &FieldWarning| {
                let Problem { scope, message, .. } = warning_at(id, warning);
                desired.push((scope, message));
            };
            let saved = library.action_findings(id).map(|found| &found.warnings);
            for (id, warning) in saved.into_iter().flatten() {
                if edited.is_none_or(|(_, edited)| edited != *id) {
                    warn(*id, warning);
                }
            }
            if let Some((action, id)) = edited {
                for warning in VariableWarnings::new(macro_).of_action(action) {
                    warn(id, &warning);
                }
            }
        }
        core.report.sync_variables(desired);
    }

    /// Give the form what is wrong with its action, for its fields to mark:
    /// as it is saved, or as the edits not saved yet have it. Runs on
    /// commits and intent batches, never per frame.
    pub(super) fn check_form(&self, core: &mut Core, macro_: Option<MacroId>) {
        let found = match (
            self.selected(),
            macro_in(core.library.handle.library(), macro_),
        ) {
            (Some(id), Some(macro_)) => match self.edited_action().filter(|_| self.is_dirty()) {
                Some(edited) => {
                    let error = validate_action(edited, Some(macro_)).err();
                    let error = error.map(|error| error_at(id, &error));
                    let warnings = VariableWarnings::new(macro_).of_action(edited);
                    let warnings = warnings.iter().map(|warning| warning_at(id, warning));
                    let ocr = &*core.platform.adapters.ocr;
                    let found = error.into_iter().chain(warnings);
                    found.chain(cannot_read(ocr, edited)).collect()
                }
                None => {
                    let of_form = |problem: &&Problem| problem.scope.action_id() == Some(id);
                    self.open.saved.iter().filter(of_form).cloned().collect()
                }
            },
            _ => Vec::new(),
        };
        core.cx.set_form_problems(found);
    }

    /// Give the open form's fields what they offer and show of the library:
    /// the macro's variable names and an Image Search's items in their
    /// groups. `default` is the action default being edited, when one is.
    /// Runs at commits and intent batches, never per frame.
    pub(super) fn sync_fields(
        &self,
        core: &mut Core,
        macro_: Option<MacroId>,
        default: Option<&Action>,
    ) {
        let library = core.library.handle.library();
        let macro_named = |collect: fn(&Macro) -> KnownVariableNames| {
            let known = macro_in(library, macro_).map(collect);
            known.as_ref().map(spellings).unwrap_or_default()
        };
        let names = macro_named(sqyre_domain::collect_known_variable_names);
        let for_references = macro_named(sqyre_domain::reference_variable_names);
        // From the form where one is open, else the saved action.
        let form = default.or_else(|| self.edited_action());
        let saved = || root_in(library, macro_)?.find_by_id(self.selected()?);
        let groups = |action: &Action| match &action.kind {
            ActionKind::ImageSearch(search) => Some(target_groups(search, &core.library)),
            _ => None,
        };
        let groups = form.and_then(groups).or_else(|| groups(saved()?));
        core.cx.set_variable_names(names, for_references);
        core.cx.set_target_groups(groups.unwrap_or_default());
    }

    /// The tree's rows under their search, the selected ones, and the form
    /// beside it.
    pub(super) fn view(
        &mut self,
    ) -> (
        &[TreeRow],
        TreeSearchView<'_>,
        Vec<TreeNode>,
        ActionFormView<'_>,
    ) {
        let selection = self.selection();
        let dirty = self.is_dirty();
        let selected = self.selected_row();
        let row = self.open.rows.iter().find(|row| Some(row.node) == selected);
        let form = ActionFormView {
            action_id: self.selected(),
            icon: row.map(|row| row.icon.clone()),
            draft: self.open.draft.get_mut(),
            dirty,
        };
        let search = TreeSearchView {
            searched: self.open.found.is_some(),
            query: &mut self.open.query,
            names: &self.open.names,
        };
        let rows = self.open.found.as_ref().unwrap_or(&self.open.rows);
        (rows, search, selection, form)
    }
}

/// Commit a completed tree drag or keyboard move as one move.
pub(super) fn move_actions(core: &mut Core, moved: &TreeMove) {
    let library = core.library.handle.library();
    let targets: Option<Vec<_>> = moved
        .sources
        .iter()
        .map(|id| library.target::<kind::Action>(*id))
        .collect();
    let (Some(targets), Some(first)) = (targets, moved.sources.first()) else {
        return;
    };
    let op = Op::move_actions(&targets, moved.to, moved.slot);
    core.commit(vec![op], &Path::action(*first));
}

/// The spellings of `known`, in name order, for `{variable}`/`@` completion
/// and the Items picker (`fields.md`).
fn spellings(known: &KnownVariableNames) -> Vec<String> {
    let mut names: Vec<String> = known.iter().map(|name| name.as_str().to_string()).collect();
    names.sort_by_key(|name| NameKey::of(name));
    names
}
