//! The action tree and the selected action's form: its draft, its reference
//! picker, and inserting and moving actions.

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, Action, EntityId};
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

/// One action's wire bytes, for the draft-dirty measure.
fn wire_bytes(action: &Action) -> Vec<u8> {
    serde_yaml::to_string(action)
        .map(String::into_bytes)
        .unwrap_or_default()
}

/// The slot beside `action_id` in its own list: before its previous
/// sibling (up) or after its next one (down). `None` at either end,
/// and for the root itself, which has no containing list.
fn adjacent_slot(
    root: &Action,
    action_id: EntityId<kind::Action>,
    down: bool,
) -> Option<(sqyre_domain::TreeNodeRef, sqyre_domain::InsertSlot)> {
    use sqyre_domain::{InsertSlot, TreeNodeRef};
    fn in_list(
        list: TreeNodeRef,
        kids: &[Action],
        action_id: EntityId<kind::Action>,
        down: bool,
    ) -> Option<(TreeNodeRef, InsertSlot)> {
        let pos = kids.iter().position(|a| a.id == action_id)?;
        if down {
            kids.get(pos + 1)
                .map(|next| (list, InsertSlot::After(next.id)))
        } else {
            (pos > 0).then(|| (list, InsertSlot::Before(kids[pos - 1].id)))
        }
    }
    fn search(
        action: &Action,
        action_id: EntityId<kind::Action>,
        down: bool,
    ) -> Option<(TreeNodeRef, InsertSlot)> {
        if let Some(found) = in_list(
            TreeNodeRef::Action(action.id),
            action.children(),
            action_id,
            down,
        ) {
            return Some(found);
        }
        if let Some(kids) = action.else_children() {
            if let Some(found) = in_list(
                TreeNodeRef::ElseFolder {
                    parent_id: action.id,
                },
                kids,
                action_id,
                down,
            ) {
                return Some(found);
            }
        }
        for child in action.children() {
            if let Some(found) = search(child, action_id, down) {
                return Some(found);
            }
        }
        for child in action.else_children().unwrap_or(&[]) {
            if let Some(found) = search(child, action_id, down) {
                return Some(found);
            }
        }
        None
    }
    search(root, action_id, down)
}

/// The list holding `action_id`, from the macro root.
fn containing_list_of(
    root: &Action,
    action_id: EntityId<kind::Action>,
) -> Option<sqyre_domain::TreeNodeRef> {
    use sqyre_domain::TreeNodeRef;
    fn search(action: &Action, action_id: EntityId<kind::Action>) -> Option<TreeNodeRef> {
        if action.children().iter().any(|a| a.id == action_id) {
            return Some(TreeNodeRef::Action(action.id));
        }
        if action
            .else_children()
            .is_some_and(|kids| kids.iter().any(|a| a.id == action_id))
        {
            return Some(TreeNodeRef::ElseFolder {
                parent_id: action.id,
            });
        }
        for child in action.children() {
            if let Some(found) = search(child, action_id) {
                return Some(found);
            }
        }
        for child in action.else_children().unwrap_or(&[]) {
            if let Some(found) = search(child, action_id) {
                return Some(found);
            }
        }
        None
    }
    search(root, action_id)
}

/// `root` and every action under it, in tree order.
fn action_ids(root: &Action) -> Vec<EntityId<kind::Action>> {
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
            let draft = self.draft.as_ref()?;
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
            if let Some(draft) = self.draft.as_mut() {
                let _changed = if visible {
                    draft.value.enable_else_folder()
                } else {
                    draft.value.disable_else_folder()
                };
                self.recompute_draft_dirty();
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
        if self.commit_ops(vec![Op::update(draft)], &Path::action(id)) {
            self.refresh_derived();
        }
    }

    /// Flip one action's Disabled flag (`action-tree.md`), on its
    /// draft when it has one, else as one commit.
    pub(crate) fn toggle_action_disabled(&mut self, id: EntityId<kind::Action>) {
        if self.selected_action == Some(id) {
            if let Some(draft) = self.draft.as_mut() {
                draft.value.flags.disabled = !draft.value.flags.disabled;
                self.recompute_draft_dirty();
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
        if self.commit_ops(vec![Op::update(draft)], &Path::action(id)) {
            self.refresh_derived();
        }
    }

    pub(crate) fn ensure_draft(&mut self) {
        let Some(action_id) = self.selected_action else {
            self.draft = None;
            self.draft_base = None;
            self.draft_dirty = false;
            return;
        };
        if self
            .draft
            .as_ref()
            .is_some_and(|draft| draft.target().id() == action_id)
        {
            return;
        }
        let library = self.core.library.handle.library();
        let Some(target) = library.target::<kind::Action>(action_id) else {
            self.draft = None;
            self.draft_base = None;
            self.draft_dirty = false;
            self.selected_action = None;
            return;
        };
        match library.draft::<Action>(target) {
            Some(draft) => {
                self.draft_base = Some(draft.value.clone());
                self.draft = Some(draft);
                self.recompute_draft_dirty();
            }
            None => {
                self.draft = None;
                self.draft_base = None;
                self.draft_dirty = false;
                self.selected_action = None;
            }
        }
    }

    /// Whether the draft's wire bytes differ from its base's, so a
    /// case-only rename counts as a change. Cached and recomputed when
    /// the draft changes (`Edited`), never encoded per frame.
    pub(crate) fn recompute_draft_dirty(&mut self) {
        self.draft_dirty = match (&self.draft, &self.draft_base) {
            (Some(draft), Some(base)) => wire_bytes(&draft.value) != wire_bytes(base),
            _ => false,
        };
    }

    pub(crate) fn validate_draft_value(&self, value: &Action) -> Result<(), ValidateError> {
        let macro_ = self
            .selected_macro
            .and_then(|id| self.core.library.handle.library().macros().by_id(id))
            .map(|(_, macro_)| macro_);
        sqyre_validate::validate_action_tree_persist(value, macro_)
    }

    pub(crate) fn save_draft(&mut self) {
        let Some(action_id) = self.selected_action else {
            return;
        };
        if !self.draft_dirty {
            return;
        }
        // Ordinary validation failures keep the draft for fixing.
        if let Some(draft) = &self.draft {
            if let Err(error) = self.validate_draft_value(&draft.value) {
                self.core
                    .report
                    .error(Path::action(action_id), error.to_string());
                return;
            }
        }
        let Some(draft) = self.draft.take() else {
            return;
        };
        let edited_value = draft.value.clone();
        let scope = Path::action(action_id);
        match self.commit_ops(vec![Op::update(draft)], &scope) {
            true => {
                self.core.report.problems.lock().retain_not_at(&scope);
                self.draft_base = None;
                self.refresh_derived();
                self.ensure_draft();
            }
            false => {
                // Restore the edits onto a fresh draft over the
                // unchanged library value.
                let library = self.core.library.handle.library();
                if let Some(target) = library.target::<kind::Action>(action_id) {
                    if let Some(mut fresh) = library.draft::<Action>(target) {
                        self.draft_base = Some(fresh.value.clone());
                        fresh.value = edited_value;
                        self.draft = Some(fresh);
                        self.recompute_draft_dirty();
                    }
                }
            }
        }
    }

    /// The keyboard move `path` names: an action plus a
    /// `Field("move-up")` / `Field("move-down")` segment, resolved to
    /// the adjacent slot in its own list.
    pub(crate) fn keyboard_move(&self, path: &Path) -> Option<sqyre_ui::TreeMove> {
        let down = path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("move-down")));
        let up = path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("move-up")));
        if down == up {
            return None;
        }
        let action_id = path.segments().iter().find_map(|segment| match segment {
            Segment::Action(id) => Some(*id),
            _ => None,
        })?;
        let root = self
            .selected_macro
            .and_then(|id| self.core.library.handle.library().macros().by_id(id))
            .map(|(_, macro_)| &macro_.root)?;
        let (to, slot) = adjacent_slot(root, action_id, down)?;
        Some(sqyre_ui::TreeMove {
            source: action_id,
            to,
            slot,
        })
    }

    /// Where a new action goes: into the selected branch's children,
    /// after the selected action in its list, or at the root loop's
    /// end when nothing is selected.
    pub(crate) fn insert_place(
        &self,
        root: &Action,
    ) -> (sqyre_domain::TreeNodeRef, sqyre_domain::InsertSlot) {
        use sqyre_domain::{InsertSlot, TreeNodeRef};
        match self.selected_action {
            Some(selected) if root.find_by_id(selected).is_some_and(|a| a.is_branch()) => {
                (TreeNodeRef::Action(selected), InsertSlot::Last)
            }
            Some(selected) => adjacent_slot(root, selected, true).unwrap_or_else(|| {
                (
                    containing_list_of(root, selected).unwrap_or(TreeNodeRef::Action(root.id)),
                    InsertSlot::Last,
                )
            }),
            None => (TreeNodeRef::Action(root.id), InsertSlot::Last),
        }
    }

    /// Insert a blank action of `action_type` at the selected place.
    /// One commit; the new action is selected.
    pub(crate) fn insert_action(&mut self, action_type: sqyre_domain::ActionType) {
        let Some(macro_id) = self.selected_macro else {
            return;
        };
        let Some(root) = self
            .core
            .library
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .map(|(_, macro_)| macro_.root.clone())
        else {
            return;
        };
        let (parent, slot) = self.insert_place(&root);
        let before = action_ids(&root);
        let blank = Action::new(sqyre_domain::ActionKind::blank(action_type));
        let scope = Path::macro_(macro_id);
        let insert = Op::create::<Action>(sqyre_persist::InTree { parent, slot }, blank);
        if self.commit_ops(vec![insert], &scope) {
            self.refresh_derived();
            // The commit gives the action its own identity.
            let library = self.core.library.handle.library();
            if let Some((_, macro_)) = library.macros().by_id(macro_id) {
                self.selected_action = action_ids(&macro_.root)
                    .into_iter()
                    .find(|id| !before.contains(id));
            }
            self.tree_popup = None;
        }
    }

    pub(crate) fn move_action(&mut self, moved: sqyre_ui::TreeMove) {
        let Some(target) = self
            .core
            .library
            .handle
            .library()
            .target::<kind::Action>(moved.source)
        else {
            return;
        };
        let scope = Path::action(moved.source);
        if self.commit_ops(vec![Op::move_action(target, moved.to, moved.slot)], &scope) {
            self.refresh_derived();
        }
    }
}
