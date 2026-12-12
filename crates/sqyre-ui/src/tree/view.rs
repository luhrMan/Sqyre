//! Macro action tree: [`show`] runs one frame in stages (pane paint in
//! `pane`, gestures in `gestures`, then row commands, the action tip,
//! TreeView actions, and end-of-frame keys). Also row chrome wiring,
//! highlights, the action tooltip, and tree edits (delete, Else folders,
//! disable, reorder) with undo history. Paints from [`MacroTreeCtx`]; the host
//! persists the macro when [`MacroTreeOut::persist`] is set.

use crate::help;
use crate::paint_ctx::{CatalogPaint, PillPaint, RecordBridges, TipUiCtx, TreePaint};
use crate::tree::chrome::{RowAction, RowChrome, RowHighlight, RowInteraction};
use crate::tree::history::{TreeHistory, TreeSnapshot};
use crate::tree::swipe::{SwipeAction, SwipeSettle};
use crate::vars::VarTheme;
use egui_ltreeview::{Action as TreeAction, NodeBuilder, TreeView, TreeViewBuilder, TreeViewState};
use sqyre_domain::{Action, ActionId, InsertSlot, Macro};
use std::collections::HashSet;

pub(crate) use crate::tree::state::TreeDragMode;

mod edit_ops;
use edit_ops::*;
mod navigation;
pub use navigation::*;
mod build;
use build::*;
mod highlight;
pub(crate) use highlight::*;
mod gestures;
mod pane;
use pane::{paint_tree_pane, PaintedTree};

/// What the macro tree reads and edits.
pub struct MacroTreeCtx<'a> {
    pub tree: &'a mut crate::tree::state::TreeState,
    pub macros: &'a mut [Macro],
    /// Selected macro index (clamped here).
    pub selected_macro: &'a mut usize,
    pub catalog: sqyre_persist::CatalogView<'a>,
    pub icons: &'a mut crate::icons::cache::IconCache,
    pub previews: &'a mut crate::preview_tooltip::PreviewTooltipCache,
    pub chord_record: &'a mut crate::record::chord::ChordRecordUi,
    pub macro_hotkeys: &'a sqyre_hotkeys::MacroHotkeyBridge,
    pub screen_click: &'a sqyre_hotkeys::ScreenClickBridge,
    /// Run highlight for this frame.
    pub hl_snap: sqyre_ports::HighlightSnapshot,
    pub running: bool,
    /// Rows offer "Logs" (saved meta images on).
    pub show_logs: bool,
    /// Action whose Logs window is open; follows the selection.
    pub logs_window: &'a mut Option<ActionId>,
    pub logs_state: &'a mut crate::action_logs_ui::LogsWindowState,
    /// A host modal (recorder, palette, builder, picker…) owns the keyboard:
    /// Delete does not reach the tree.
    pub modal_open: bool,
}

impl MacroTreeCtx<'_> {
    fn selected_macro_index(&self) -> Option<usize> {
        (!self.macros.is_empty()).then(|| (*self.selected_macro).min(self.macros.len() - 1))
    }
}

/// What the host applies after the tree painted.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct MacroTreeOut {
    /// The selected macro changed — persist it.
    pub persist: bool,
    /// Actions were deleted (delete sound).
    pub deleted: bool,
}

/// Push an undo snapshot of the selected macro before an edit.
fn record_tree_mutation(cx: &mut MacroTreeCtx<'_>, idx: usize) {
    let selected = cx.tree.selected_actions.clone();
    let name = cx.macros[idx].name.clone();
    let Ok(snap) = TreeHistory::take_snapshot(&cx.macros[idx], selected) else {
        return;
    };
    cx.tree
        .histories
        .entry(name)
        .or_default()
        .push_snapshot(snap);
    cx.tree.invalidate_paint_cache();
}

/// Drop provisional inserts the edit tip cancelled, and their undo entry.
fn discard_provisional_actions(cx: &mut MacroTreeCtx<'_>, idx: usize, action_ids: &[ActionId]) {
    for &action_id in action_ids {
        let _ = cx.macros[idx].root.remove_by_id(action_id);
        cx.tree.selected_actions.retain(|&a| a != action_id);
        if *cx.logs_window == Some(action_id) {
            *cx.logs_window = None;
            cx.logs_state.clear();
        }
    }
    let name = cx.macros[idx].name.clone();
    if let Some(hist) = cx.tree.histories.get_mut(&name) {
        hist.pop_last_undo();
    }
}

pub fn show(
    cx: &mut MacroTreeCtx<'_>,
    ui: &mut egui::Ui,
    force_openness: Option<bool>,
) -> MacroTreeOut {
    let mut out = MacroTreeOut::default();
    let idx = (*cx.selected_macro).min(cx.macros.len().saturating_sub(1));
    *cx.selected_macro = idx;
    let id = ui.make_persistent_id(("macro_tree", idx));
    let mut state = TreeViewState::<ActionId>::load(ui, id).unwrap_or_default();
    if let Some(open) = force_openness {
        set_all_branches_openness(&cx.macros[idx].root, &mut state, open);
    }
    sync_execution_expand(
        cx.running,
        &cx.macros[idx].root,
        &mut state,
        &mut cx.tree.exec_fully_expanded,
        &mut cx.tree.pre_exec_closed,
        &mut cx.tree.last_exec_follow,
    );
    let follow = highlight_follow_target(&cx.hl_snap);
    let scroll_to = follow.filter(|id| cx.tree.last_exec_follow != Some(*id));

    let painted = paint_tree_pane(cx, ui, id, idx, &mut state, scroll_to);
    if painted.rows.scrolled_follow {
        cx.tree.last_exec_follow = follow;
    }
    store_row_geometry(cx, ui, &painted.rows.events);
    apply_row_commands(
        cx,
        &mut out,
        ui,
        RowFrame {
            id,
            idx,
            state: &mut state,
            rows: &painted.rows,
            swipe_done: painted.swipe_done,
            actions: &painted.actions,
        },
    );
    feed_row_hover(cx, ui, idx, &painted.rows.events, painted.swipe_done);
    show_action_tip(cx, &mut out, ui, idx);
    apply_tree_actions(cx, &mut out, ui, id, idx, painted);
    finish_frame(cx, &mut out, ui, id, idx, &mut state);
    state.store(ui, id);
    out
}

/// Remember drag handles and row rects for next frame's gesture decision.
fn store_row_geometry(
    cx: &mut MacroTreeCtx<'_>,
    ui: &egui::Ui,
    events: &[(ActionId, RowInteraction)],
) {
    cx.tree.drag_handles.clear();
    cx.tree.swipe_rows.clear();
    for (aid, interaction) in events {
        for r in interaction.drag_handle_rects {
            if r.width() > 0.0 && r.height() > 0.0 {
                cx.tree.drag_handles.push(r);
            }
        }
        cx.tree.swipe_rows.push((*aid, interaction.row_rect));
    }
    crate::tree::chrome::set_drag_handle_cursor(
        ui,
        &cx.tree.drag_handles,
        matches!(cx.tree.drag_mode, TreeDragMode::Reorder),
    );
}

/// What [`apply_row_commands`] needs from the painted frame.
struct RowFrame<'a> {
    id: egui::Id,
    idx: usize,
    state: &'a mut TreeViewState<ActionId>,
    rows: &'a RowOutputs,
    swipe_done: Option<(ActionId, SwipeAction)>,
    actions: &'a [TreeAction<ActionId>],
}

/// Selection from the clickthrough row overlay, then the row menu / swipe
/// edits (logs, delete, Else folders, disable).
fn apply_row_commands(
    cx: &mut MacroTreeCtx<'_>,
    out: &mut MacroTreeOut,
    ui: &egui::Ui,
    frame: RowFrame<'_>,
) {
    let RowFrame {
        id,
        idx,
        state,
        rows,
        swipe_done,
        actions,
    } = frame;
    let delete_action = match swipe_done {
        Some((aid, SwipeAction::Delete)) => Some(aid),
        Some((_, SwipeAction::Edit)) | None => rows.delete_action,
    };

    // Row overlay is clickthrough (Sense::hover + geometric clicks). When a
    // view tip covers the row, TreeView never sees the click — select here.
    // Skip when TreeView already emitted SetSelected (avoids collapsing multi-select).
    let treeview_set_selected = actions
        .iter()
        .any(|a| matches!(a, TreeAction::SetSelected(_)));
    if !treeview_set_selected {
        let modifiers = ui.input(|i| i.modifiers);
        for (aid, interaction) in &rows.events {
            if !interaction.primary_clicked {
                continue;
            }
            apply_overlay_selection(state, &cx.macros[idx].root, *aid, modifiers);
            cx.tree.selected_actions = state.selected().clone();
            // Keep TreeView focused so egui_ltreeview paints selection.bg_fill
            // (Sqyre yellow); unfocused selection falls back to gray.
            ui.memory_mut(|m| m.request_focus(id));
            break;
        }
    }
    if let Some(aid) = rows.open_logs {
        *cx.logs_window = Some(aid);
        // The Logs window follows the primary selected action — select the row
        // so the window stays on it instead of snapping to prior selection.
        state.set_selected(vec![aid]);
        cx.tree.selected_actions = vec![aid];
    }
    if let Some(aid) = delete_action {
        if remove_actions(cx, out, idx, &[aid]) {
            state.set_selected(cx.tree.selected_actions.clone());
        }
    }
    if let Some(aid) = rows.add_else {
        if enable_else_folder(cx, out, idx, aid) {
            state.set_openness(aid, true);
            state.set_openness(ActionId::else_folder(aid), true);
        }
    }
    if let Some(aid) = rows.toggle_disabled {
        toggle_action_disabled(cx, out, idx, aid);
    }
    if let Some(else_id) = rows.hide_else {
        hide_else_folder(cx, out, idx, else_id);
        state.set_selected(cx.tree.selected_actions.clone());
    }
}

/// Feed row hover to the action tip; a finished swipe-to-edit opens it.
fn feed_row_hover(
    cx: &mut MacroTreeCtx<'_>,
    ui: &egui::Ui,
    idx: usize,
    events: &[(ActionId, RowInteraction)],
    swipe_done: Option<(ActionId, SwipeAction)>,
) {
    let pointer = ui.ctx().pointer_interact_pos();
    let mut any_view_hover = false;
    let swiping =
        matches!(cx.tree.drag_mode, TreeDragMode::Swipe(_)) || cx.tree.swipe_settle.is_some();
    // Prefer edit-open from any row; otherwise last hovered wins for view.
    for (aid, interaction) in events.iter().filter(|_| !swiping) {
        if interaction.hovered || interaction.pointer_in_row {
            any_view_hover = true;
        }
        if let Some(action) = cx.macros[idx].root.find_by_id(*aid) {
            let action = action.clone();
            crate::action_tooltip::ingest_row(&mut cx.tree.tooltip, &action, *interaction, pointer);
        }
    }
    crate::action_tooltip::end_hover_pass(&mut cx.tree.tooltip, any_view_hover);
    if let Some((aid, SwipeAction::Edit)) = swipe_done {
        if let Some(action) = cx.macros[idx].root.find_by_id(aid) {
            let action = action.clone();
            let anchor = events
                .iter()
                .find(|(id, _)| *id == aid)
                .map_or(egui::pos2(40.0, 40.0), |(_, r)| r.row_rect.left_bottom());
            cx.tree.tooltip.open_edit(&action, anchor);
        }
    }
}

/// Paint the action tip; a saved edit records undo and persists, a cancelled
/// provisional insert is dropped.
fn show_action_tip(cx: &mut MacroTreeCtx<'_>, out: &mut MacroTreeOut, ui: &egui::Ui, idx: usize) {
    let is_dark = ui.visuals().dark_mode;
    let selected = cx.tree.selected_actions.clone();
    let name = cx.macros[idx].name.clone();
    let catalog = cx.catalog;
    let icons = &mut *cx.icons;
    let previews = &mut *cx.previews;
    let macros: Vec<(String, Vec<String>)> = cx
        .macros
        .iter()
        .map(|m| (m.name.clone(), m.tags.clone()))
        .collect();
    // Snapshot before tooltip may mutate; record via borrow-split.
    let mut pending_record: Option<TreeSnapshot> = None;
    let meta_for_snap = {
        let m = &cx.macros[idx];
        Macro {
            name: m.name.clone(),
            root: sqyre_domain::root_loop(vec![]),
            global_delay: m.global_delay,
            keyboard_delay: m.keyboard_delay,
            mouse_delay: m.mouse_delay,
            hotkey: m.hotkey.clone(),
            hotkey_trigger: m.hotkey_trigger,
            tags: m.tags.clone(),
            variable_decls: m.variable_decls.clone(),
            variables: Default::default(),
        }
    };
    let known_vars = cx.tree.known_vars_cached(&cx.macros[idx]).clone();
    let discarded = {
        let macro_ = &mut cx.macros[idx];
        let mut tip_ui = TipUiCtx {
            paint: CatalogPaint {
                catalog,
                icons,
                previews,
            },
            theme: VarTheme {
                known_vars: &known_vars,
                is_dark,
            },
            bridges: RecordBridges {
                chord_record: &mut *cx.chord_record,
                macro_hotkeys: cx.macro_hotkeys,
                screen_click: cx.screen_click,
            },
        };
        crate::action_tooltip::show(
            &mut cx.tree.tooltip,
            ui.ctx(),
            macro_,
            &macros,
            &mut tip_ui,
            |root_before| {
                if pending_record.is_none() {
                    if let Ok(snap) = TreeHistory::take_snapshot_parts(
                        root_before,
                        &meta_for_snap,
                        selected.clone(),
                    ) {
                        pending_record = Some(snap);
                    }
                }
            },
        )
    };
    if let Some(snap) = pending_record {
        cx.tree
            .histories
            .entry(name.clone())
            .or_default()
            .push_snapshot(snap);
        cx.tree.invalidate_paint_cache();
        // Saved an edit (including first save of a provisional insert).
        out.persist = true;
    }
    if !discarded.is_empty() {
        discard_provisional_actions(cx, idx, &discarded);
    }
}

/// TreeView selection, drag markers, and reorder drops (including the void
/// under the last row).
fn apply_tree_actions(
    cx: &mut MacroTreeCtx<'_>,
    out: &mut MacroTreeOut,
    ui: &mut egui::Ui,
    id: egui::Id,
    idx: usize,
    painted: PaintedTree,
) {
    let running = cx.running;
    let root_aid = cx.macros[idx].root.id;
    let PaintedTree {
        actions,
        content_rect,
        viewport,
        ..
    } = painted;
    let mut pending_move: Option<(Vec<ActionId>, ActionId, InsertSlot)> = None;
    let gesture_blocked = matches!(
        cx.tree.drag_mode,
        TreeDragMode::Scroll | TreeDragMode::Swipe(_)
    );
    // Release clears Reorder→Idle before this loop, so a real drop still lands.
    // Scroll/Swipe stay set until after this loop so their drag_stopped cannot move.
    let reorder_blocked = running || gesture_blocked;
    for action in actions {
        match action {
            TreeAction::SetSelected(sel) => {
                cx.tree.selected_actions = sel;
                // Focus the tree (not surrender): yellow selection needs has_focus,
                // and taking focus clears any TextEdit so Ctrl+C/V hit tree shortcuts.
                ui.memory_mut(|m| m.request_focus(id));
            }
            TreeAction::Move(dnd) => {
                if reorder_blocked {
                    continue;
                }
                let target_aid = dnd.target;
                let Some(slot) = crate::tree::dnd::insert_slot_from_dir_position(dnd.position)
                else {
                    continue;
                };
                pending_move = Some((dnd.source, target_aid, slot));
            }
            TreeAction::Drag(dnd) => {
                if gesture_blocked {
                    dnd.remove_drop_marker(ui);
                    continue;
                }
                // Disallow dropping a node into itself / a descendant while dragging.
                let target_aid = dnd.target;
                if crate::tree::dnd::is_invalid_tree_drop_any(
                    &cx.macros[idx].root,
                    &dnd.source,
                    target_aid,
                ) {
                    dnd.remove_drop_marker(ui);
                }
            }
            TreeAction::DragExternal(dnd)
                if root_tail_void_drop(
                    &cx.macros[idx].root,
                    root_aid,
                    content_rect,
                    viewport,
                    dnd.position,
                    &dnd.source,
                    reorder_blocked,
                ) =>
            {
                paint_root_tail_drop_marker(ui, content_rect, viewport);
            }
            TreeAction::MoveExternal(dnd)
                if root_tail_void_drop(
                    &cx.macros[idx].root,
                    root_aid,
                    content_rect,
                    viewport,
                    dnd.position,
                    &dnd.source,
                    reorder_blocked,
                ) =>
            {
                pending_move = Some((dnd.source, root_aid, InsertSlot::Last));
            }
            _ => {}
        }
    }
    if let Some((sources, parent, slot)) = pending_move {
        if !sources.is_empty() {
            let history_name = cx.macros[idx].name.clone();
            let history_before = cx.tree.histories.get(&history_name).cloned();
            record_tree_mutation(cx, idx);
            match cx.macros[idx].root.move_actions(&sources, parent, slot) {
                Ok(()) => {
                    out.persist = true;
                }
                Err(_) => {
                    // The rejected move changed neither tree nor history.
                    match history_before {
                        Some(history) => {
                            cx.tree.histories.insert(history_name, history);
                        }
                        None => {
                            cx.tree.histories.remove(&history_name);
                        }
                    }
                    cx.tree.invalidate_paint_cache();
                }
            }
        }
    }
}

/// End of frame: settle the drag mode, keep Logs on the selection, Delete key.
fn finish_frame(
    cx: &mut MacroTreeCtx<'_>,
    out: &mut MacroTreeOut,
    ui: &mut egui::Ui,
    id: egui::Id,
    idx: usize,
    state: &mut TreeViewState<ActionId>,
) {
    // Finish deferred Scroll/Swipe→Idle now that TreeView Move/Drag are handled.
    if matches!(
        cx.tree.drag_mode,
        TreeDragMode::Scroll | TreeDragMode::Swipe(_)
    ) && !ui.input(|i| i.pointer.primary_down())
    {
        cx.tree.drag_mode = TreeDragMode::Idle;
    }

    // The open Logs window follows the primary selected action — clicking the
    // tree changes which action's logs are shown.
    if cx.logs_window.is_some() {
        if let Some(&sel) = cx.tree.selected_actions.last() {
            if cx.macros[idx].root.find_by_id(sel).is_some() {
                *cx.logs_window = Some(sel);
            }
        }
    }

    // Delete removes the current selection (same nodes the row menu deletes).
    // Runs after TreeView selection changes so the key sees this frame's rows.
    if tree_delete_key(cx, ui, id) {
        let ids = cx.tree.selected_actions.clone();
        if remove_actions(cx, out, idx, &ids) {
            state.set_selected(cx.tree.selected_actions.clone());
        }
    }
}

/// A reorder release in the empty pane under the tree appends to the root.
fn root_tail_void_drop(
    root: &Action,
    root_id: ActionId,
    content: egui::Rect,
    viewport: egui::Rect,
    pos: egui::Pos2,
    sources: &[ActionId],
    reorder_blocked: bool,
) -> bool {
    !reorder_blocked
        && !sources.is_empty()
        && crate::tree::dnd::pointer_in_tree_tail_void(content, viewport, pos)
        && !crate::tree::dnd::is_invalid_tree_drop_any(root, sources, root_id)
}

/// Same stroke as `egui_ltreeview`'s between-row marker, drawn under the last row.
fn paint_root_tail_drop_marker(ui: &egui::Ui, content: egui::Rect, viewport: egui::Rect) {
    const DROP_LINE_HEIGHT: f32 = 3.0;
    let line = egui::Rect::from_x_y_ranges(
        content.x_range(),
        egui::Rangef::point(content.bottom()).expand(DROP_LINE_HEIGHT * 0.5),
    )
    .intersect(viewport);
    if line.width() <= 0.0 || line.height() <= 0.0 {
        return;
    }
    ui.painter().rect_filled(
        line,
        ui.visuals().widgets.active.corner_radius,
        crate::theme::tokens().accent_selected.linear_multiply(0.6),
    );
}

#[cfg(test)]
mod highlight_ui_tests {
    use super::*;
    use sqyre_domain::{ActionKind, PressState};
    use sqyre_ports::HighlightSnapshot;
    use std::collections::HashMap;

    #[test]
    fn row_highlight_prefers_cursor_over_zero_fill() {
        let id = ActionId::new();
        let mut fills = HashMap::new();
        fills.insert(id, 0.0);
        let snap = HighlightSnapshot {
            macro_name: "m".into(),
            cursor: Some(id),
            fills,
        };
        assert!(matches!(
            row_highlight("m", id, &snap),
            RowHighlight::Cursor
        ));
    }

    #[test]
    fn row_highlight_uses_fill_when_progressed() {
        let id = ActionId::new();
        let mut fills = HashMap::new();
        fills.insert(id, 0.4);
        let snap = HighlightSnapshot {
            macro_name: "m".into(),
            cursor: Some(id),
            fills,
        };
        assert!(matches!(
            row_highlight("m", id, &snap),
            RowHighlight::Fill(f) if (f - 0.4).abs() < f32::EPSILON
        ));
    }

    #[test]
    fn row_highlight_requires_matching_macro() {
        let id = ActionId::new();
        let snap = HighlightSnapshot {
            macro_name: "other".into(),
            cursor: Some(id),
            fills: HashMap::new(),
        };
        assert!(matches!(row_highlight("m", id, &snap), RowHighlight::None));
    }

    #[test]
    fn else_owner_highlight_when_else_selected() {
        let id = ActionId::new();
        assert_eq!(
            else_owner_highlight(id, Some(ActionId::else_folder(id))),
            RowHighlight::Owner
        );
        assert_eq!(
            else_owner_highlight(id, Some(ActionId::new())),
            RowHighlight::None
        );
        assert_eq!(else_owner_highlight(id, None), RowHighlight::None);
    }

    #[test]
    fn else_folder_highlight_when_owner_selected() {
        let id = ActionId::new();
        assert_eq!(else_folder_highlight(id, Some(id)), RowHighlight::Owner);
        assert_eq!(
            else_folder_highlight(id, Some(ActionId::else_folder(id))),
            RowHighlight::None
        );
        assert_eq!(else_folder_highlight(id, None), RowHighlight::None);
    }

    #[test]
    fn press_pair_highlight_marks_opposite_same_key() {
        let down = Action::new(ActionKind::Key {
            key: sqyre_domain::Key::Ctrl,
            state: PressState::Down,
        });
        let up = Action::new(ActionKind::Key {
            key: sqyre_domain::Key::Ctrl,
            state: PressState::Up,
        });
        let other = Action::new(ActionKind::Key {
            key: sqyre_domain::Key::Alt,
            state: PressState::Up,
        });
        assert_eq!(press_pair_highlight(&up, Some(&down)), RowHighlight::Owner);
        assert_eq!(press_pair_highlight(&down, Some(&up)), RowHighlight::Owner);
        assert_eq!(
            press_pair_highlight(&other, Some(&down)),
            RowHighlight::None
        );
        assert_eq!(press_pair_highlight(&down, Some(&down)), RowHighlight::None);
        assert_eq!(press_pair_highlight(&up, None), RowHighlight::None);
    }
}

#[cfg(test)]
mod else_visibility_tests {
    use super::flattened_visible_ids;
    use sqyre_domain::{root_loop, Action, ActionId, ActionKind, ScalarValue};

    fn conditional(else_actions: Vec<Action>) -> Action {
        Action::new(ActionKind::Conditional {
            condition: sqyre_domain::ConditionBlock::default(),
            subactions: Vec::new(),
            else_actions,
        })
    }

    #[test]
    fn else_folder_stays_out_of_the_visible_tree_until_enabled() {
        let mut action = conditional(Vec::new());
        let id = action.id;
        let else_id = ActionId::else_folder(id);
        let root = root_loop(vec![action.clone()]);
        assert!(
            !flattened_visible_ids(&root).contains(&else_id),
            "a new If does not show Else"
        );

        assert!(action.enable_else_folder());
        let root = root_loop(vec![action.clone()]);
        assert!(flattened_visible_ids(&root).contains(&else_id));

        let child = Action::new(ActionKind::timed_wait(ScalarValue::Int(1)));
        let child_id = child.id;
        action.else_children_mut().unwrap().push(child);
        assert!(action.disable_else_folder());
        let root = root_loop(vec![action.clone()]);
        let visible = flattened_visible_ids(&root);
        assert!(!visible.contains(&else_id));
        assert!(!visible.contains(&child_id));
        assert!(root.find_by_id(child_id).is_some());
    }
}
