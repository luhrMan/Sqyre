//! Pure helpers for mapping tree drag-and-drop positions onto domain insert slots.

use egui::Rect;
use egui_ltreeview::DirPosition;
use sqyre_domain::{Action, ActionId, InsertSlot};

/// Map an `egui_ltreeview` drop position to an [`InsertSlot`].
/// Tree node ids are stable [`ActionId`] values, so no separate lookup map is needed.
pub(crate) fn insert_slot_from_dir_position(position: DirPosition<ActionId>) -> Option<InsertSlot> {
    match position {
        DirPosition::First => Some(InsertSlot::First),
        DirPosition::Last => Some(InsertSlot::Last),
        DirPosition::Before(aid) => Some(InsertSlot::Before(aid)),
        DirPosition::After(aid) => Some(InsertSlot::After(aid)),
    }
}

/// True when dropping any of `srcs` onto `target` would nest a node into itself / a descendant.
pub(crate) fn is_invalid_tree_drop_any(root: &Action, srcs: &[ActionId], target: ActionId) -> bool {
    srcs.iter()
        .any(|&src| is_invalid_tree_drop(root, src, target))
}

/// True when `pos` is in the empty pane below the painted tree.
///
/// That region is not a row, so `egui_ltreeview` reports an external drag. Callers
/// treat it as an insert at the end of the root action. A tree that already fills
/// the pane has no tail void.
pub(crate) fn pointer_in_tree_tail_void(content: Rect, viewport: Rect, pos: egui::Pos2) -> bool {
    if !content.is_positive() || !viewport.is_positive() || !viewport.contains(pos) {
        return false;
    }
    // The tail is on screen only when the tree stops above the pane's bottom.
    if content.bottom() > viewport.bottom() + 0.5 {
        return false;
    }
    pos.y + 0.5 >= content.bottom()
}

/// True when dropping `src` onto `target` would nest a node into itself / a descendant.
pub(crate) fn is_invalid_tree_drop(root: &Action, src: ActionId, target: ActionId) -> bool {
    if src == target {
        return true;
    }
    let target_for_check = match root.resolve_tree_id(target) {
        Some(sqyre_domain::TreeNodeRef::ElseFolder { parent_id }) => parent_id,
        _ => target,
    };
    root.find_by_id(src)
        .is_some_and(|s| s.contains_id(target_for_check))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{root_loop, ActionKind, ScalarValue};

    #[test]
    fn maps_dir_positions() {
        let a = ActionId::new();
        let b = ActionId::new();
        assert_eq!(
            insert_slot_from_dir_position(DirPosition::First),
            Some(InsertSlot::First)
        );
        assert_eq!(
            insert_slot_from_dir_position(DirPosition::Last),
            Some(InsertSlot::Last)
        );
        assert_eq!(
            insert_slot_from_dir_position(DirPosition::Before(b)),
            Some(InsertSlot::Before(b))
        );
        assert_eq!(
            insert_slot_from_dir_position(DirPosition::After(a)),
            Some(InsertSlot::After(a))
        );
    }

    #[test]
    fn rejects_drop_into_self_or_descendant() {
        let child_id = ActionId::new();
        let grandchild_id = ActionId::new();
        let child = Action {
            id: child_id,
            disabled: false,
            else_enabled: None,
            kind: ActionKind::Loop {
                name: "inner".into(),
                count: ScalarValue::Int(1),
                subactions: vec![Action {
                    id: grandchild_id,
                    disabled: false,
                    else_enabled: None,
                    kind: ActionKind::Wait {
                        time: ScalarValue::Int(1),
                    },
                }],
            },
        };
        let root = root_loop(vec![child]);
        assert!(is_invalid_tree_drop(&root, child_id, child_id));
        assert!(is_invalid_tree_drop(&root, child_id, grandchild_id));
        assert!(!is_invalid_tree_drop(&root, grandchild_id, child_id));
        assert!(is_invalid_tree_drop_any(
            &root,
            &[grandchild_id, child_id],
            grandchild_id
        ));
        assert!(!is_invalid_tree_drop_any(&root, &[grandchild_id], child_id));
    }

    #[test]
    fn tail_void_is_only_the_empty_pane_below_the_tree() {
        let content = egui::Rect::from_min_max(egui::pos2(10.0, 40.0), egui::pos2(400.0, 180.0));
        let viewport = egui::Rect::from_min_max(egui::pos2(10.0, 40.0), egui::pos2(400.0, 600.0));
        assert!(pointer_in_tree_tail_void(
            content,
            viewport,
            egui::pos2(80.0, 400.0)
        ));
        assert!(
            pointer_in_tree_tail_void(content, viewport, egui::pos2(80.0, 180.0)),
            "the seam under the last row is the tail"
        );
        assert!(
            !pointer_in_tree_tail_void(content, viewport, egui::pos2(80.0, 100.0)),
            "a point on a row is not the tail"
        );
        assert!(
            !pointer_in_tree_tail_void(content, viewport, egui::pos2(80.0, 20.0)),
            "above the pane is not the tail"
        );
        assert!(
            !pointer_in_tree_tail_void(content, viewport, egui::pos2(2.0, 400.0)),
            "beside the pane is not the tail"
        );
        assert!(
            !pointer_in_tree_tail_void(content, viewport, egui::pos2(80.0, 640.0)),
            "below the pane is not the tail"
        );

        let filled = egui::Rect::from_min_max(egui::pos2(10.0, 40.0), egui::pos2(400.0, 640.0));
        assert!(
            !pointer_in_tree_tail_void(filled, viewport, egui::pos2(80.0, 500.0)),
            "a tree that fills the pane has no tail void"
        );
        assert!(!pointer_in_tree_tail_void(
            egui::Rect::NOTHING,
            viewport,
            egui::pos2(80.0, 400.0)
        ));
    }
}
