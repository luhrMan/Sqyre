//! Tree mutations: delete, disable, and Else-folder show/hide with history.

use super::*;

/// True when `id` is a real action the row menu is allowed to delete.
pub(super) fn action_deletable(root: &Action, id: ActionId) -> bool {
    !id.is_root()
        && matches!(
            root.resolve_tree_id(id),
            Some(sqyre_domain::TreeNodeRef::Action(_))
        )
}

/// Drop `ids` from the selected macro. One undo step. Returns whether anything
/// was removed.
pub(super) fn remove_actions(
    cx: &mut MacroTreeCtx<'_>,
    out: &mut MacroTreeOut,
    idx: usize,
    ids: &[ActionId],
) -> bool {
    let doomed: Vec<ActionId> = {
        let root = &cx.macros[idx].root;
        ids.iter()
            .copied()
            .filter(|id| action_deletable(root, *id))
            .collect()
    };
    if doomed.is_empty() {
        return false;
    }
    record_tree_mutation(cx, idx);
    let mut removed = false;
    for aid in doomed {
        if cx.macros[idx].root.remove_by_id(aid).is_some() {
            removed = true;
        }
    }
    if !removed {
        let name = cx.macros[idx].name.clone();
        if let Some(hist) = cx.tree.histories.get_mut(&name) {
            hist.pop_last_undo();
        }
        return false;
    }
    let alive: Vec<ActionId> = cx
        .tree
        .selected_actions
        .iter()
        .copied()
        .filter(|id| cx.macros[idx].root.resolve_tree_id(*id).is_some())
        .collect();
    cx.tree.selected_actions = alive;
    if let Some(logs) = *cx.logs_window {
        if cx.macros[idx].root.find_by_id(logs).is_none() {
            *cx.logs_window = None;
            cx.logs_state.clear();
        }
    }
    if cx
        .tree
        .tooltip
        .action_id()
        .is_some_and(|id| cx.macros[idx].root.find_by_id(id).is_none())
    {
        cx.tree.tooltip.cancel();
    }
    out.persist = true;
    out.deleted = true;
    true
}

pub(super) fn commit_tree_edit(
    cx: &mut MacroTreeCtx<'_>,
    out: &mut MacroTreeOut,
    idx: usize,
    changed: bool,
) {
    if changed {
        out.persist = true;
        return;
    }
    let name = cx.macros[idx].name.clone();
    if let Some(hist) = cx.tree.histories.get_mut(&name) {
        hist.pop_last_undo();
    }
}

pub(super) fn enable_else_folder(
    cx: &mut MacroTreeCtx<'_>,
    out: &mut MacroTreeOut,
    idx: usize,
    id: ActionId,
) -> bool {
    record_tree_mutation(cx, idx);
    let changed = cx.macros[idx]
        .root
        .find_by_id_mut(id)
        .is_some_and(Action::enable_else_folder);
    commit_tree_edit(cx, out, idx, changed);
    changed
}

pub(super) fn toggle_action_disabled(
    cx: &mut MacroTreeCtx<'_>,
    out: &mut MacroTreeOut,
    idx: usize,
    id: ActionId,
) {
    if id.is_root() {
        return;
    }
    record_tree_mutation(cx, idx);
    let changed = cx.macros[idx]
        .root
        .find_by_id_mut(id)
        .is_some_and(|action| {
            action.disabled = !action.disabled;
            true
        });
    commit_tree_edit(cx, out, idx, changed);
}

pub(super) fn hide_else_folder(
    cx: &mut MacroTreeCtx<'_>,
    out: &mut MacroTreeOut,
    idx: usize,
    else_id: ActionId,
) {
    let owner_id = ActionId::else_folder_owner(else_id);
    record_tree_mutation(cx, idx);
    let changed = cx.macros[idx]
        .root
        .find_by_id_mut(owner_id)
        .is_some_and(Action::disable_else_folder);
    if !changed {
        commit_tree_edit(cx, out, idx, false);
        return;
    }
    let hidden = else_subtree_ids(&cx.macros[idx].root, owner_id);
    drop_hidden_from_ui(cx, &hidden);
    out.persist = true;
}

pub(super) fn else_subtree_ids(root: &Action, owner_id: ActionId) -> Vec<ActionId> {
    let mut ids = vec![ActionId::else_folder(owner_id)];
    if let Some(owner) = root.find_by_id(owner_id) {
        if let Some(kids) = owner.else_children() {
            for child in kids {
                child.walk(&mut |action| ids.push(action.id));
            }
        }
    }
    ids
}

pub(super) fn drop_hidden_from_ui(cx: &mut MacroTreeCtx<'_>, hidden: &[ActionId]) {
    let hidden_set: HashSet<ActionId> = hidden.iter().copied().collect();
    let alive: Vec<ActionId> = cx
        .tree
        .selected_actions
        .iter()
        .copied()
        .filter(|id| !hidden_set.contains(id))
        .collect();
    if alive.len() != cx.tree.selected_actions.len() {
        cx.tree.selected_actions = alive;
    }
    if (*cx.logs_window).is_some_and(|id| hidden_set.contains(&id)) {
        *cx.logs_window = None;
        cx.logs_state.clear();
    }
    if cx
        .tree
        .tooltip
        .action_id()
        .is_some_and(|id| hidden_set.contains(&id))
    {
        cx.tree.tooltip.cancel();
    }
}
