//! The action tree and the selected action's form: its draft, its reference
//! picker, inserting and moving actions, and the variable names their
//! fields use.

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, Action, ActionType, EntityId};
use sqyre_persist::Op;
use sqyre_ui::{Command, Intent, Path, Segment};
use sqyre_validate::{ValidateError, WarningSeg};

use crate::field_path::ref_field_at;
use crate::settings::action_defaults::new_action;
use crate::unsaved::Then;
use crate::{view, SqyreApp};

/// The reference field whose picker is open in the right panel
/// (`shell.md`): the action it belongs to, its field segments
/// below that action's form (`Field`/`Index` walk segments), and
/// its full walk path (the intents a pick or close arrives on).
#[derive(Clone)]
pub(crate) struct RefPicker {
    pub(crate) action: EntityId<kind::Action>,
    pub(crate) segments: Vec<Segment>,
    pub(crate) path: Path,
}

/// `root` and every action under it, in tree order.
pub(crate) fn action_ids(root: &Action) -> Vec<EntityId<kind::Action>> {
    let mut ids = Vec::new();
    root.walk(&mut |action| ids.push(action.id));
    ids
}

impl SqyreApp {
    /// The picker view for the open reference field, when it
    /// still resolves in the action's form (`shell.md`).
    pub(crate) fn ref_picker_view(&mut self) -> Option<view::macros::RefPickerView> {
        use sqyre_ui::ViewCx as _;
        let picker = self.ref_picker.clone()?;
        let action = self.form_action()?;
        if action.id != picker.action {
            self.ref_picker = None;
            return None;
        }
        let (kind, label, current) = ref_field_at(&action.kind, &picker.segments)?;
        let options = self.core.cx.ref_options(kind);
        Some(view::macros::RefPickerView {
            label,
            current,
            options,
            path: picker.path,
        })
    }

    /// Show or hide one action's Else branch (`action-tree.md`):
    /// on its draft while its form shows (they save together),
    /// else as one commit.
    pub(crate) fn set_else_visible(&mut self, id: EntityId<kind::Action>, visible: bool) {
        if self.selected_action == Some(id) && self.action_form_shown() {
            if let Some(draft) = self.draft.get_mut() {
                let _changed = if visible {
                    draft.value.enable_else_folder()
                } else {
                    draft.value.disable_else_folder()
                };
                self.draft.measure();
                return;
            }
        }
        let library = self.core.library.handle.library();
        let Some(target) = library.target::<kind::Action>(id) else {
            return;
        };
        let Some(mut draft) = library.draft::<Action>(target) else {
            return;
        };
        if visible {
            draft.value.enable_else_folder();
        } else {
            draft.value.disable_else_folder();
        }
        self.core.commit(vec![Op::update(draft)], &Path::action(id));
    }

    /// Flip one action's Disabled flag (`action-tree.md`), on its
    /// draft while its form shows, else as one commit.
    pub(crate) fn toggle_action_disabled(&mut self, id: EntityId<kind::Action>) {
        if self.selected_action == Some(id) && self.action_form_shown() {
            if let Some(draft) = self.draft.get_mut() {
                draft.value.flags.disabled = !draft.value.flags.disabled;
                self.draft.measure();
                return;
            }
        }
        let library = self.core.library.handle.library();
        let Some(target) = library.target::<kind::Action>(id) else {
            return;
        };
        let Some(mut draft) = library.draft::<Action>(target) else {
            return;
        };
        draft.value.flags.disabled = !draft.value.flags.disabled;
        self.core.commit(vec![Op::update(draft)], &Path::action(id));
    }

    /// Open the selected action for editing; one the library no longer
    /// holds is not selected either.
    pub(crate) fn ensure_draft(&mut self) {
        let opened = self
            .selected_action
            .is_some_and(|id| self.draft.open(self.core.library.handle.library(), id));
        if !opened {
            self.close_action_draft();
            self.selected_action = None;
        }
    }

    pub(crate) fn validate_draft_value(&self, value: &Action) -> Result<(), ValidateError> {
        let macro_ = self
            .macros
            .selected()
            .and_then(|id| self.core.library.handle.library().macros().by_id(id))
            .map(|(_, macro_)| macro_);
        sqyre_validate::validate_action_tree_persist(value, macro_)
    }

    pub(crate) fn save_draft(&mut self) {
        if !self.draft.is_dirty() {
            return;
        }
        let Some(draft) = self.draft.get().cloned() else {
            return;
        };
        let scope = Path::action(draft.target().id());
        // Ordinary validation failures keep the draft for fixing.
        if let Err(error) = self.validate_draft_value(&draft.value) {
            self.core.report.error(scope, error.to_string());
            return;
        }
        if self.core.commit(vec![Op::update(draft)], &scope) {
            self.core.report.forget(&scope);
            self.draft.clear();
            self.ensure_draft();
        }
    }

    /// The selected macro's root.
    pub(crate) fn selected_root(&self) -> Option<&Action> {
        let library = self.core.library.handle.library();
        let (_, macro_) = library.macros().by_id(self.macros.selected()?)?;
        Some(&macro_.root)
    }

    /// Select several actions; the form stays on its action while that
    /// is one of them.
    pub(crate) fn select_actions(&mut self, ids: Vec<EntityId<kind::Action>>) {
        if !self.selected_action.is_some_and(|id| ids.contains(&id)) {
            self.selected_action = ids.first().copied();
        }
        self.selected_actions = ids;
    }

    /// Every selected action, the form's first. The list counts only
    /// while it holds the form's action: whatever else selects an action
    /// selects it alone.
    pub(crate) fn tree_selection(&self) -> Vec<EntityId<kind::Action>> {
        let Some(form) = self.selected_action else {
            return Vec::new();
        };
        let mut ids = vec![form];
        if self.selected_actions.contains(&form) {
            let rest = self.selected_actions.iter().copied();
            ids.extend(rest.filter(|id| *id != form));
        }
        ids
    }

    /// The actions a command at `path` acts on: the whole selection when
    /// the path's action is in it, else that action. Each brings what is
    /// inside it.
    pub(crate) fn actions_at(&self, path: &Path) -> Vec<&Action> {
        let id = path.action_id();
        let (Some(id), Some(root)) = (id, self.selected_root()) else {
            return Vec::new();
        };
        let mut ids = self.tree_selection();
        if !ids.contains(&id) {
            ids = vec![id];
        }
        root.outermost(&ids)
    }

    /// The keyboard move `path` names: an action plus a
    /// `Field("move-up")` / `Field("move-down")` segment, one place
    /// along its list. Actions of different lists do not move together.
    pub(crate) fn keyboard_move(&self, path: &Path) -> Option<sqyre_ui::TreeMove> {
        let up = path.has_field("move-up");
        if up == path.has_field("move-down") {
            return None;
        }
        let ids: Vec<_> = self.actions_at(path).iter().map(|a| a.id).collect();
        let (sources, to, slot) = self.selected_root()?.sibling_nudge_plan(&ids, up)?;
        Some(sqyre_ui::TreeMove { sources, to, slot })
    }

    /// Where new actions go: into the selected branch, after the last
    /// selected action in its list, or at the macro's end when nothing
    /// is selected.
    fn insert_place(&self, root: &Action) -> (sqyre_domain::TreeNodeRef, sqyre_domain::InsertSlot) {
        use sqyre_domain::{InsertSlot, TreeNodeRef};
        let selected = root.outermost(&self.tree_selection());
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

    /// Add `actions` at the selected place, in order, and select them.
    /// One commit, `first` done before them in it. Whether it landed.
    pub(crate) fn insert_actions(&mut self, first: Vec<Op>, mut actions: Vec<Action>) -> bool {
        let (Some(macro_id), Some(root)) = (self.macros.selected(), self.selected_root()) else {
            return false;
        };
        let (parent, slot) = self.insert_place(root);
        let before = action_ids(root);
        // Each lands right after the same action, so the last goes first.
        if matches!(slot, sqyre_domain::InsertSlot::After(_)) {
            actions.reverse();
        }
        let mut ops = first;
        ops.extend(
            actions
                .into_iter()
                .map(|action| Op::create::<Action>(sqyre_persist::InTree { parent, slot }, action)),
        );
        let landed = self.core.commit(ops, &Path::macro_(macro_id));
        if landed {
            self.select_created(&before);
        }
        landed
    }

    /// Insert a new action of `action_type` at the selected place, as its
    /// saved default or blank. One commit; the new action is selected.
    pub(crate) fn insert_action(&mut self, action_type: ActionType) {
        let action = new_action(&self.core, action_type);
        if self.insert_actions(Vec::new(), vec![action]) {
            self.macros.close_popup();
        }
    }

    /// Select what a commit added to the selected macro, whose actions
    /// were `before`: the commit gives each its own identity.
    fn select_created(&mut self, before: &[EntityId<kind::Action>]) {
        let Some(root) = self.selected_root() else {
            return;
        };
        let mut made = action_ids(root);
        made.retain(|id| !before.contains(id));
        let made = root.outermost(&made).iter().map(|a| a.id).collect();
        self.select_actions(made);
    }

    /// Commit a completed tree drag or keyboard move as one move.
    pub(crate) fn move_actions(&mut self, moved: sqyre_ui::TreeMove) {
        let library = self.core.library.handle.library();
        let targets: Option<Vec<_>> = moved
            .sources
            .iter()
            .map(|id| library.target::<kind::Action>(*id))
            .collect();
        let (Some(targets), Some(first)) = (targets, moved.sources.first()) else {
            return;
        };
        let scope = Path::action(*first);
        let op = Op::move_actions(&targets, moved.to, moved.slot);
        self.core.commit(vec![op], &scope);
    }

    /// Put the actions at `path` on the clipboard as YAML, so they paste
    /// into any macro and read in any text field. Whether they are there.
    pub(crate) fn copy_actions(&mut self, path: &Path) -> bool {
        match sqyre_serialize::encode_actions(&self.actions_at(path)) {
            Ok(text) => {
                self.core.cx.copy_text(text);
                true
            }
            Err(error) => {
                self.core
                    .report
                    .error(path.clone(), format!("Could not copy: {error}"));
                false
            }
        }
    }

    /// Copy, then delete without asking: the clipboard has them, and
    /// undo brings them back.
    pub(crate) fn cut_actions(&mut self, path: &Path) {
        let Some((ops, _)) = self.delete_ops_for(path) else {
            return;
        };
        let lost = self.lost_to(ops.clone());
        let cut = Intent::Run(path.clone(), Command::Cut);
        if !self.ask_first(lost, Then::Do(cut)) && self.copy_actions(path) {
            self.core.commit(ops, path);
        }
    }

    /// Add the actions `text` holds at the selected place.
    pub(crate) fn paste_actions(&mut self, text: &str) {
        let Some(macro_id) = self.macros.selected() else {
            return;
        };
        if !self.gate().may_change() {
            return;
        }
        let scope = Path::macro_(macro_id);
        let refused = match sqyre_serialize::decode_actions(text) {
            Ok(actions) if !actions.is_empty() => {
                let invalid = actions
                    .iter()
                    .find_map(|action| self.validate_draft_value(action).err());
                match invalid {
                    Some(error) => format!("Could not paste: {error}"),
                    None => {
                        if self.insert_actions(Vec::new(), actions) {
                            self.core.report.forget(&scope);
                        }
                        return;
                    }
                }
            }
            _ => "The clipboard holds no actions".to_string(),
        };
        self.core.report.error(scope, refused);
    }

    /// The selected macro's known variable spellings, for
    /// `{variable}`/`@` completion (`fields.md`): declared and
    /// bound names in name order, from the one collection in
    /// domain. Runs at commits and intent batches, never per
    /// frame.
    pub(crate) fn sync_variable_names(&mut self) {
        let names = match self
            .macros
            .selected()
            .and_then(|id| self.core.library.handle.library().macros().by_id(id))
        {
            Some((_, macro_)) => {
                let known = sqyre_domain::collect_known_variable_names(macro_);
                let mut names: Vec<String> =
                    known.iter().map(|name| name.as_str().to_string()).collect();
                names.sort_by(|a, b| {
                    sqyre_domain::NameKey::of(a).cmp(&sqyre_domain::NameKey::of(b))
                });
                names
            }
            None => Vec::new(),
        };
        self.core.cx.set_variable_names(names);
    }

    /// Unknown-variable warnings on the selected macro's action
    /// fields (fields.md: shown on the field, never blocking a
    /// save), synced like the settings problems: the desired set
    /// comes from the selected action's draft where there is one
    /// and from the saved tree elsewhere, diffed against what was
    /// reported. Runs on commits and intent batches, never per
    /// frame.
    pub(crate) fn sync_unknown_variable_warnings(&mut self) {
        let desired: Vec<(Path, String)> = match self.macros.selected() {
            None => Vec::new(),
            Some(macro_id) => {
                let library = self.core.library.handle.library();
                match library.macros().by_id(macro_id) {
                    None => Vec::new(),
                    Some((_, macro_)) => {
                        let selected_action = self.selected_action;
                        let draft_value = self.draft.get().map(|draft| &draft.value);
                        let mut desired = Vec::new();
                        macro_.root.walk(&mut |action| {
                            let value = if Some(action.id) == selected_action {
                                draft_value.unwrap_or(action)
                            } else {
                                action
                            };
                            let warnings =
                                sqyre_validate::action_unknown_variable_warnings(value, macro_);
                            for warning in warnings {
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
                        desired
                    }
                }
            }
        };
        self.core.report.sync_variables(desired);
    }
}
