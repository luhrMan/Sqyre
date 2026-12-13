//! The action tree over `egui_ltreeview`: rows, selection, openness
//! and drag-and-drop are the tree view's, keyed by the node's `Path`.
//! A drop becomes a domain `TreeNodeRef` list plus an `InsertSlot`;
//! the Else folder is a tree-view row, never a domain id.

use std::collections::HashMap;

use egui_ltreeview::{
    Action as TreeAction, DirPosition, NodeBuilder, TreeView, TreeViewBuilder, TreeViewState,
};
use sqyre_next_domain::{kind, EntityId, InsertSlot, TreeNodeRef};

use crate::path::Path;
use crate::widgets::icon::{self, ActionIconSpec};

/// One tree-view node id: an action, or an action's Else folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TreeNode {
    Action(EntityId<kind::Action>),
    Else(EntityId<kind::Action>),
}

impl TreeNode {
    /// The action this node belongs to.
    pub fn owner(self) -> EntityId<kind::Action> {
        match self {
            Self::Action(id) | Self::Else(id) => id,
        }
    }

    /// The list this node names when dropped onto: an action's
    /// children, or its Else list.
    pub fn list(self) -> TreeNodeRef {
        match self {
            Self::Action(id) => TreeNodeRef::Action(id),
            Self::Else(id) => TreeNodeRef::ElseFolder { parent_id: id },
        }
    }
}

/// One flattened row, in pre-order, built by the app from its cached
/// tree (derived data reaches the walk already made).
#[derive(Clone, Debug)]
pub struct TreeRow {
    pub node: TreeNode,
    pub label: String,
    pub icon: ActionIconSpec,
    /// The list containing this row (where a beside-drop lands).
    pub containing_list: TreeNodeRef,
    pub depth: usize,
    pub disabled: bool,
    pub is_dir: bool,
}

/// A completed drag move, ready to commit as one `Op::move_action`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeMove {
    pub source: EntityId<kind::Action>,
    pub to: TreeNodeRef,
    pub slot: InsertSlot,
}

/// What one tree frame produced.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeOutcome {
    /// Selection changed to this action (an Else row selects its owner).
    pub selected: Option<EntityId<kind::Action>>,
    /// A drop completed.
    pub moved: Option<TreeMove>,
}

struct Rows<'a> {
    rows: &'a [TreeRow],
    icon_side: f32,
    weak_color: egui::Color32,
    text_color: egui::Color32,
}

impl Rows<'_> {
    fn label_ui(&self, row: &TreeRow) -> impl FnMut(&mut egui::Ui) {
        let icon = row.icon.clone();
        let label = row.label.clone();
        let side = self.icon_side;
        let weak = self.weak_color;
        let text = self.text_color;
        let disabled = row.disabled;
        move |ui: &mut egui::Ui| {
            let label = label.clone();
            ui.horizontal(|ui| {
                icon::action_icon(ui, &icon, side, if disabled { weak } else { text });
                if disabled {
                    ui.label(egui::RichText::new(label).color(weak));
                } else {
                    ui.label(label);
                }
            });
        }
    }
}

/// Show the tree in a vertical scroll area. `selected` syncs the tree
/// view's selection to the app's; the outcome reports changes.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn tree_view(
    ui: &mut egui::Ui,
    path: &Path,
    rows: &[TreeRow],
    selected: Option<EntityId<kind::Action>>,
    icon_side: f32,
) -> TreeOutcome {
    let id = ui.make_persistent_id(path);
    let mut state = TreeViewState::<TreeNode>::load(ui, id).unwrap_or_default();
    if let Some(selected) = selected {
        let node = TreeNode::Action(selected);
        if state.selected() != &[node] {
            state.set_one_selected(node);
        }
    }
    let row_height = ui.spacing().interact_size.y.max(icon_side);
    let by_node: HashMap<TreeNode, usize> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| (row.node, index))
        .collect();
    let view = Rows {
        rows,
        icon_side,
        weak_color: ui.visuals().weak_text_color(),
        text_color: ui.visuals().text_color(),
    };
    let mut outcome = TreeOutcome::default();
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let (_response, actions) = TreeView::new(id)
                .allow_multi_selection(false)
                .allow_drag_and_drop(true)
                .show_state(ui, &mut state, |builder| {
                    let mut pos = 0;
                    build_level(builder, &view, &mut pos, 0, row_height);
                });
            for action in &actions {
                match action {
                    TreeAction::SetSelected(nodes) => {
                        if let Some(node) = nodes.first() {
                            outcome.selected = Some(node.owner());
                        }
                    }
                    TreeAction::Activate(activate) => {
                        if let Some(node) = activate.selected.first() {
                            outcome.selected = Some(node.owner());
                        }
                    }
                    TreeAction::Move(dnd) => {
                        if let Some(mv) = map_move(dnd, rows, &by_node) {
                            outcome.moved = Some(mv);
                        }
                    }
                    TreeAction::Drag(dnd) => {
                        if is_invalid_drop(dnd, rows, &by_node) {
                            dnd.remove_drop_marker(ui);
                        }
                    }
                    TreeAction::DragExternal(_) | TreeAction::MoveExternal(_) => {}
                }
            }
        });
    state.store(ui, id);
    outcome
}

fn build_level(
    builder: &mut TreeViewBuilder<'_, TreeNode>,
    view: &Rows<'_>,
    pos: &mut usize,
    depth: usize,
    row_height: f32,
) {
    while *pos < view.rows.len() && view.rows[*pos].depth == depth {
        let row = &view.rows[*pos];
        *pos += 1;
        if row.is_dir {
            let is_open = builder.node(
                NodeBuilder::dir(row.node)
                    .height(row_height)
                    .drop_allowed(true)
                    .label_ui(view.label_ui(row)),
            );
            if is_open {
                build_level(builder, view, pos, depth + 1, row_height);
            }
            builder.close_dir();
        } else {
            builder.node(
                NodeBuilder::leaf(row.node)
                    .height(row_height)
                    .label_ui(view.label_ui(row)),
            );
        }
    }
}

fn containing_list(
    node: TreeNode,
    rows: &[TreeRow],
    by_node: &HashMap<TreeNode, usize>,
) -> Option<TreeNodeRef> {
    let index = by_node.get(&node)?;
    Some(rows[*index].containing_list)
}

fn map_move(
    dnd: &egui_ltreeview::DragAndDrop<TreeNode>,
    rows: &[TreeRow],
    by_node: &HashMap<TreeNode, usize>,
) -> Option<TreeMove> {
    let source = match dnd.source.first()? {
        TreeNode::Action(id) => *id,
        TreeNode::Else(_) => return None,
    };
    let (to, slot) = match dnd.position {
        DirPosition::First => (dnd.target.list(), InsertSlot::First),
        DirPosition::Last => (dnd.target.list(), InsertSlot::Last),
        DirPosition::Before(sibling) => match sibling {
            TreeNode::Action(id) => (
                containing_list(sibling, rows, by_node)?,
                InsertSlot::Before(id),
            ),
            // Before the Else folder row is the end of the owner's children.
            TreeNode::Else(owner) => (TreeNodeRef::Action(owner), InsertSlot::Last),
        },
        DirPosition::After(sibling) => match sibling {
            TreeNode::Action(id) => (
                containing_list(sibling, rows, by_node)?,
                InsertSlot::After(id),
            ),
            // After the Else folder row is the end of the Else list.
            TreeNode::Else(owner) => (
                TreeNodeRef::ElseFolder { parent_id: owner },
                InsertSlot::Last,
            ),
        },
    };
    Some(TreeMove { source, to, slot })
}

/// True when dropping any source onto the target would nest a node
/// into itself or a descendant (checked against row parentage; the
/// Else folder's owner counts as its subtree root).
fn is_invalid_drop(
    dnd: &egui_ltreeview::DragAndDrop<TreeNode>,
    rows: &[TreeRow],
    by_node: &HashMap<TreeNode, usize>,
) -> bool {
    let target = dnd.target.owner();
    dnd.source.iter().any(|source| {
        let source = source.owner();
        if source == target {
            return true;
        }
        // Walk the target's ancestors by depth: a row is inside the
        // source when a shallower preceding row is the source.
        let Some(&target_index) = by_node.get(&dnd.target) else {
            return false;
        };
        let mut depth = rows[target_index].depth;
        let mut index = target_index;
        while index > 0 && depth > 0 {
            index -= 1;
            if rows[index].depth < depth {
                if rows[index].node.owner() == source && rows[index].depth == depth - 1 {
                    return true;
                }
                depth = rows[index].depth;
            }
        }
        false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_onto_else_folder_names_its_list() {
        let owner = EntityId::new();
        assert_eq!(
            TreeNode::Else(owner).list(),
            TreeNodeRef::ElseFolder { parent_id: owner }
        );
        assert_eq!(TreeNode::Else(owner).owner(), owner);
    }
}
