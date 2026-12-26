//! The action tree and the selected action's form: its rows and selection,
//! the action's draft, inserting and moving actions, and the variable names
//! their fields use.

#[cfg(test)]
mod tests;

mod targets;

pub(crate) use targets::target_groups;

use sqyre_domain::{kind, Action, ActionKind, EntityId, InsertSlot, Macro, NameKey, TreeNodeRef};
use sqyre_persist::{InTree, Library, Op};
use sqyre_ui::{Command, Path, Problem, ProblemMark, Problems, Segment, TreeMove, TreeRow};
use sqyre_validate::{ValidateError, WarningSeg};

use super::{macro_in, MacroId};
use crate::core::{Core, Report};
use crate::draft_slot::DraftSlot;
use crate::forms::ACTION_FORM;
use crate::gate::Gate;
use crate::view::macros::ActionFormView;

type ActionId = EntityId<kind::Action>;

/// The action tree and the form of its selected action. Which macro is
/// selected is told to it.
#[derive(Default)]
pub(super) struct Actions {
    open: Open,
}

/// What belongs to the loaded library; a reload starts it anew.
#[derive(Default)]
struct Open {
    /// The action whose form shows.
    selected: Option<ActionId>,
    /// The actions last selected together, which count while the form's is
    /// one of them.
    together: Vec<ActionId>,
    /// The selected action being edited, while its form shows.
    draft: DraftSlot<Action>,
    /// The macro's tree, listed again when it changes.
    rows: Vec<TreeRow>,
    /// The problems generation the marks of `rows` are from, once they
    /// have any.
    marked: Option<u64>,
}

/// What is selected in the tree, to come back to.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Place {
    selected: Option<ActionId>,
    together: Vec<ActionId>,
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

/// The root of `macro_`, its first action.
fn root_in(library: &Library, macro_: Option<MacroId>) -> Option<&Action> {
    macro_in(library, macro_).map(|macro_| &macro_.root)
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
        self.open.marked = None;
    }

    /// Follow a library change. A selected action that `macro_` no longer
    /// has is dropped; edits of one that changed elsewhere stay.
    pub(super) fn refresh(&mut self, core: &Core, macro_: Option<MacroId>) {
        self.rebuild_rows(core, macro_);
        let library = core.library.handle.library();
        let root = root_in(library, macro_);
        let gone = |id| root.is_none_or(|root| root.find_by_id(id).is_none());
        if self.open.selected.is_some_and(gone) {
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

    /// Mark the rows with the problems at their actions and below them
    /// (I17), when those changed or the rows are new.
    pub(super) fn mark_problems(&mut self, core: &Core) {
        fn rollup<'a>(
            rows: &mut [TreeRow],
            problems: &'a Problems,
            pos: &mut usize,
            depth: usize,
        ) -> Vec<&'a Problem> {
            let mut all = Vec::new();
            while *pos < rows.len() && rows[*pos].depth == depth {
                let index = *pos;
                *pos += 1;
                let own = Path::action(rows[index].node.owner());
                let mut here: Vec<_> = problems.iter().filter(|p| p.scope == own).collect();
                if *pos < rows.len() && rows[*pos].depth > depth {
                    here.extend(rollup(rows, problems, pos, rows[*pos].depth));
                }
                rows[index].problem = ProblemMark::of(here.iter().copied());
                all.extend(here);
            }
            all
        }
        let problems = core.report.problems.lock();
        let generation = Some(problems.generation());
        if self.open.marked == generation {
            return;
        }
        self.open.marked = generation;
        if let Some(depth) = self.open.rows.first().map(|row| row.depth) {
            rollup(&mut self.open.rows, &problems, &mut 0, depth);
        }
    }

    /// Select several actions; the form stays on its action while that
    /// is one of them.
    pub(super) fn select(&mut self, ids: Vec<ActionId>) {
        if !self.open.selected.is_some_and(|id| ids.contains(&id)) {
            self.open.selected = ids.first().copied();
        }
        self.open.together = ids;
    }

    /// The action whose form shows.
    pub(super) fn selected(&self) -> Option<ActionId> {
        self.open.selected
    }

    /// Every selected action, the form's first. The list counts only
    /// while it holds the form's action: whatever else selects an action
    /// selects it alone.
    fn selection(&self) -> Vec<ActionId> {
        let Some(form) = self.open.selected else {
            return Vec::new();
        };
        let mut ids = vec![form];
        if self.open.together.contains(&form) {
            let rest = self.open.together.iter().copied();
            ids.extend(rest.filter(|id| *id != form));
        }
        ids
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

    /// Edit the selected action while its form is `shown`; one the library
    /// no longer holds is not selected either.
    pub(super) fn sync_form(&mut self, core: &Core, shown: bool) {
        if !shown {
            self.close_form(&core.report);
            return;
        }
        let library = core.library.handle.library();
        let open = &mut self.open;
        if !open.selected.is_some_and(|id| open.draft.open(library, id)) {
            self.deselect(&core.report);
        }
    }

    /// Drop the form's draft, and the problems of its edits.
    pub(super) fn close_form(&mut self, report: &Report) {
        if let Some(id) = self.open.draft.close() {
            report.forget(&Path::action(id));
        }
    }

    /// The selected action as its open form has it.
    pub(super) fn edited_action(&self) -> Option<&Action> {
        self.open.draft.get().map(|draft| &draft.value)
    }

    /// The action whose form shows: `default`, the action default being
    /// edited, else the selected one, as its open form has it.
    pub(super) fn form_on_show<'a>(&'a self, default: Option<&'a Action>) -> Option<&'a Action> {
        default.or_else(|| self.edited_action())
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
            let scope = Path::action(draft.target().id());
            core.report.forget(&scope);
            let macro_ = macro_in(core.library.handle.library(), macro_);
            if let Err(error) = validate(&draft.value, macro_) {
                core.report.error(scope, error.to_string());
            }
            self.open.draft.measure();
        }
        true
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
        if self.open.selected == Some(id) && shown && self.edit_open(change) {
            return;
        }
        let library = core.library.handle.library();
        let target = library.target::<kind::Action>(id);
        if let Some(mut draft) = target.and_then(|target| library.draft::<Action>(target)) {
            change(&mut draft.value);
            core.commit(vec![Op::update(draft)], &Path::action(id));
        }
    }

    pub(super) fn save(&mut self, core: &mut Core, macro_: Option<MacroId>) {
        if !self.is_dirty() {
            return;
        }
        let Some(draft) = self.open.draft.get().cloned() else {
            return;
        };
        let scope = Path::action(draft.target().id());
        // Ordinary validation failures keep the draft for fixing.
        let macro_ = macro_in(core.library.handle.library(), macro_);
        if let Err(error) = validate(&draft.value, macro_) {
            core.report.error(scope, error.to_string());
            return;
        }
        if core.commit(vec![Op::update(draft)], &scope) {
            core.report.forget(&scope);
            self.open.draft.clear();
            self.sync_form(core, true);
        }
    }

    /// Whether the form holds edits to save.
    pub(super) fn is_dirty(&self) -> bool {
        self.open.draft.is_dirty()
    }

    /// Whether the form is still the selected action's.
    pub(super) fn form_is_selected(&self) -> bool {
        self.open.draft.is_of(self.open.selected)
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
            | Command::Undo
            | Command::Redo
            | Command::RunMacro
            | Command::StopRun
            | Command::DismissWarnings => false,
        }
    }

    /// The actions a command at `path` acts on: the whole selection when
    /// the path's action is in it, else that action. Each brings what is
    /// inside it.
    fn actions_at<'a>(
        &self,
        library: &'a Library,
        macro_: Option<MacroId>,
        path: &Path,
    ) -> Vec<&'a Action> {
        let id = path.action_id();
        let (Some(id), Some(root)) = (id, root_in(library, macro_)) else {
            return Vec::new();
        };
        let mut ids = self.selection();
        if !ids.contains(&id) {
            ids = vec![id];
        }
        root.outermost(&ids)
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

    /// Add the actions `text` holds at the selected place of `macro_`.
    pub(super) fn paste(&mut self, core: &mut Core, macro_: MacroId, text: &str) {
        let scope = Path::macro_(macro_);
        let refused = match sqyre_serialize::decode_actions(text) {
            Ok(actions) if !actions.is_empty() => {
                let into = macro_in(core.library.handle.library(), Some(macro_));
                let mut checked = actions.iter();
                match checked.find_map(|action| validate(action, into).err()) {
                    Some(error) => format!("Could not paste: {error}"),
                    None => {
                        if self.insert(core, macro_, Vec::new(), actions) {
                            core.report.forget(&scope);
                        }
                        return;
                    }
                }
            }
            _ => "The clipboard holds no actions".to_string(),
        };
        core.report.error(scope, refused);
    }

    /// Where new actions go: into the selected branch, after the last
    /// selected action in its list, or at the macro's end when nothing
    /// is selected.
    fn insert_place(&self, root: &Action) -> (TreeNodeRef, InsertSlot) {
        let selected = root.outermost(&self.selection());
        match selected[..] {
            [branch] if branch.is_branch() => (TreeNodeRef::Action(branch.id), InsertSlot::Last),
            [.., last] => (
                root.containing_list(last.id)
                    .unwrap_or(TreeNodeRef::Action(root.id)),
                InsertSlot::After(last.id),
            ),
            [] => (TreeNodeRef::Action(root.id), InsertSlot::Last),
        }
    }

    /// Add `actions` to `macro_` at the selected place, in order, and select
    /// them. One commit, `first` done before them in it. Whether it landed.
    pub(super) fn insert(
        &mut self,
        core: &mut Core,
        macro_: MacroId,
        first: Vec<Op>,
        mut actions: Vec<Action>,
    ) -> bool {
        let Some(root) = root_in(core.library.handle.library(), Some(macro_)) else {
            return false;
        };
        let (parent, slot) = self.insert_place(root);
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
        let made = root.outermost(&made).iter().map(|a| a.id).collect();
        self.select(made);
    }

    /// Unknown-variable warnings on the fields of the macro's actions
    /// (fields.md: shown on the field, never blocking a
    /// save), synced like the settings problems: the desired set
    /// comes from the selected action's draft where there is one
    /// and from the saved tree elsewhere, diffed against what was
    /// reported. Runs on commits and intent batches, never per
    /// frame.
    pub(super) fn warn_unknown_variables(&self, core: &mut Core, macro_: Option<MacroId>) {
        let mut desired: Vec<(Path, String)> = Vec::new();
        if let Some(macro_) = macro_in(core.library.handle.library(), macro_) {
            macro_.root.walk(&mut |action| {
                let edited = self.edited_action();
                let edited = edited.filter(|_| Some(action.id) == self.open.selected);
                let value = edited.unwrap_or(action);
                for warning in sqyre_validate::action_unknown_variable_warnings(value, macro_) {
                    let mut path = Path::action(action.id);
                    for seg in warning.path {
                        path = path.child(match seg {
                            WarningSeg::Field(key) => Segment::Field(key),
                            WarningSeg::Row(index) => Segment::Index(index),
                        });
                    }
                    desired.push((path, warning.unknown.to_string()));
                }
            });
        }
        core.report.sync_variables(desired);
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
        let names = macro_in(library, macro_).map(variable_names);
        // From the form where one shows, else the saved action.
        let form = self.form_on_show(default);
        let saved = || root_in(library, macro_)?.find_by_id(self.open.selected?);
        let groups = |action: &Action| match &action.kind {
            ActionKind::ImageSearch(search) => Some(target_groups(search, &core.library)),
            _ => None,
        };
        let groups = form.and_then(groups).or_else(|| groups(saved()?));
        core.cx.set_variable_names(names.unwrap_or_default());
        core.cx.set_target_groups(groups.unwrap_or_default());
    }

    /// The tree's rows, its selected actions, and the form beside it.
    pub(super) fn view(&mut self) -> (&[TreeRow], Vec<ActionId>, ActionFormView<'_>) {
        let selection = self.selection();
        let dirty = self.is_dirty();
        let form = ActionFormView {
            action_id: self.open.selected,
            draft: self.open.draft.get_mut(),
            dirty,
        };
        (&self.open.rows, selection, form)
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

/// The known variable spellings of `macro_`, for `{variable}`/`@`
/// completion (`fields.md`): declared and bound names in name order, from
/// the one collection in domain.
fn variable_names(macro_: &Macro) -> Vec<String> {
    let known = sqyre_domain::collect_known_variable_names(macro_);
    let mut names: Vec<String> = known.iter().map(|name| name.as_str().to_string()).collect();
    names.sort_by_key(|name| NameKey::of(name));
    names
}
