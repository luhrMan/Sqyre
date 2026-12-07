//! Row highlight roles: selection, else owner/folder, and press pairs.

use super::*;

pub(crate) fn row_highlight(
    macro_name: &str,
    action_id: ActionId,
    snap: &sqyre_ports::HighlightSnapshot,
) -> RowHighlight {
    if snap.macro_name != macro_name {
        return RowHighlight::None;
    }
    // Near-zero fill (e.g. image-search wait start) would paint an empty bar and hide the
    // cursor — prefer the simple overlay until progress is visible.
    if let Some(frac) = snap.fills.get(&action_id) {
        if *frac > 0.001 {
            return RowHighlight::Fill(*frac as f32);
        }
    }
    if snap.cursor == Some(action_id) {
        return RowHighlight::Cursor;
    }
    if snap.fills.contains_key(&action_id) {
        return RowHighlight::Cursor;
    }
    RowHighlight::None
}

pub(super) fn row_highlight_for(tree: &TreePaint<'_>, action: &Action) -> RowHighlight {
    let exec = row_highlight(tree.macro_name, action.id, tree.hl_snap);
    if !matches!(exec, RowHighlight::None) {
        return exec;
    }
    let primary = tree.selected.last().copied();
    let related = else_owner_highlight(action.id, primary);
    if !matches!(related, RowHighlight::None) {
        return related;
    }
    press_pair_highlight(action, tree.selected_action)
}

/// Soft highlight on a branch when its Else folder is the tree selection.
pub(crate) fn else_owner_highlight(
    action_id: ActionId,
    selected: Option<ActionId>,
) -> RowHighlight {
    if selected.is_some_and(|sel| ActionId::else_folder(action_id) == sel) {
        RowHighlight::Owner
    } else {
        RowHighlight::None
    }
}

/// Soft highlight on the Else folder when its owning branch is selected.
pub(crate) fn else_folder_highlight(
    owner_id: ActionId,
    selected: Option<ActionId>,
) -> RowHighlight {
    if selected == Some(owner_id) {
        RowHighlight::Owner
    } else {
        RowHighlight::None
    }
}

/// Soft highlight on the opposite key/click press when its pair is selected.
pub(crate) fn press_pair_highlight(action: &Action, selected: Option<&Action>) -> RowHighlight {
    match selected {
        Some(sel) if action.id != sel.id && sel.is_press_pair_of(action) => RowHighlight::Owner,
        _ => RowHighlight::None,
    }
}
