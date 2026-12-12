//! Build the egui_ltreeview nodes for a macro, including Else folders.

use super::*;

/// What the painted rows asked for this frame; applied after TreeView.
#[derive(Default)]
pub(super) struct RowOutputs {
    pub(super) open_logs: Option<ActionId>,
    pub(super) delete_action: Option<ActionId>,
    pub(super) add_else: Option<ActionId>,
    pub(super) toggle_disabled: Option<ActionId>,
    pub(super) hide_else: Option<ActionId>,
    /// Every painted row's geometry and pointer state.
    pub(super) events: Vec<(ActionId, RowInteraction)>,
    /// The run-follow target was scrolled into view.
    pub(super) scrolled_follow: bool,
}

/// Row outputs + shared paint context threaded through the recursive
/// action-tree walk.
pub(super) struct TreeWalk<'a> {
    pub(super) out: &'a mut RowOutputs,
    pub(super) tree: &'a mut TreePaint<'a>,
    pub(super) scroll_to: Option<ActionId>,
    pub(super) interact_y: f32,
    /// Actions whose parent cannot hold them, with why.
    pub(super) misplaced: Vec<(ActionId, sqyre_validate::ValidateError)>,
}

pub(super) fn build_tree(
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
        let mut validation_error = sqyre_validate::validate_action(action, Some(tree.active_macro))
            .err()
            .map(|e| e.to_string());
        if let Some((_, placement)) = walk.misplaced.iter().find(|(id, _)| *id == action_id) {
            validation_error = Some(placement.to_string());
        }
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
            walk.out.scrolled_follow = true;
        }
        match interaction.action {
            RowAction::Logs => walk.out.open_logs = Some(action_id),
            RowAction::Delete => walk.out.delete_action = Some(action_id),
            RowAction::AddElse => walk.out.add_else = Some(action_id),
            RowAction::ToggleDisabled => walk.out.toggle_disabled = Some(action_id),
            RowAction::Edit | RowAction::None | RowAction::HideElse => {}
        }
        walk.out.events.push((action_id, interaction));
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

pub(super) fn build_else_dir(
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
                            egui::RichText::new(format!(
                                "Else {}",
                                crate::layout::count_text(else_count)
                            ))
                            .strong(),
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
                    walk.out.scrolled_follow = true;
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
                    walk.out.hide_else = Some(else_id);
                }
                let menu_idle = menu_action == RowAction::None;
                walk.out.events.push((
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
