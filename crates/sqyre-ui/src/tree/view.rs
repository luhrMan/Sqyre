//! Macro action tree: TreeView, DnD/scroll gestures, row chrome wiring,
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

/// What the macro tree reads and edits.
pub struct MacroTreeCtx<'a> {
    pub tree: &'a mut crate::tree::state::TreeState,
    pub macros: &'a mut [Macro],
    /// Selected macro index (clamped here).
    pub selected_macro: &'a mut usize,
    pub catalog: sqyre_persist::CatalogView<'a>,
    pub icons: &'a mut crate::icons::cache::IconCache,
    pub previews: &'a mut crate::preview_tooltip::PreviewTooltipCache,
    pub key_record: &'a mut crate::record::key::KeyRecordUi,
    pub hotkey_record: &'a mut crate::record::hotkey::HotkeyRecordUi,
    pub macro_hotkeys: &'a sqyre_hotkeys::MacroHotkeyBridge,
    pub screen_click: &'a sqyre_hotkeys::ScreenClickBridge,
    /// Run highlight for this frame.
    pub hl_snap: sqyre_ports::HighlightSnapshot,
    pub running: bool,
    /// Rows offer "Logs" (saved meta images on).
    pub show_logs: bool,
    pub pending_scale: Option<&'a crate::layout::ViewportScaleEvent>,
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

/// Match egui `ScrollArea` kinetic scrolling (points / second).
const TREE_SCROLL_STOP_SPEED: f32 = 20.0;
/// Match egui `ScrollArea` friction (points / second²).
const TREE_SCROLL_FRICTION: f32 = 1000.0;
pub fn show(
    cx: &mut MacroTreeCtx<'_>,
    ui: &mut egui::Ui,
    force_openness: Option<bool>,
) -> MacroTreeOut {
    let mut out = MacroTreeOut::default();
    let out = &mut out;
    let running = cx.running;
    let idx = (*cx.selected_macro).min(cx.macros.len().saturating_sub(1));
    *cx.selected_macro = idx;

    let mut open_logs: Option<ActionId> = None;
    let mut delete_action: Option<ActionId> = None;
    let mut add_else: Option<ActionId> = None;
    let mut toggle_disabled: Option<ActionId> = None;
    let mut hide_else: Option<ActionId> = None;
    let mut row_events: Vec<(ActionId, RowInteraction)> = Vec::new();
    let is_dark = ui.visuals().dark_mode;
    let root_aid = cx.macros[idx].root.id;
    let macro_name = cx.macros[idx].name.clone();
    let hl_snap = cx.hl_snap.clone();
    let id = ui.make_persistent_id(("macro_tree", idx));
    let mut state = TreeViewState::<ActionId>::load(ui, id).unwrap_or_default();
    if let Some(open) = force_openness {
        set_all_branches_openness(&cx.macros[idx].root, &mut state, open);
    }
    sync_execution_expand(
        running,
        &cx.macros[idx].root,
        &mut state,
        &mut cx.tree.exec_fully_expanded,
        &mut cx.tree.pre_exec_closed,
        &mut cx.tree.last_exec_follow,
    );
    let follow = highlight_follow_target(&hl_snap);
    let scroll_to = follow.filter(|id| cx.tree.last_exec_follow != Some(*id));
    let mut scrolled_follow = false;
    let mut swipe_done: Option<(ActionId, SwipeAction)> = None;
    // Painted tree vs the scroll pane. The gap under the rows is not a node;
    // a reorder drag there is an insert at the end of the root.
    let mut tree_content_rect = egui::Rect::NOTHING;
    let mut tree_viewport = egui::Rect::NOTHING;
    let actions = ui
        .scope(|ui| {
            // Custom drag-scroll below (DnD handle vs content); disable egui drag.
            // Vertical only: action rows clip to the visible pane width, so an H-bar
            // would only reflect egui_ltreeview's min_width ratchet (see new_child
            // below). auto_shrink false keeps the viewport filled when content is short.
            let scroll_out = (crate::layout::sqyre_scroll_area(
                crate::layout::ScrollAxis::Vertical,
                crate::layout::DragScroll::Never,
            )
            .id_salt("macro_tree_scroll")
            .scroll_source(crate::layout::SCROLL_SOURCE_NO_DRAG)
            .auto_shrink([false, false]))
            .show(ui, |ui| {
                // Decide reorder vs drag-scroll before TreeView so
                // allow_drag_and_drop can suppress a non-handle drag.
                let (primary_down, primary_released, pointer_delta, pointer_vel_y, dt) =
                    ui.input(|i| {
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
                        if let Some(dx) = ui.input(|i| {
                            Some(i.pointer.latest_pos()?.x - i.pointer.press_origin()?.x)
                        }) {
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
                    ui.scroll_with_delta_animation(
                        pointer_delta,
                        egui::style::ScrollAnimation::none(),
                    );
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

                let show_logs = cx.show_logs;
                let catalog = cx.catalog;
                let icons = &mut *cx.icons;
                let root = &cx.macros[idx].root;
                let root_children = root.children();
                if root_children.is_empty() {
                    let _ = crate::widgets::empty_state(
                        ui,
                        "No actions yet",
                        Some("Use Add Action to build this macro."),
                        None,
                        None,
                    );
                }
                let known_vars = cx.tree.known_vars_cached(&cx.macros[idx]).clone();
                let interact_y = crate::layout::metrics::row_height(ui);
                let primary_id = cx.tree.selected_actions.last().copied();
                let selected_action = primary_id.and_then(|id| root.find_by_id(id));
                let paint_revision = cx.tree.paint_revision;
                let mut tree_paint = TreePaint {
                    catalog,
                    icons,
                    theme: VarTheme {
                        known_vars: &known_vars,
                        is_dark,
                    },
                    active_macro: &cx.macros[idx],
                    macro_name: &macro_name,
                    hl_snap: &hl_snap,
                    selected: &cx.tree.selected_actions,
                    selected_action,
                    pills_cache: &mut cx.tree.pills_cache,
                    paint_revision,
                    show_logs,
                    swipe: match cx.tree.drag_mode {
                        TreeDragMode::Swipe(aid) if primary_down => {
                            Some((aid, crate::tree::swipe::rubber_band(cx.tree.swipe_dx)))
                        }
                        _ => cx.tree.swipe_settle.map(|s| (s.aid, s.offset)),
                    },
                };
                // egui_ltreeview sizes to max(available, content) and ratchets
                // `state.min_width` upward only. A vertical ScrollArea with
                // auto_shrink(false) would adopt that width and stretch the
                // pane (or, with ScrollArea::both, show an extreme H-bar).
                // Paint in a new_child so the ratchet cannot advance the
                // ScrollArea; claim only the viewport width (rows already
                // clip to the visible edge). Cap available height so the
                // tree sizes to its nodes (same as the vertical scrollbar
                // fix); allocate_rect still grows content for V-scroll.
                let viewport_w = ui.available_width().max(1.0);
                let tree_origin = ui.cursor().min;
                let tree_max =
                    egui::Rect::from_min_size(tree_origin, egui::vec2(viewport_w, f32::INFINITY));
                let mut tree_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(tree_max)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                tree_ui.set_clip_rect(tree_max.intersect(ui.clip_rect()));
                tree_ui.set_max_width(viewport_w);
                tree_ui.set_max_height(0.0);
                // egui_ltreeview Hook indent clamps against an unnormalized clip rect
                // and panics when that rect is inverted (window resize / collapse).
                // Upstream #47 added normalize_rect but missed one Hook clamp site.
                // Skip the frame when invisible rather than panic.
                let tree_actions = if tree_ui.clip_rect().is_negative() {
                    Vec::new()
                } else {
                    let (_, tree_actions) = TreeView::new(id)
                        .allow_drag_and_drop(allow_dnd)
                        .allow_multi_selection(true)
                        .default_node_height(Some(crate::layout::metrics::default_row_height(
                            interact_y,
                        )))
                        .show_state(
                            &mut tree_ui,
                            &mut state,
                            |builder: &mut TreeViewBuilder<'_, ActionId>| {
                                // Invisible flattened root so top-level rows have a parent for DnD
                                // Root loop is not painted.
                                builder.node(
                                    NodeBuilder::dir(root_aid)
                                        .flatten(true)
                                        .drop_allowed(true)
                                        .default_open(true),
                                );
                                let mut walk = TreeWalk {
                                    open_logs: &mut open_logs,
                                    delete_action: &mut delete_action,
                                    add_else: &mut add_else,
                                    toggle_disabled: &mut toggle_disabled,
                                    hide_else: &mut hide_else,
                                    row_events: &mut row_events,
                                    tree: &mut tree_paint,
                                    scroll_to,
                                    scrolled_follow: &mut scrolled_follow,
                                    interact_y,
                                };
                                for child in root_children {
                                    build_tree(builder, child, &mut walk, false);
                                }
                                builder.close_dir();
                            },
                        );
                    tree_actions
                };
                let content_h = tree_ui.min_size().y.max(1.0);
                tree_content_rect =
                    egui::Rect::from_min_size(tree_origin, egui::vec2(viewport_w, content_h));
                // Claim viewport width only — do not import TreeView's
                // ratcheted min_width into ScrollArea content_size.
                ui.allocate_exact_size(egui::vec2(viewport_w, content_h), egui::Sense::hover());
                // Off-clip rows skip label_ui — estimate Y so ScrollArea can still follow.
                if let Some(target) = scroll_to {
                    if !scrolled_follow {
                        if let Some(row_i) = flattened_visible_index(root, target) {
                            let row_h = crate::layout::metrics::row_height(&tree_ui)
                                + tree_ui.spacing().item_spacing.y;
                            let y = tree_origin.y + row_i as f32 * row_h;
                            let rect = egui::Rect::from_min_size(
                                egui::pos2(tree_origin.x, y),
                                egui::vec2(viewport_w, row_h),
                            );
                            ui.scroll_to_rect(rect, Some(egui::Align::Center));
                            scrolled_follow = true;
                        }
                    }
                }
                tree_actions
            });
            // Match egui ScrollArea: kill kinetic coast when offset clamps.
            // Positive scroll_with_delta.y decreases offset (toward top).
            tree_viewport = scroll_out.inner_rect;
            let max_offset_y =
                (scroll_out.content_size.y - scroll_out.inner_rect.height()).max(0.0);
            let y = scroll_out.state.offset.y;
            if (y <= 0.0 && cx.tree.scroll_vel > 0.0)
                || (y >= max_offset_y && cx.tree.scroll_vel < 0.0)
            {
                cx.tree.scroll_vel = 0.0;
            }
            scroll_out.inner
        })
        .inner;
    if scrolled_follow {
        cx.tree.last_exec_follow = follow;
    }

    cx.tree.drag_handles.clear();
    cx.tree.swipe_rows.clear();
    for (aid, interaction) in &row_events {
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
    match swipe_done {
        Some((aid, SwipeAction::Delete)) => delete_action = Some(aid),
        Some((_, SwipeAction::Edit)) | None => {}
    }

    // Row overlay is clickthrough (Sense::hover + geometric clicks). When a
    // view tip covers the row, TreeView never sees the click — select here.
    // Skip when TreeView already emitted SetSelected (avoids collapsing multi-select).
    let treeview_set_selected = actions
        .iter()
        .any(|a| matches!(a, TreeAction::SetSelected(_)));
    if !treeview_set_selected {
        let modifiers = ui.input(|i| i.modifiers);
        for (aid, interaction) in &row_events {
            if !interaction.primary_clicked {
                continue;
            }
            apply_overlay_selection(&mut state, &cx.macros[idx].root, *aid, modifiers);
            cx.tree.selected_actions = state.selected().clone();
            // Keep TreeView focused so egui_ltreeview paints selection.bg_fill
            // (Sqyre yellow); unfocused selection falls back to gray.
            ui.memory_mut(|m| m.request_focus(id));
            break;
        }
    }
    if let Some(aid) = open_logs {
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
    if let Some(aid) = add_else {
        if enable_else_folder(cx, out, idx, aid) {
            state.set_openness(aid, true);
            state.set_openness(ActionId::else_folder(aid), true);
        }
    }
    if let Some(aid) = toggle_disabled {
        toggle_action_disabled(cx, out, idx, aid);
    }
    if let Some(else_id) = hide_else {
        hide_else_folder(cx, out, idx, else_id);
        state.set_selected(cx.tree.selected_actions.clone());
    }

    let pointer = ui.ctx().pointer_interact_pos();
    let mut any_view_hover = false;
    let swiping =
        matches!(cx.tree.drag_mode, TreeDragMode::Swipe(_)) || cx.tree.swipe_settle.is_some();
    // Prefer edit-open from any row; otherwise last hovered wins for view.
    for (aid, interaction) in row_events.iter().filter(|_| !swiping) {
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
            let anchor = row_events
                .iter()
                .find(|(id, _)| *id == aid)
                .map_or(egui::pos2(40.0, 40.0), |(_, r)| r.row_rect.left_bottom());
            cx.tree.tooltip.open_edit(&action, anchor);
        }
    }

    {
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
                hotkey_trigger: m.hotkey_trigger.clone(),
                tags: m.tags.clone(),
                variable_decls: m.variable_decls.clone(),
                variables: Default::default(),
            }
        };
        let known_vars = cx.tree.known_vars_cached(&cx.macros[idx]).clone();
        let pending = cx.pending_scale;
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
                    key_record: &mut *cx.key_record,
                    hotkey_record: &mut *cx.hotkey_record,
                    macro_hotkeys: cx.macro_hotkeys,
                    screen_click: cx.screen_click,
                },
                pending_scale: pending,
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
                    tree_content_rect,
                    tree_viewport,
                    dnd.position,
                    &dnd.source,
                    reorder_blocked,
                ) =>
            {
                paint_root_tail_drop_marker(ui, tree_content_rect, tree_viewport);
            }
            TreeAction::MoveExternal(dnd)
                if root_tail_void_drop(
                    &cx.macros[idx].root,
                    root_aid,
                    tree_content_rect,
                    tree_viewport,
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
            record_tree_mutation(cx, idx);
            match cx.macros[idx].root.move_actions(&sources, parent, slot) {
                Ok(()) => {
                    out.persist = true;
                }
                Err(_) => {
                    // Undo the optimistic history push; tree was not changed.
                    if let Some(hist) = cx.tree.histories.get_mut(&cx.macros[idx].name) {
                        hist.pop_last_undo();
                    }
                }
            }
        }
    }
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
    state.store(ui, id);
    std::mem::take(out)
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
        ui.visuals().selection.bg_fill.linear_multiply(0.6),
    );
}

/// True when `id` is a real action the row menu is allowed to delete.
fn action_deletable(root: &Action, id: ActionId) -> bool {
    !id.is_root()
        && matches!(
            root.resolve_tree_id(id),
            Some(sqyre_domain::TreeNodeRef::Action(_))
        )
}

/// Drop `ids` from the selected macro. One undo step. Returns whether anything
/// was removed.
fn remove_actions(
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

fn commit_tree_edit(cx: &mut MacroTreeCtx<'_>, out: &mut MacroTreeOut, idx: usize, changed: bool) {
    if changed {
        out.persist = true;
        return;
    }
    let name = cx.macros[idx].name.clone();
    if let Some(hist) = cx.tree.histories.get_mut(&name) {
        hist.pop_last_undo();
    }
}

fn enable_else_folder(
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

fn toggle_action_disabled(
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

fn hide_else_folder(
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

fn else_subtree_ids(root: &Action, owner_id: ActionId) -> Vec<ActionId> {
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

fn drop_hidden_from_ui(cx: &mut MacroTreeCtx<'_>, hidden: &[ActionId]) {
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

/// Delete key removes the tree selection when this tree owns the keyboard.
fn tree_delete_key(cx: &MacroTreeCtx<'_>, ui: &mut egui::Ui, tree_id: egui::Id) -> bool {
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

fn tree_owns_delete(cx: &MacroTreeCtx<'_>, ui: &egui::Ui, tree_id: egui::Id) -> bool {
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
fn apply_overlay_selection(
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
fn flattened_ids_between(root: &Action, a: ActionId, b: ActionId) -> Vec<ActionId> {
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

fn flattened_visible_ids(root: &Action) -> Vec<ActionId> {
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

fn set_all_branches_openness(root: &Action, state: &mut TreeViewState<ActionId>, open: bool) {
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
fn sync_execution_expand(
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

fn highlight_follow_target(snap: &sqyre_ports::HighlightSnapshot) -> Option<ActionId> {
    if let Some(id) = snap.cursor {
        return Some(id);
    }
    snap.fills
        .iter()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(id, _)| *id)
}

/// 0-based index among painted tree rows with all branches treated as open (exec expand).
fn flattened_visible_index(root: &Action, target: ActionId) -> Option<usize> {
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

/// Mutable outputs + shared paint context threaded through the recursive
/// action-tree walk.
struct TreeWalk<'a> {
    open_logs: &'a mut Option<ActionId>,
    delete_action: &'a mut Option<ActionId>,
    add_else: &'a mut Option<ActionId>,
    toggle_disabled: &'a mut Option<ActionId>,
    hide_else: &'a mut Option<ActionId>,
    row_events: &'a mut Vec<(ActionId, RowInteraction)>,
    tree: &'a mut TreePaint<'a>,
    scroll_to: Option<ActionId>,
    scrolled_follow: &'a mut bool,
    interact_y: f32,
}

fn build_tree(
    builder: &mut TreeViewBuilder<'_, ActionId>,
    action: &Action,
    walk: &mut TreeWalk<'_>,
    ancestor_disabled: bool,
) {
    let action_id = action.id;
    let highlight = row_highlight_for(walk.tree, action);
    let should_scroll = walk.scroll_to == Some(action_id);
    let row_h = crate::tree::chrome::action_row_height(action, walk.interact_y);
    let nested_disabled =
        crate::tree::chrome::row_visually_disabled(action.disabled, ancestor_disabled);

    let handle_row = |ui: &mut egui::Ui, walk: &mut TreeWalk<'_>| {
        let tree = &mut *walk.tree;
        let validation_error = sqyre_validate::validate_action(action, Some(tree.active_macro))
            .err()
            .map(|e| e.to_string());
        let swipe_offset = tree
            .swipe
            .filter(|(id, _)| *id == action_id)
            .map_or(0.0, |(_, dx)| dx);
        let row_min = ui.cursor().min;
        // Match `paint_action_row`: fill to the clip edge; floating bars overlay.
        let row_right = ui.clip_rect().right();
        let swipe_rect =
            egui::Rect::from_min_max(row_min, egui::pos2(row_right, row_min.y + row_h));
        let interaction =
            crate::tree::swipe::paint_row(ui, action_id, swipe_rect, swipe_offset, |ui| {
                crate::tree::chrome::paint_action_row(
                    ui,
                    action,
                    &mut PillPaint {
                        catalog: tree.catalog,
                        icons: tree.icons,
                        theme: tree.theme,
                    },
                    tree.pills_cache,
                    tree.paint_revision,
                    RowChrome {
                        highlight,
                        validation_error: validation_error.as_deref(),
                        show_logs: tree.show_logs,
                        ancestor_disabled,
                    },
                )
            });
        if should_scroll {
            ui.scroll_to_rect(interaction.row_rect, Some(egui::Align::Center));
            *walk.scrolled_follow = true;
        }
        match interaction.action {
            RowAction::Logs => *walk.open_logs = Some(action_id),
            RowAction::Delete => *walk.delete_action = Some(action_id),
            RowAction::AddElse => *walk.add_else = Some(action_id),
            RowAction::ToggleDisabled => *walk.toggle_disabled = Some(action_id),
            RowAction::Edit | RowAction::None | RowAction::HideElse => {}
        }
        walk.row_events.push((action_id, interaction));
    };

    if action.is_branch() {
        let is_open = builder.node(
            NodeBuilder::dir(action_id)
                .drop_allowed(true)
                .height(row_h)
                .label_ui(|ui| {
                    handle_row(ui, walk);
                }),
        );
        if is_open {
            for child in action.children() {
                build_tree(builder, child, walk, nested_disabled);
            }
            if action.else_folder_visible() {
                build_else_dir(builder, action, walk, nested_disabled);
            }
        }
        builder.close_dir();
    } else {
        builder.node(NodeBuilder::leaf(action_id).height(row_h).label_ui(|ui| {
            handle_row(ui, walk);
        }));
    }
}

fn build_else_dir(
    builder: &mut TreeViewBuilder<'_, ActionId>,
    detection: &Action,
    walk: &mut TreeWalk<'_>,
    ancestor_disabled: bool,
) {
    let else_id = ActionId::else_folder(detection.id);
    let else_count = detection
        .else_children()
        .map(|kids| kids.len())
        .unwrap_or(0);
    let row_h = crate::layout::metrics::default_row_height(walk.interact_y);
    let should_scroll = walk.scroll_to == Some(else_id);
    let is_open = builder.node(
        NodeBuilder::dir(else_id)
            .drop_allowed(true)
            .height(row_h)
            .label_ui(|ui| {
                if ancestor_disabled {
                    ui.set_opacity(crate::tree::DISABLED_ROW_OPACITY);
                }
                let resp = help::tip(
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("Else ({else_count})")).strong(),
                        )
                        .selectable(false),
                    ),
                    help::ELSE_BRANCH,
                );
                let mut row_rect = resp.rect;
                row_rect.set_right(ui.max_rect().right());
                crate::tree::chrome::paint_row_highlight(
                    ui,
                    row_rect,
                    else_folder_highlight(detection.id, walk.tree.selected.last().copied()),
                );
                if should_scroll {
                    ui.scroll_to_rect(row_rect, Some(egui::Align::Center));
                    *walk.scrolled_follow = true;
                }
                let menu_id = egui::Id::new(("else_row_menu", ui.layer_id(), else_id));
                let menu_action = crate::widgets::rect_context_menu(
                    ui,
                    menu_id,
                    row_rect,
                    Some(&resp),
                    crate::tree::chrome::else_folder_menu,
                )
                .unwrap_or_default();
                if menu_action == RowAction::HideElse {
                    *walk.hide_else = Some(else_id);
                }
                let menu_idle = menu_action == RowAction::None;
                walk.row_events.push((
                    else_id,
                    RowInteraction {
                        action: menu_action,
                        hovered: resp.hovered() && menu_idle,
                        pointer_in_row: resp.hovered() && menu_idle,
                        double_clicked: false,
                        middle_clicked: false,
                        primary_clicked: resp.clicked() && menu_idle,
                        primary_pressed: menu_idle
                            && resp.hovered()
                            && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary)),
                        row_rect,
                        // Else folders are fixed under their owner — drag scrolls.
                        drag_handle_rects: [egui::Rect::NOTHING; 2],
                    },
                ));
            }),
    );
    if is_open {
        if let Some(else_kids) = detection.else_children() {
            for child in else_kids {
                build_tree(builder, child, walk, ancestor_disabled);
            }
        }
    }
    builder.close_dir();
}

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

fn row_highlight_for(tree: &TreePaint<'_>, action: &Action) -> RowHighlight {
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
            key: "ctrl".into(),
            state: PressState::Down,
        });
        let up = Action::new(ActionKind::Key {
            key: "ctrl".into(),
            state: PressState::Up,
        });
        let other = Action::new(ActionKind::Key {
            key: "alt".into(),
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
