//! The action tree and the selected action's form: its draft, its reference
//! picker, and inserting and moving actions.

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, Action, ActionType, EntityId, FieldMut, Visit as _};
use sqyre_persist::Op;
use sqyre_ui::{Path, Segment};
use sqyre_validate::ValidateError;

use crate::field_path::ref_field_at;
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
    /// still resolves in the selected action's draft (`shell.md`).
    pub(crate) fn ref_picker_view(&mut self) -> Option<view::macros::RefPickerView> {
        use sqyre_ui::ViewCx as _;
        let picker = self.ref_picker.clone()?;
        if Some(picker.action) != self.selected_action {
            self.ref_picker = None;
            return None;
        }
        let resolved = {
            let draft = self.draft.get()?;
            ref_field_at(&draft.value.kind, &picker.segments)
        };
        let (kind, label, current) = resolved?;
        let options = self.core.cx.ref_options(kind);
        Some(view::macros::RefPickerView {
            label,
            current,
            options,
            path: picker.path,
        })
    }

    /// Show or hide one action's Else branch (`action-tree.md`):
    /// on its draft when it has unsaved edits (they save together),
    /// else as one commit.
    pub(crate) fn set_else_visible(&mut self, id: EntityId<kind::Action>, visible: bool) {
        if self.selected_action == Some(id) {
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
    /// draft when it has one, else as one commit.
    pub(crate) fn toggle_action_disabled(&mut self, id: EntityId<kind::Action>) {
        if self.selected_action == Some(id) {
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
            self.draft.clear();
            self.selected_action = None;
        }
    }

    pub(crate) fn validate_draft_value(&self, value: &Action) -> Result<(), ValidateError> {
        let macro_ = self
            .selected_macro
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
            self.core.report.problems.lock().retain_not_at(&scope);
            self.draft.clear();
            self.ensure_draft();
        }
    }

    /// The selected macro's root.
    pub(crate) fn selected_root(&self) -> Option<&Action> {
        let library = self.core.library.handle.library();
        let (_, macro_) = library.macros().by_id(self.selected_macro?)?;
        Some(&macro_.root)
    }

    /// Select several actions; the form stays on its action while that
    /// is one of them.
    pub(crate) fn select_actions(&mut self, ids: Vec<EntityId<kind::Action>>) {
        if !self.selected_action.is_some_and(|id| ids.contains(&id)) {
            self.selected_action = ids.first().copied();
            self.draft.clear();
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
        let id = path.segments().iter().find_map(|segment| match segment {
            Segment::Action(id) => Some(*id),
            _ => None,
        });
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
        let has = |name: &'static str| path.segments().contains(&Segment::Field(name));
        let up = has("move-up");
        if up == has("move-down") {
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
        let (Some(macro_id), Some(root)) = (self.selected_macro, self.selected_root()) else {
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
        let action = self.new_action(action_type);
        if self.insert_actions(Vec::new(), vec![action]) {
            self.tree_popup = None;
        }
    }

    /// What Add action adds. A saved default that cannot be read is
    /// reported and left; the action is blank then.
    fn new_action(&mut self, action_type: ActionType) -> Action {
        let blank = Action::blank(action_type);
        let saved = &self.core.settings.value.runtime.action_defaults;
        let Some(text) = saved.get(action_type.key()) else {
            return blank;
        };
        let label = action_type.label();
        let problem = match sqyre_serialize::decode_actions(text).map(|mut held| held.pop()) {
            Ok(Some(action)) if action.action_type() == action_type => return action,
            Ok(_) => format!("The saved default for {label} is for something else"),
            Err(error) => format!("The saved default for {label} cannot be read: {error}"),
        };
        self.core.report.error(Path::root(), problem);
        blank
    }

    /// Whether new actions of the open form's type start with a saved
    /// default.
    pub(crate) fn has_action_default(&self) -> bool {
        let defaults = &self.core.settings.value.runtime.action_defaults;
        let open = self.draft.get();
        open.is_some_and(|draft| defaults.contains_key(draft.value.kind.type_key()))
    }

    /// Start new actions of the open form's type as the form stands: its
    /// fields, not its name or the actions inside it.
    pub(crate) fn save_action_default(&mut self) {
        let Some(draft) = self.draft.get() else {
            return;
        };
        let path = Path::action(draft.target().id());
        let blank = Action::blank(draft.value.action_type());
        let mut action = Action::new(draft.value.kind.clone());
        action.kind.visit_mut(&mut |spec, value| {
            if let ("name", FieldMut::Text(name)) = (spec.key, value) {
                name.clear();
            }
        });
        if let Some(inside) = action.kind.children_mut() {
            *inside = blank.children().to_vec();
        }
        if let Some(inside) = action.kind.else_actions_mut() {
            inside.clear();
        }
        let saved = self
            .validate_draft_value(&action)
            .map_err(|error| error.to_string())
            .and_then(|()| {
                sqyre_serialize::encode_actions(&[&action]).map_err(|error| error.to_string())
            });
        match saved {
            Ok(text) => {
                let defaults = &mut self.core.settings.value.runtime.action_defaults;
                defaults.insert(action.kind.type_key().to_string(), text);
            }
            Err(error) => {
                let problem = format!("Could not keep this as the default: {error}");
                self.core.report.error(path, problem);
            }
        }
    }

    /// Start new actions of the open form's type blank again.
    pub(crate) fn clear_action_default(&mut self) {
        if let Some(draft) = self.draft.get() {
            let key = draft.value.kind.type_key();
            self.core.settings.value.runtime.action_defaults.remove(key);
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
        if !self.copy_actions(path) {
            return;
        }
        if let Some((ops, _)) = self.delete_ops_for(path) {
            self.core.commit(ops, path);
        }
    }

    /// Add the actions `text` holds at the selected place.
    pub(crate) fn paste_actions(&mut self, text: &str) {
        let Some(macro_id) = self.selected_macro else {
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
                            self.core.report.problems.lock().retain_not_at(&scope);
                        }
                        return;
                    }
                }
            }
            _ => "The clipboard holds no actions".to_string(),
        };
        self.core.report.error(scope, refused);
    }
}
