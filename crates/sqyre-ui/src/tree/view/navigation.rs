//! Keyboard delete ownership, overlay selection, flattened order, and expand state.

use super::*;

/// Delete key removes the tree selection when this tree owns the keyboard.
pub(super) fn tree_delete_key(cx: &MacroTreeCtx<'_>, ui: &mut egui::Ui, tree_id: egui::Id) -> bool {
    let Some(idx) = cx.selected_macro_index() else {
        return false;
    };
    let deletable = cx
        .tree
        .selected_actions
        .iter()
        .any(|id| action_deletable(&cx.macros[idx].root, *id));
    if !deletable || !tree_owns_delete(cx, ui, tree_id) {
        return false;
    }
    ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete))
}

pub(super) fn tree_owns_delete(cx: &MacroTreeCtx<'_>, ui: &egui::Ui, tree_id: egui::Id) -> bool {
    if cx.running
        || cx.modal_open
        || cx.tree.tooltip.is_editing()
        || ui.ctx().text_edit_focused()
        || ui.ctx().any_popup_open()
    {
        return false;
    }
    // Row click requests this id; arrow keys only move selection while it is focused.
    if ui.memory(|m| m.has_focus(tree_id)) {
        return true;
    }
    ui.memory(|m| m.focused().is_none())
        && crate::layout::focus_nav::is_top_layer(ui.ctx(), egui::LayerId::background())
}

/// Apply Ctrl/Cmd toggle, Shift range, or plain single-select for tip-covered rows.
pub(super) fn apply_overlay_selection(
    state: &mut TreeViewState<ActionId>,
    root: &Action,
    aid: ActionId,
    modifiers: egui::Modifiers,
) {
    if modifiers.command {
        let mut sel = state.selected().clone();
        if let Some(i) = sel.iter().position(|id| *id == aid) {
            sel.remove(i);
        } else {
            sel.push(aid);
        }
        state.set_selected(sel);
        return;
    }
    if modifiers.shift {
        let pivot = state.selected().first().copied().unwrap_or(aid);
        state.set_selected(flattened_ids_between(root, pivot, aid));
        return;
    }
    state.set_one_selected(aid);
}

/// Inclusive range of flattened visible node ids between `a` and `b` (tree order).
pub(super) fn flattened_ids_between(root: &Action, a: ActionId, b: ActionId) -> Vec<ActionId> {
    let order = flattened_visible_ids(root);
    let Some(i) = order.iter().position(|id| *id == a) else {
        return vec![b];
    };
    let Some(j) = order.iter().position(|id| *id == b) else {
        return vec![b];
    };
    let (lo, hi) = if i <= j { (i, j) } else { (j, i) };
    order[lo..=hi].to_vec()
}

pub(super) fn flattened_visible_ids(root: &Action) -> Vec<ActionId> {
    let mut ids = Vec::new();
    fn walk(action: &Action, ids: &mut Vec<ActionId>) {
        if action.id.is_root() {
            for child in action.children() {
                walk(child, ids);
            }
            return;
        }
        ids.push(action.id);
        if action.is_branch() {
            for child in action.children() {
                walk(child, ids);
            }
            if action.else_folder_visible() {
                ids.push(ActionId::else_folder(action.id));
                if let Some(else_kids) = action.else_children() {
                    for child in else_kids {
                        walk(child, ids);
                    }
                }
            }
        }
    }
    walk(root, &mut ids);
    ids
}

/// Whether the selected macro's tree has a collapsed branch; `None` when it has no branches.
/// `ui` must be the one later passed to [`show`] so the tree state id matches.
pub fn any_branch_collapsed(macros: &[Macro], selected: usize, ui: &mut egui::Ui) -> Option<bool> {
    let idx = selected.min(macros.len().checked_sub(1)?);
    let id = ui.make_persistent_id(("macro_tree", idx));
    let state = TreeViewState::<ActionId>::load(ui, id).unwrap_or_default();
    // Unset openness matches NodeBuilder::dir default_open(true).
    let closed = |id: ActionId| !state.is_open(&id).unwrap_or(true);
    let mut has_branch = false;
    let mut collapsed = false;
    macros[idx].root.walk(&mut |action| {
        if action.is_branch() && !action.id.is_root() {
            has_branch = true;
            collapsed |= closed(action.id)
                || (action.else_folder_visible() && closed(ActionId::else_folder(action.id)));
        }
    });
    has_branch.then_some(collapsed)
}

pub(super) fn set_all_branches_openness(
    root: &Action,
    state: &mut TreeViewState<ActionId>,
    open: bool,
) {
    root.walk(&mut |action| {
        if action.is_branch() && !action.id.is_root() {
            state.set_openness(action.id, open);
            if action.else_folder_visible() {
                state.set_openness(ActionId::else_folder(action.id), open);
            }
        }
    });
}

/// Open every branch for the run.
pub(super) fn sync_execution_expand(
    running: bool,
    root: &Action,
    state: &mut TreeViewState<ActionId>,
    exec_fully_expanded: &mut bool,
    pre_exec_closed: &mut HashSet<ActionId>,
    last_exec_follow: &mut Option<ActionId>,
) {
    if running && !*exec_fully_expanded {
        pre_exec_closed.clear();
        root.walk(&mut |action| {
            if action.is_branch() && !action.id.is_root() {
                // Match NodeBuilder::dir default_open(true) when unset.
                let open = state.is_open(&action.id).unwrap_or(true);
                if !open {
                    pre_exec_closed.insert(action.id);
                }
            }
        });
        set_all_branches_openness(root, state, true);
        *exec_fully_expanded = true;
        *last_exec_follow = None;
    } else if !running && *exec_fully_expanded {
        for id in pre_exec_closed.drain() {
            state.set_openness(id, false);
        }
        *exec_fully_expanded = false;
        *last_exec_follow = None;
    }
}

pub(super) fn highlight_follow_target(snap: &sqyre_ports::HighlightSnapshot) -> Option<ActionId> {
    if let Some(id) = snap.cursor {
        return Some(id);
    }
    snap.fills
        .iter()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(id, _)| *id)
}

/// 0-based index among painted tree rows with all branches treated as open (exec expand).
pub(super) fn flattened_visible_index(root: &Action, target: ActionId) -> Option<usize> {
    let mut index = 0usize;
    let mut found = None;
    fn walk(action: &Action, target: ActionId, index: &mut usize, found: &mut Option<usize>) {
        if action.id.is_root() {
            for child in action.children() {
                walk(child, target, index, found);
            }
            return;
        }
        if action.id == target {
            *found = Some(*index);
        }
        *index += 1;
        if action.is_branch() {
            for child in action.children() {
                walk(child, target, index, found);
            }
            if action.else_folder_visible() {
                let else_id = ActionId::else_folder(action.id);
                if else_id == target {
                    *found = Some(*index);
                }
                *index += 1;
                if let Some(else_kids) = action.else_children() {
                    for child in else_kids {
                        walk(child, target, index, found);
                    }
                }
            }
        }
    }
    walk(root, target, &mut index, &mut found);
    found
}
