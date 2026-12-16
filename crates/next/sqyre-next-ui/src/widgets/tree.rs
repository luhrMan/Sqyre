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
    /// The row's action has an Else branch (its menu offers
    /// "Add else" while the branch is hidden).
    pub has_else: bool,
    /// The row's action's Else folder shows in the tree.
    pub else_visible: bool,
    /// Inline summary pill texts (`fields.md` pills and tips),
    /// derived by the app at commit.
    pub pills: Vec<String>,
    /// The row tooltip's `(label, value)` lines, in form order.
    pub tip: Vec<(String, String)>,
    /// Image Search only: its resolved targets tinted by filter
    /// inclusion, shown under the tip lines (`action-tree.md`).
    pub targets_tip: Vec<(String, crate::TargetTint)>,
}

/// A completed drag move, ready to commit as one `Op::move_action`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeMove {
    pub source: EntityId<kind::Action>,
    pub to: TreeNodeRef,
    pub slot: InsertSlot,
}

/// What a tree row's context menu picked (`action-tree.md`:
/// right-click a row to edit it, add its Else branch, disable it
/// or delete it; an Else folder's menu only disables it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeMenuPick {
    Edit(EntityId<kind::Action>),
    AddElse(EntityId<kind::Action>),
    ToggleDisabled(EntityId<kind::Action>),
    Delete(EntityId<kind::Action>),
    HideElse(EntityId<kind::Action>),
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
    /// A context-menu pick on one row.
    pub menu: Option<TreeMenuPick>,
}

/// One run of a prepared pill, laid out: its galley, its width
/// (chip pad included for a reference), and its chip colours
/// (`(fill, text)`) when it is a variable-reference chip.
struct PreparedRun {
    galley: std::sync::Arc<egui::Galley>,
    width: f32,
    chip: Option<(egui::Color32, egui::Color32)>,
}

/// A row pill measured and split into runs: plain text bands and
/// nested variable chips share one height (`band_pad_y` lifts
/// the text inside the band; chips fill it).
struct PreparedPill {
    runs: Vec<PreparedRun>,
    size: egui::Vec2,
    band_pad_y: f32,
}

struct Rows<'a> {
    rows: &'a [TreeRow],
    icon_side: Points,
    pastels: ActionPastels,
    weak_color: egui::Color32,
    text_color: egui::Color32,
    danger_color: egui::Color32,
    /// The pill fill (the palette's accent wash).
    pill_fill: Color,
    /// The theme warning colour: an unknown variable reference's
    /// chip fill (`fields.md`).
    warning: Color,
    /// The selected macro's known variable names: a pill
    /// reference chips known or unknown against them.
    known: sqyre_next_domain::KnownVariableNames,
    include_color: egui::Color32,
    exclude_color: egui::Color32,
    /// The selected action, for Shift+F10 on its row.
    selected: Option<EntityId<kind::Action>>,
    /// A context-menu pick made inside a row's `label_ui`.
    menu_pick: std::rc::Rc<std::cell::RefCell<Option<TreeMenuPick>>>,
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
        let node = row.node;
        let has_else = row.has_else;
        let else_visible = row.else_visible;
        let is_selected = self.selected == Some(node.owner());
        let menu_pick = self.menu_pick.clone();
        let pills = row.pills.clone();
        let tip = row.tip.clone();
        let targets_tip = row.targets_tip.clone();
        let pill_fill = self.pill_fill;
        let warning = self.warning;
        let known = self.known.clone();
        let include_color = self.include_color;
        let exclude_color = self.exclude_color;
        move |ui: &mut egui::Ui| {
            let label = label.clone();
            let rect = ui.available_rect_before_wrap();
            // Pills are measured first so the label elides to what
            // room they leave (`fields.md` pills and tips).
            let font = egui::TextStyle::Small.resolve(ui.style());
            let pill_fg = to_egui_color(pill_fill.readable_on());
            // Each pill split into plain runs and variable-reference
            // chips (`fields.md`): a chip is a smaller pill nested
            // in the outer one, warning-coloured while its variable
            // is unknown. A pill with no reference paints exactly
            // as before (one plain run, no band pad).
            let pill_fill_egui = to_egui_color(pill_fill);
            let warning_fill = to_egui_color(warning);
            let warning_fg = to_egui_color(warning.readable_on());
            let prepared: Vec<PreparedPill> = {
                let pen = Pen::new(ui.painter());
                pills
                    .iter()
                    .map(|pill| {
                        let runs = super::pill::pill_runs(pill, &known);
                        let has_ref = runs
                            .iter()
                            .any(|run| matches!(run, super::pill::PillRun::Reference { .. }));
                        let band_pad_y = if has_ref {
                            super::pill::CHIP_PAD_Y.get()
                        } else {
                            0.0
                        };
                        let mut text_w = 0.0f32;
                        let mut text_h = 0.0f32;
                        let mut painted = Vec::new();
                        for run in &runs {
                            let (text, chip) = match run {
                                super::pill::PillRun::Text(text) => (text.clone(), None),
                                super::pill::PillRun::Reference { name, known } => (
                                    name.clone(),
                                    Some(if *known {
                                        (pill_fg, pill_fill_egui)
                                    } else {
                                        (warning_fill, warning_fg)
                                    }),
                                ),
                            };
                            let fg = chip.map_or(pill_fg, |(_, fg)| fg);
                            let galley = pen.layout_no_wrap(text, font.clone(), fg);
                            text_h = text_h.max(galley.size().y);
                            let run_w = galley.size().x
                                + chip.map_or(0.0, |_| super::pill::CHIP_PAD_X.get() * 2.0);
                            text_w += run_w;
                            painted.push(PreparedRun {
                                galley,
                                width: run_w,
                                chip,
                            });
                        }
                        let size = egui::vec2(
                            text_w + super::pill::PAD_X.get() * 2.0,
                            text_h + band_pad_y * 2.0 + super::pill::PAD_Y.get() * 2.0,
                        );
                        PreparedPill {
                            runs: painted,
                            size,
                            band_pad_y,
                        }
                    })
                    .collect()
            };
            let pills_width: f32 = prepared.iter().map(|pill| pill.size.x).sum();
            let gap = if prepared.is_empty() {
                0.0
            } else {
                ui.spacing().item_spacing.x * prepared.len() as f32
            };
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
                let label_max = (ui.available_width() - pills_width - gap).max(0.0);
                let shown = super::elide::elided_shown(ui, &label, label_max);
                let response = if disabled {
                    ui.label(egui::RichText::new(&shown).color(weak))
                } else {
                    ui.label(&shown)
                };
                super::labeled(&response, egui::Role::Label, true, &label);
                if shown != label {
                    super::elide::hover_shows_full(ui, &response, &label);
                }
                for pill in &prepared {
                    if ui.available_width() < pill.size.x {
                        break;
                    }
                    let (pill_rect, _pill_response) =
                        ui.allocate_exact_size(pill.size, egui::Sense::hover());
                    let pen = Pen::new(ui.painter());
                    pen.rect_filled(pill_rect, Points::from(Radius::Md), pill_fill_egui);
                    let mut x = pill_rect.min.x + super::pill::PAD_X.get();
                    let band_y = pill_rect.min.y + super::pill::PAD_Y.get();
                    let band_h = pill_rect.height() - super::pill::PAD_Y.get() * 2.0;
                    for run in &pill.runs {
                        match run.chip {
                            Some((fill, fg)) => {
                                let chip_rect = egui::Rect::from_min_size(
                                    egui::pos2(x, band_y),
                                    egui::vec2(run.width, band_h),
                                );
                                pen.rect_filled(chip_rect, Points::from(Radius::Xs), fill);
                                pen.galley(
                                    egui::pos2(
                                        x + super::pill::CHIP_PAD_X.get(),
                                        band_y + pill.band_pad_y,
                                    ),
                                    run.galley.clone(),
                                    fg,
                                );
                            }
                            None => {
                                pen.galley(
                                    egui::pos2(x, band_y + pill.band_pad_y),
                                    run.galley.clone(),
                                    pill_fg,
                                );
                            }
                        }
                        x += run.width;
                    }
                }
                if problem {
                    ui.label(egui::RichText::new("⚠").color(danger));
                }
            });
            // The row's context menu (`action-tree.md`): a
            // secondary click in the row, or Shift+F10 on the
            // selected row (the list rows' chord, `lists.md`).
            let sense = ui.interact(
                rect,
                ui.make_persistent_id(("tree-row-sense", node)),
                egui::Sense::click(),
            );
            let secondary = sense.secondary_clicked();
            let keyed = is_selected
                && sense.has_focus()
                && ui.input(|i| {
                    i.events.iter().any(|event| {
                        matches!(
                            event,
                            egui::Event::Key {
                                key: egui::Key::F10,
                                pressed: true,
                                modifiers,
                                ..
                            } if modifiers.shift
                        )
                    })
                });
            let anchor = if secondary {
                egui::PopupAnchor::PointerFixed
            } else {
                egui::PopupAnchor::ParentRect(rect)
            };
            let menu_id = ui.make_persistent_id(("tree-row-menu", node));
            crate::surface::Surface::context_menu(menu_id, anchor, secondary || keyed).show(
                ui,
                |ui| {
                    let owner = node.owner();
                    let items: Vec<(super::icon::ButtonIcon, &str, TreeMenuPick)> = match node {
                        TreeNode::Action(_) => {
                            let mut items = vec![(
                                super::icon::ButtonIcon::Glyph(super::icon::glyph::PENCIL),
                                "Edit",
                                TreeMenuPick::Edit(owner),
                            )];
                            if has_else && !else_visible {
                                items.push((
                                    super::icon::ButtonIcon::Glyph(super::icon::glyph::PLUS),
                                    "Add else",
                                    TreeMenuPick::AddElse(owner),
                                ));
                            }
                            items.push(if disabled {
                                (
                                    super::icon::ButtonIcon::Glyph(super::icon::glyph::PLAY),
                                    "Enable",
                                    TreeMenuPick::ToggleDisabled(owner),
                                )
                            } else {
                                (
                                    super::icon::ButtonIcon::Glyph(super::icon::glyph::STOP),
                                    "Disable",
                                    TreeMenuPick::ToggleDisabled(owner),
                                )
                            });
                            items.push((
                                super::icon::ButtonIcon::Glyph(super::icon::glyph::TRASH),
                                "Delete",
                                TreeMenuPick::Delete(owner),
                            ));
                            items
                        }
                        TreeNode::Else(_) => {
                            vec![(
                                super::icon::ButtonIcon::Glyph(super::icon::glyph::STOP),
                                "Disable",
                                TreeMenuPick::HideElse(owner),
                            )]
                        }
                    };
                    for (icon, label, pick) in items {
                        if super::button(ui, &icon, label) {
                            *menu_pick.borrow_mut() = Some(pick);
                            crate::surface::close_popups(ui.ctx());
                        }
                    }
                },
            );
            // Hovering the row shows its fields in a tooltip
            // (`fields.md` pills and tips), anchored on the row;
            // an Image Search row's resolved targets follow,
            // tinted by filter inclusion (`action-tree.md`).
            if !tip.is_empty() || !targets_tip.is_empty() {
                crate::surface::Surface::tooltip(&sense).show(ui, |ui| {
                    for (label, value) in &tip {
                        ui.label(format!("{label}: {value}"));
                    }
                    for (name, tint) in &targets_tip {
                        let (glyph, color) = match tint {
                            crate::TargetTint::Include => ("+", include_color),
                            crate::TargetTint::Exclude => ("−", exclude_color),
                            crate::TargetTint::None => continue,
                        };
                        ui.label(egui::RichText::new(format!("{name} {glyph}")).color(color));
                    }
                });
            }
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

/// The theme-derived colours the tree paints with, handed over
/// by the shell in one value.
pub(crate) struct TreeChrome {
    pub(crate) pastels: ActionPastels,
    pub(crate) danger: egui::Color32,
    /// The pill fill (the palette's accent wash).
    pub(crate) pill_fill: Color,
    /// The theme warning colour (unknown variable chips).
    pub(crate) warning: Color,
    /// Target tint colours: included (run-start) and excluded
    /// (run-stop) (`action-tree.md`).
    pub(crate) include_tint: Color,
    pub(crate) exclude_tint: Color,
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
    chrome: &TreeChrome,
    known: &sqyre_next_domain::KnownVariableNames,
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
        pastels: chrome.pastels,
        weak_color: ui.visuals().weak_text_color(),
        text_color: ui.visuals().text_color(),
        danger_color: chrome.danger,
        pill_fill: chrome.pill_fill,
        warning: chrome.warning,
        known: known.clone(),
        include_color: to_egui_color(chrome.include_tint),
        exclude_color: to_egui_color(chrome.exclude_tint),
        selected,
        menu_pick: std::rc::Rc::new(std::cell::RefCell::new(None)),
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
                    TreeAction::DirOpened(_) | TreeAction::DirClosed(_) => {}
                }
            }
        });
    outcome.menu = view.menu_pick.borrow_mut().take();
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
            has_else: false,
            else_visible: false,
            pills: Vec::new(),
            tip: Vec::new(),
            targets_tip: Vec::new(),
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
