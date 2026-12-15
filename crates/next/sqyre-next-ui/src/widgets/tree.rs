//! The action tree over `egui_ltreeview`: rows, selection, openness
//! and drag-and-drop are the tree view's, keyed by the node's `Path`.
//! A drop becomes a domain `TreeNodeRef` list plus an `InsertSlot`;
//! the Else folder is a tree-view row, never a domain id.

use std::collections::HashMap;

use egui_ltreeview::{
    Action as TreeAction, DirPosition, NodeBuilder, TreeView, TreeViewBuilder, TreeViewState,
};
use sqyre_next_domain::{kind, ActionCategory, EntityId, InsertSlot, TreeNodeRef};
use sqyre_next_theme::{ActionPastels, Color, Line, Radius};

use super::drawn::{Pen, Points};
use crate::path::Path;
use crate::shell::to_egui_color;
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
    /// The action's category: its row paints the pastel type badge
    /// behind the icon. `None` (an Else folder row) paints plain.
    pub category: Option<ActionCategory>,
    /// The list containing this row (where a beside-drop lands).
    pub containing_list: TreeNodeRef,
    pub depth: usize,
    pub disabled: bool,
    pub is_dir: bool,
    /// A problem sits at this row's action or below it (I17: the
    /// mark rolls up the tree). Derived by the app per problems
    /// generation, never computed by the walk.
    pub problem: bool,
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
    /// Alt+Arrow moved the selected action beside its sibling.
    pub kbd_move: Option<TreeMove>,
}

struct Rows<'a> {
    rows: &'a [TreeRow],
    icon_side: Points,
    pastels: ActionPastels,
    weak_color: egui::Color32,
    text_color: egui::Color32,
    danger_color: egui::Color32,
}

/// The pastel fill of `category` (exhaustive: a new category is a
/// new arm here and a new theme field).
fn pastel(category: ActionCategory, pastels: &ActionPastels) -> Color {
    match category {
        ActionCategory::MouseKeyboard => pastels.mouse_keyboard,
        ActionCategory::Detection => pastels.detection,
        ActionCategory::Variables => pastels.variables,
        ActionCategory::ControlFlow => pastels.control_flow,
        ActionCategory::Wait => pastels.wait,
        ActionCategory::Miscellaneous => pastels.miscellaneous,
    }
}

impl Rows<'_> {
    fn label_ui(&self, row: &TreeRow) -> impl FnMut(&mut egui::Ui) {
        let icon = row.icon.clone();
        let label = row.label.clone();
        let category = row.category;
        let side = self.icon_side;
        let pastels = self.pastels;
        let weak = self.weak_color;
        let text = self.text_color;
        let danger = self.danger_color;
        let disabled = row.disabled;
        let problem = row.problem;
        move |ui: &mut egui::Ui| {
            let label = label.clone();
            ui.horizontal(|ui| {
                match category {
                    Some(category) => {
                        paint_badge(ui, &icon, side, pastel(category, &pastels));
                    }
                    None => {
                        icon::action_icon(ui, &icon, side, if disabled { weak } else { text });
                    }
                }
                // A long row label is cut short in its row, with
                // its whole text as its accessible name and on
                // hover (`surfaces.md`).
                let shown = super::elide::elided_shown(ui, &label, ui.available_width());
                let response = if disabled {
                    ui.label(egui::RichText::new(&shown).color(weak))
                } else {
                    ui.label(&shown)
                };
                super::labeled(&response, egui::WidgetType::Label, true, &label);
                if shown != label {
                    super::elide::hover_shows_full(ui, &response, &label);
                }
                if problem {
                    ui.label(egui::RichText::new("⚠").color(danger));
                }
            });
        }
    }
}

/// The pastel type badge: a rounded category fill with a hairline
/// stroke, the row's icon centred in the fill's contrast colour
/// (today's tree chrome, on theme steps).
fn paint_badge(ui: &mut egui::Ui, spec: &ActionIconSpec, side: Points, fill: Color) {
    let (rect, _response) =
        ui.allocate_exact_size(egui::vec2(side.get(), side.get()), egui::Sense::hover());
    let egui_fill = to_egui_color(fill);
    let pen = Pen::new(ui.painter());
    pen.rect(
        rect,
        Points::from(Radius::Md),
        egui_fill,
        pen.stroke(Points::from(Line::Hairline), egui_fill.gamma_multiply(0.7)),
        egui::StrokeKind::Outside,
    );
    let fg = to_egui_color(fill.readable_on());
    icon::paint(ui.painter(), rect.expand(-1.0), spec, fg);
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
    icon_side: Points,
    pastels: &ActionPastels,
    danger_color: egui::Color32,
) -> TreeOutcome {
    let id = ui.make_persistent_id(path);
    let mut state = TreeViewState::<TreeNode>::load(ui, id).unwrap_or_default();
    if let Some(selected) = selected {
        let node = TreeNode::Action(selected);
        if state.selected() != &[node] {
            state.set_one_selected(node);
        }
    }
    let row_height = ui.spacing().interact_size.y.max(icon_side.get());
    let by_node: HashMap<TreeNode, usize> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| (row.node, index))
        .collect();
    let view = Rows {
        rows,
        icon_side,
        pastels: *pastels,
        weak_color: ui.visuals().weak_text_color(),
        text_color: ui.visuals().text_color(),
        danger_color,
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
    // Alt+Arrow moves the selected action beside its sibling, the
    // keyboard twin of a drag drop.
    let move_down = ui.input(|i| {
        i.events.iter().find_map(|event| {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            {
                if modifiers.alt {
                    match key {
                        egui::Key::ArrowDown => Some(true),
                        egui::Key::ArrowUp => Some(false),
                        _ => None,
                    }
                } else {
                    None
                }
            } else {
                None
            }
        })
    });
    if let (Some(source), Some(down)) = (selected, move_down) {
        outcome.kbd_move = adjacent_move(rows, source, down);
    }
    state.store(ui, id);
    outcome
}

/// The move of `source` beside its previous (up) or next (down)
/// sibling in its own list, from the cached rows.
fn adjacent_move(rows: &[TreeRow], source: EntityId<kind::Action>, down: bool) -> Option<TreeMove> {
    let index = rows
        .iter()
        .position(|row| row.node == TreeNode::Action(source))?;
    let row = &rows[index];
    let (list, depth) = (row.containing_list, row.depth);
    let sibling = |step: isize| -> Option<EntityId<kind::Action>> {
        let mut i = index as isize + step;
        while i >= 0 && (i as usize) < rows.len() {
            let candidate = &rows[i as usize];
            if candidate.depth < depth {
                return None;
            }
            if candidate.depth == depth && candidate.containing_list == list {
                if let TreeNode::Action(id) = candidate.node {
                    return Some(id);
                }
            }
            i += step;
        }
        None
    };
    let slot = if down {
        InsertSlot::After(sibling(1)?)
    } else {
        InsertSlot::Before(sibling(-1)?)
    };
    Some(TreeMove {
        source,
        to: list,
        slot,
    })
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

    fn row(id: EntityId<kind::Action>, depth: usize, list: TreeNodeRef) -> TreeRow {
        TreeRow {
            node: TreeNode::Action(id),
            label: String::new(),
            icon: ActionIconSpec::Glyph(""),
            category: None,
            containing_list: list,
            depth,
            disabled: false,
            is_dir: false,
            problem: false,
        }
    }

    #[test]
    fn keyboard_move_names_the_adjacent_sibling() {
        let root = EntityId::new();
        let (a, b, c) = (EntityId::new(), EntityId::new(), EntityId::new());
        let list = TreeNodeRef::Action(root);
        let rows = vec![
            row(root, 0, TreeNodeRef::Action(root)),
            row(a, 1, list),
            row(b, 1, list),
            row(c, 1, list),
        ];
        assert_eq!(
            adjacent_move(&rows, b, false),
            Some(TreeMove {
                source: b,
                to: list,
                slot: InsertSlot::Before(a),
            })
        );
        assert_eq!(
            adjacent_move(&rows, b, true),
            Some(TreeMove {
                source: b,
                to: list,
                slot: InsertSlot::After(c),
            })
        );
        assert_eq!(adjacent_move(&rows, a, false), None, "first has no up");
        assert_eq!(adjacent_move(&rows, c, true), None, "last has no down");
        assert_eq!(adjacent_move(&rows, root, true), None, "root stays");
    }
}
