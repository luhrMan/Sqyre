//! Pointer gestures over the tree, decided before TreeView paints: reorder
//! (drag handle), drag-scroll with kinetic coast, and swipe-to-edit/delete.

use super::*;

/// Match egui `ScrollArea` kinetic scrolling (points / second).
const TREE_SCROLL_STOP_SPEED: f32 = 20.0;
/// Match egui `ScrollArea` friction (points / second²).
const TREE_SCROLL_FRICTION: f32 = 1000.0;

/// This frame's gesture outcome.
pub(super) struct GestureFrame {
    pub(super) primary_down: bool,
    /// TreeView may start or continue a reorder drag.
    pub(super) allow_dnd: bool,
    /// A swipe finished on a row.
    pub(super) swipe_done: Option<(ActionId, SwipeAction)>,
}

/// Advance the drag mode and scroll the pane; `ui` is the scroll content.
pub(super) fn update_gestures(
    cx: &mut MacroTreeCtx<'_>,
    ui: &mut egui::Ui,
    idx: usize,
) -> GestureFrame {
    let running = cx.running;
    let mut swipe_done: Option<(ActionId, SwipeAction)> = None;
    let (primary_down, primary_released, pointer_delta, pointer_vel_y, dt) = ui.input(|i| {
        (
            i.pointer.primary_down(),
            i.pointer.primary_released(),
            i.pointer.delta(),
            i.pointer.velocity().y,
            i.stable_dt.min(0.1),
        )
    });
    if primary_released && cx.tree.drag_mode == TreeDragMode::Scroll {
        // Hand off to kinetic coast (same as egui ScrollArea).
        cx.tree.scroll_vel = pointer_vel_y;
    }
    let swipe_row_w = |rows: &[(ActionId, egui::Rect)], aid: ActionId| {
        rows.iter()
            .find(|(id, _)| *id == aid)
            .map_or(0.0, |(_, r)| r.width())
    };
    if let TreeDragMode::Swipe(aid) = cx.tree.drag_mode {
        if primary_down {
            if let Some(dx) =
                ui.input(|i| Some(i.pointer.latest_pos()?.x - i.pointer.press_origin()?.x))
            {
                cx.tree.swipe_dx = dx;
            }
        } else {
            // Released: Swipe→Idle happens at the end of this frame.
            let row_w = swipe_row_w(&cx.tree.swipe_rows, aid);
            let dx = std::mem::take(&mut cx.tree.swipe_dx);
            let act = crate::tree::swipe::outcome(dx);
            let delete = act == Some(SwipeAction::Delete);
            cx.tree.swipe_settle = Some(SwipeSettle {
                aid,
                offset: crate::tree::swipe::rubber_band(dx),
                target: if delete { row_w } else { 0.0 },
                delete,
            });
            if act == Some(SwipeAction::Edit) {
                swipe_done = Some((aid, SwipeAction::Edit));
            }
        }
    }
    if let Some(mut settle) = cx.tree.swipe_settle {
        if settle.step(dt) {
            if settle.delete {
                swipe_done = Some((settle.aid, SwipeAction::Delete));
            }
            cx.tree.swipe_settle = None;
        } else {
            cx.tree.swipe_settle = Some(settle);
            ui.ctx().request_repaint();
        }
    }
    if !primary_down {
        // Keep Scroll/Swipe through TreeView + Move handling this frame.
        // Clearing early re-enables DnD on drag_stopped and egui_ltreeview
        // emits a spurious Move (often empty sources) that records undo.
        if !matches!(
            cx.tree.drag_mode,
            TreeDragMode::Scroll | TreeDragMode::Swipe(_)
        ) {
            cx.tree.drag_mode = TreeDragMode::Idle;
        }
    } else if cx.tree.drag_mode == TreeDragMode::Idle {
        let become_drag = ui.input(|i| !i.pointer.could_any_button_be_click());
        if become_drag {
            cx.tree.scroll_vel = 0.0;
            // Only claim the gesture when press started on this
            // scroll surface — edit tooltips / other Windows sit
            // above and must keep drag-move and resize without
            // scrolling the tree underneath. View tips use
            // interactable(false) so layer_id_at still hits us.
            let tree_layer = ui.layer_id();
            let scroll_clip = ui.clip_rect();
            let (press_origin, latest) =
                ui.input(|i| (i.pointer.press_origin(), i.pointer.latest_pos()));
            let press_on_tree = press_origin.filter(|p| {
                scroll_clip.contains(*p) && ui.ctx().layer_id_at(*p) == Some(tree_layer)
            });
            if let Some(origin) = press_on_tree {
                let travel = latest.map_or(egui::Vec2::ZERO, |p| p - origin);
                let swipe_row = if crate::tree::swipe::is_swipe(travel) && !running {
                    cx.tree
                        .swipe_rows
                        .iter()
                        .find(|(_, r)| r.contains(origin))
                        .map(|(id, _)| *id)
                        // Else folders have no action to delete or edit.
                        .filter(|id| cx.macros[idx].root.find_by_id(*id).is_some())
                } else {
                    None
                };
                let on_handle = cx.tree.drag_handles.iter().any(|r| r.contains(origin));
                cx.tree.drag_mode = if let Some(aid) = swipe_row {
                    // A row still sliding out finishes its delete now.
                    if let Some(prev) = cx.tree.swipe_settle.take() {
                        if prev.delete {
                            swipe_done = Some((prev.aid, SwipeAction::Delete));
                        }
                    }
                    cx.tree.swipe_dx = travel.x;
                    TreeDragMode::Swipe(aid)
                } else if on_handle {
                    TreeDragMode::Reorder
                } else {
                    TreeDragMode::Scroll
                };
            }
        }
    }
    if cx.tree.drag_mode == TreeDragMode::Scroll {
        ui.scroll_with_delta_animation(pointer_delta, egui::style::ScrollAnimation::none());
    } else if cx.tree.scroll_vel.abs() >= TREE_SCROLL_STOP_SPEED {
        ui.scroll_with_delta_animation(
            egui::vec2(0.0, cx.tree.scroll_vel * dt),
            egui::style::ScrollAnimation::none(),
        );
        let friction = TREE_SCROLL_FRICTION * dt;
        if friction > cx.tree.scroll_vel.abs() {
            cx.tree.scroll_vel = 0.0;
        } else {
            cx.tree.scroll_vel -= friction * cx.tree.scroll_vel.signum();
            ui.ctx().request_repaint();
        }
    } else {
        cx.tree.scroll_vel = 0.0;
    }
    let allow_dnd = !running
        && matches!(
            cx.tree.drag_mode,
            TreeDragMode::Idle | TreeDragMode::Reorder
        );
    GestureFrame {
        primary_down,
        allow_dnd,
        swipe_done,
    }
}
