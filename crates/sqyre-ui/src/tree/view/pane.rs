//! The scroll pane: gestures, the TreeView rows, and run-follow scrolling.

use super::gestures::{update_gestures, GestureFrame};
use super::*;

/// One painted frame of the tree, applied by the later stages of [`show`].
pub(super) struct PaintedTree {
    pub(super) actions: Vec<TreeAction<ActionId>>,
    pub(super) rows: RowOutputs,
    pub(super) swipe_done: Option<(ActionId, SwipeAction)>,
    /// Painted tree vs the scroll pane. The gap under the rows is not a node;
    /// a reorder drag there is an insert at the end of the root.
    pub(super) content_rect: egui::Rect,
    pub(super) viewport: egui::Rect,
}

pub(super) fn paint_tree_pane(
    cx: &mut MacroTreeCtx<'_>,
    ui: &mut egui::Ui,
    id: egui::Id,
    idx: usize,
    state: &mut TreeViewState<ActionId>,
    scroll_to: Option<ActionId>,
) -> PaintedTree {
    let is_dark = ui.visuals().dark_mode;
    let root_aid = cx.macros[idx].root.id;
    let macro_name = cx.macros[idx].name.clone();
    let hl_snap = cx.hl_snap.clone();
    let mut rows = RowOutputs::default();
    let mut swipe_done = None;
    let mut content_rect = egui::Rect::NOTHING;
    let mut viewport = egui::Rect::NOTHING;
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
                let GestureFrame {
                    primary_down,
                    allow_dnd,
                    swipe_done: swiped,
                } = update_gestures(cx, ui, idx);
                swipe_done = swiped;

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
                            state,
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
                                    out: &mut rows,
                                    tree: &mut tree_paint,
                                    scroll_to,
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
                content_rect =
                    egui::Rect::from_min_size(tree_origin, egui::vec2(viewport_w, content_h));
                // Claim viewport width only — do not import TreeView's
                // ratcheted min_width into ScrollArea content_size.
                ui.allocate_exact_size(egui::vec2(viewport_w, content_h), egui::Sense::hover());
                // Off-clip rows skip label_ui — estimate Y so ScrollArea can still follow.
                if let Some(target) = scroll_to {
                    if !rows.scrolled_follow {
                        if let Some(row_i) = flattened_visible_index(root, target) {
                            let row_h = crate::layout::metrics::row_height(&tree_ui)
                                + tree_ui.spacing().item_spacing.y;
                            let y = tree_origin.y + row_i as f32 * row_h;
                            let rect = egui::Rect::from_min_size(
                                egui::pos2(tree_origin.x, y),
                                egui::vec2(viewport_w, row_h),
                            );
                            ui.scroll_to_rect(rect, Some(egui::Align::Center));
                            rows.scrolled_follow = true;
                        }
                    }
                }
                tree_actions
            });
            // Match egui ScrollArea: kill kinetic coast when offset clamps.
            // Positive scroll_with_delta.y decreases offset (toward top).
            viewport = scroll_out.inner_rect;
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
    PaintedTree {
        actions,
        rows,
        swipe_done,
        content_rect,
        viewport,
    }
}
