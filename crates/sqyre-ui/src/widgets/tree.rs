//! The action tree over `egui_ltreeview`: rows, selection, openness
//! and drag-and-drop are the tree view's, keyed by the node's `Path`.
//! A drop becomes a domain `TreeNodeRef` list plus an `InsertSlot`;
//! the Else folder is a tree-view row, never a domain id.

use std::cell::Cell;
use std::collections::HashMap;

use egui_ltreeview::{
    Action as TreeAction, Activate, DirPosition, IndentHintStyle, NodeBuilder, TreeView,
    TreeViewBuilder, TreeViewState,
};
use sqyre_domain::{kind, ActionCategory, EntityId, InsertSlot, TreeNodeRef};
use sqyre_ports::HighlightSnapshot;
use sqyre_theme::{ActionPastels, Color, Line, Radius, Theme};

use super::drawn::{Pen, Points};
use super::texture::TextureStore;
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
    /// The problems at this row's action or below it (I17: the
    /// mark rolls up the tree). Derived by the app per problems
    /// generation, never computed by the walk.
    pub problem: Option<crate::ProblemMark>,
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
    /// Image Search only: its tag filters' items, then the set it
    /// will search, as icon grids under the tip lines
    /// (`action-tree.md`).
    pub targets_tip: std::sync::Arc<[crate::TargetGroup]>,
    /// The saved process icon of the first program this action
    /// references, when the app stamped one: painted between
    /// the label and its pills (`lists.md`, `action-tree.md`).
    pub program_icon: Option<std::sync::Arc<[u8]>>,
}

impl TreeRow {
    /// Whether this is the macro's root loop, which holds the tree
    /// but is not a row of it (`action-tree.md`).
    fn is_root(&self) -> bool {
        self.depth == 0
    }
}

/// A completed drag move, ready to commit as one `Op::move_actions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeMove {
    /// The dragged actions, in the order they are listed.
    pub sources: Vec<EntityId<kind::Action>>,
    pub to: TreeNodeRef,
    pub slot: InsertSlot,
}

/// What a tree row's context menu picked (`action-tree.md`:
/// right-click a row to edit it, add its Else branch, disable, copy,
/// cut or delete it; an Else folder's menu only disables it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeMenuPick {
    Edit(EntityId<kind::Action>),
    AddElse(EntityId<kind::Action>),
    ToggleDisabled(EntityId<kind::Action>),
    Copy(EntityId<kind::Action>),
    Cut(EntityId<kind::Action>),
    Delete(EntityId<kind::Action>),
    HideElse(EntityId<kind::Action>),
}

/// What one tree frame produced.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeOutcome {
    /// The selection changed to these actions, never none (an Else row
    /// selects its owner).
    pub selected: Vec<EntityId<kind::Action>>,
    /// A drop completed.
    pub moved: Option<TreeMove>,
    /// Alt+Arrow asked to move the selected actions one place: down, or
    /// else up.
    pub nudge: Option<bool>,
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

struct Rows {
    /// What a run's highlight covers of each row, by place in the rows.
    marks: HashMap<usize, f32>,
    icon_side: Points,
    pastels: ActionPastels,
    text_color: egui::Color32,
    danger_color: egui::Color32,
    /// The palette's success green, for a menu's add entry.
    success_color: egui::Color32,
    /// The pill fill (the palette's accent).
    pill_fill: Color,
    /// A known variable reference's chip fill (`fields.md`).
    var_ref: Color,
    /// An unknown variable reference's chip fill: the warning that
    /// reads on the pill's own fill.
    warning: Color,
    /// The selected macro's known variable names: a pill
    /// reference chips known or unknown against them.
    known: sqyre_domain::KnownVariableNames,
    /// The action whose form shows, for Shift+F10 on its row.
    selected: Option<EntityId<kind::Action>>,
    /// A context-menu pick made inside a row's `label_ui`.
    menu_pick: std::rc::Rc<std::cell::RefCell<Option<TreeMenuPick>>>,
    /// Rows' stamped program icons resolved to textures for this
    /// frame, by node.
    program_icons: HashMap<TreeNode, egui::TextureId>,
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

impl Rows {
    fn label_ui(
        &self,
        row: &TreeRow,
        tree_focused: bool,
    ) -> impl FnMut(&mut egui::Ui, &mut TextureStore, &Theme) {
        let icon = row.icon.clone();
        let label = row.label.clone();
        let category = row.category;
        let side = self.icon_side;
        let pastels = self.pastels;
        let text = self.text_color;
        let danger = self.danger_color;
        let success = self.success_color;
        let disabled = row.disabled;
        let problem = row.problem.clone();
        let node = row.node;
        let has_else = row.has_else;
        let else_visible = row.else_visible;
        let is_selected = self.selected == Some(node.owner());
        let menu_pick = self.menu_pick.clone();
        let pills = row.pills.clone();
        let tip = row.tip.clone();
        let targets_tip = row.targets_tip.clone();
        let program_tex = self.program_icons.get(&row.node).copied();
        let pill_fill = self.pill_fill;
        let var_ref = self.var_ref;
        let warning = self.warning;
        let known = self.known.clone();
        move |ui: &mut egui::Ui, textures: &mut TextureStore, theme: &Theme| {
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
            let chip_colors =
                |fill: Color| (to_egui_color(fill), to_egui_color(fill.readable_on()));
            let gap = ui.spacing().item_spacing.x;
            let prepared: Vec<PreparedPill> = {
                let pen = Pen::new(ui.painter());
                pills
                    .iter()
                    .map(|pill| {
                        let runs = super::pill::pill_runs(pill, &known);
                        let has_ref = runs
                            .iter()
                            .any(|run| matches!(run, super::pill::PillRun::Reference { .. }));
                        let band_pad_y = if has_ref { gap } else { 0.0 };
                        let mut text_w = 0.0f32;
                        let mut text_h = 0.0f32;
                        let mut painted = Vec::new();
                        for run in &runs {
                            let (text, chip) = match run {
                                super::pill::PillRun::Text(text) => (text.clone(), None),
                                super::pill::PillRun::Reference { name, known } => (
                                    name.clone(),
                                    Some(chip_colors(if *known { var_ref } else { warning })),
                                ),
                            };
                            let fg = chip.map_or(pill_fg, |(_, fg)| fg);
                            let galley = pen.layout_no_wrap(text, font.clone(), fg);
                            text_h = text_h.max(galley.size().y);
                            let run_w = galley.size().x + chip.map_or(0.0, |_| gap * 2.0);
                            text_w += run_w;
                            painted.push(PreparedRun {
                                galley,
                                width: run_w,
                                chip,
                            });
                        }
                        let size =
                            egui::vec2(text_w + gap * 2.0, text_h + band_pad_y * 2.0 + gap * 2.0);
                        PreparedPill {
                            runs: painted,
                            size,
                            band_pad_y,
                        }
                    })
                    .collect()
            };
            let pills_width: f32 = prepared.iter().map(|pill| pill.size.x).sum();
            let gaps = gap * prepared.len() as f32;
            let mark_w = super::problem_mark::problem_mark_width(ui, problem.as_ref());
            let mut on_mark = false;
            crate::layout::centred_row(ui, |ui| {
                if disabled {
                    ui.multiply_opacity(ui.visuals().disabled_alpha());
                }
                match category {
                    Some(category) => {
                        paint_badge(ui, &icon, side, pastel(category, &pastels));
                    }
                    None => {
                        icon::action_icon(ui, &icon, side, text);
                    }
                }
                // A long row label is cut short in its row, with
                // its whole text as its accessible name and on
                // hover (`surfaces.md`).
                let icon_w = if program_tex.is_some() {
                    side.get() + ui.spacing().item_spacing.x
                } else {
                    0.0
                };
                let label_max =
                    (ui.available_width() - pills_width - gaps - icon_w - mark_w).max(0.0);
                let shown = super::elide::elided_shown(ui, &label, label_max);
                let mut name = egui::RichText::new(&shown);
                if disabled {
                    name = name.strikethrough();
                }
                // Not selectable: selecting its text would keep the
                // row's own clicks and drags from the tree.
                let response = ui.add(egui::Label::new(name).selectable(false));
                super::labeled(&response, egui::Role::Label, true, &label);
                if shown != label {
                    super::elide::hover_shows_full(ui, &response, &label);
                }
                // The referenced program's icon stands between
                // the label and its pills (`action-tree.md`).
                if let Some(tex) = program_tex {
                    icon::texture_icon(ui, tex);
                }
                for pill in &prepared {
                    if ui.available_width() < pill.size.x + mark_w {
                        break;
                    }
                    let (pill_rect, _pill_response) =
                        ui.allocate_exact_size(pill.size, egui::Sense::hover());
                    let pen = Pen::new(ui.painter());
                    pen.rect_filled(pill_rect, Points::from(Radius::Md), pill_fill_egui);
                    let mut x = pill_rect.min.x + gap;
                    let band_y = pill_rect.min.y + gap;
                    let band_h = pill_rect.height() - gap * 2.0;
                    for run in &pill.runs {
                        match run.chip {
                            Some((fill, fg)) => {
                                let chip_rect = egui::Rect::from_min_size(
                                    egui::pos2(x, band_y),
                                    egui::vec2(run.width, band_h),
                                );
                                pen.rect_filled(chip_rect, Points::from(Radius::Xs), fill);
                                pen.galley(
                                    egui::pos2(x + gap, band_y + pill.band_pad_y),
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
                if let Some(problem) = &problem {
                    let mark = super::problem_mark::problem_mark(ui, theme, problem);
                    on_mark = mark.contains_pointer();
                }
            });
            // The row's context menu (`action-tree.md`): a
            // secondary click in the row, or Shift+F10 on the
            // selected row (the list rows' chord, `lists.md`).
            let sense = ui.interact(
                rect,
                ui.make_persistent_id(("tree-row-sense", node)),
                egui::Sense::hover(),
            );
            // Read, not sensed: a click area over the row would keep
            // its left clicks from the tree.
            let secondary = sense.contains_pointer() && ui.input(|i| i.pointer.secondary_clicked());
            let keyed = is_selected
                && tree_focused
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
                    let items: Vec<(super::icon::ButtonIcon, &str, TreeMenuPick, egui::Color32)> =
                        match node {
                            TreeNode::Action(_) => {
                                let mut items = vec![(
                                    super::icon::ButtonIcon::Glyph(super::icon::glyph::PENCIL),
                                    "Edit",
                                    TreeMenuPick::Edit(owner),
                                    text,
                                )];
                                if has_else && !else_visible {
                                    items.push((
                                        super::icon::ButtonIcon::Glyph(super::icon::glyph::PLUS),
                                        "Add else",
                                        TreeMenuPick::AddElse(owner),
                                        success,
                                    ));
                                }
                                items.push(if disabled {
                                    (
                                        super::icon::ButtonIcon::Glyph(super::icon::glyph::PLAY),
                                        "Enable",
                                        TreeMenuPick::ToggleDisabled(owner),
                                        text,
                                    )
                                } else {
                                    (
                                        super::icon::ButtonIcon::Glyph(super::icon::glyph::STOP),
                                        "Disable",
                                        TreeMenuPick::ToggleDisabled(owner),
                                        text,
                                    )
                                });
                                items.push((
                                    super::icon::ButtonIcon::Glyph(super::icon::glyph::COPY),
                                    "Copy",
                                    TreeMenuPick::Copy(owner),
                                    text,
                                ));
                                items.push((
                                    super::icon::ButtonIcon::Glyph(super::icon::glyph::SCISSORS),
                                    "Cut",
                                    TreeMenuPick::Cut(owner),
                                    text,
                                ));
                                items.push((
                                    super::icon::ButtonIcon::Glyph(super::icon::glyph::TRASH),
                                    "Delete",
                                    TreeMenuPick::Delete(owner),
                                    danger,
                                ));
                                items
                            }
                            TreeNode::Else(_) => {
                                vec![(
                                    super::icon::ButtonIcon::Glyph(super::icon::glyph::STOP),
                                    "Disable",
                                    TreeMenuPick::HideElse(owner),
                                    text,
                                )]
                            }
                        };
                    for (icon, label, pick, tint) in items {
                        if super::icon_button_tinted(ui, &icon, label, tint, true, "") {
                            *menu_pick.borrow_mut() = Some(pick);
                            crate::surface::close_popups(ui.ctx());
                        }
                    }
                },
            );
            // Hovering the row shows its fields in a tooltip
            // (`fields.md` pills and tips), anchored on the row;
            // an Image Search row's item grids follow
            // (`action-tree.md`). The problem mark has its own tip.
            if !on_mark && (!tip.is_empty() || !targets_tip.is_empty()) {
                crate::surface::Surface::tooltip(&sense).show(ui, |ui| {
                    for (label, value) in &tip {
                        ui.label(format!("{label}: {value}"));
                    }
                    // One cell size for every grid, by the longest.
                    let longest = targets_tip.iter().map(|group| group.cells.len()).max();
                    let side = super::icon_grid::tip_cell_side(ui, longest.unwrap_or(0));
                    for group in targets_tip.iter() {
                        super::icon_grid::target_group(ui, textures, theme, group, side);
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

/// One row of the shared tree shell (`lists.md`: the one tree view),
/// in pre-order, built by the caller from its cached rows.
pub(crate) struct ShellRow<Id> {
    pub id: Id,
    pub depth: usize,
    pub is_dir: bool,
    /// A non-selectable dir is a group header: selecting it reports
    /// nothing (its painter reports clicks as toggles) and the
    /// arrow keys skip it.
    pub selectable: bool,
    /// Dirs only: `Some(open)` syncs openness from the caller every
    /// frame (a grouped list's session collapse, which a filter can
    /// override by deriving `open`); `None` leaves openness to the
    /// view's own state (the action tree).
    pub open: Option<bool>,
    /// Dirs only: the row itself is not shown, its children stand in
    /// its place (a macro's root loop).
    pub hidden: bool,
    /// Dirs only: the colour its guide is drawn in (`lists.md`).
    pub guide: Color,
}

/// What one shell frame produced: the selected selectable row, the
/// dirs opened or closed, and the raw drag actions for the caller
/// that allows drag-and-drop to map.
pub(crate) struct ShellOutcome<Id> {
    /// The rows a click or key selected, or none.
    pub selected: Vec<Id>,
    pub toggled: Vec<Id>,
    pub actions: Vec<TreeAction<Id>>,
}

/// The rows a shell shows, and which of them matter most.
pub(crate) struct ShellRows<'a, Id> {
    pub rows: &'a [ShellRow<Id>],
    /// The selected rows, the main one first.
    pub selected: &'a [Id],
    /// The row to scroll to when it changes.
    pub follow: Option<&'a Id>,
}

/// How the shared shell is shown: drag-and-drop or not, and the
/// row height every row is built at.
pub(crate) struct ShellConfig {
    pub allow_drag_and_drop: bool,
    pub row_height: f32,
    /// Ctrl and Shift with a click or an arrow select several rows.
    pub multi_select: bool,
}

/// The shared tree shell over `egui_ltreeview` (composition: Rust
/// has no inheritance, and the shell adds what the view lacks —
/// wrapping arrow keys that skip non-selectable dirs, presented
/// selection from the caller, openness synced from the caller, and
/// scroll-to-the-selected-row). `paint(index, tree_focused, ui)`
/// paints one row's label content; `focused` is set by painters
/// whose row widget held the keyboard, so the next frame's arrows
/// are this tree's even before the view itself holds focus.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn tree_shell<Id, F>(
    ui: &mut egui::Ui,
    path: &Path,
    shown: ShellRows<'_, Id>,
    config: ShellConfig,
    focused: &Cell<bool>,
    paint: F,
) -> ShellOutcome<Id>
where
    Id: Clone + std::fmt::Debug + std::hash::Hash + Eq + Send + Sync + 'static,
    F: FnMut(usize, bool, &mut egui::Ui),
{
    let ShellRows {
        rows,
        selected,
        follow,
    } = shown;
    let id = ui.make_persistent_id(path);
    let mut state = TreeViewState::<Id>::load(ui, id).unwrap_or_default();
    for row in rows {
        if let Some(open) = row.open {
            state.set_openness(row.id.clone(), open);
        }
    }
    let by_id: HashMap<Id, usize> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| (row.id.clone(), index))
        .collect();
    let selectable = |node: &Id| by_id.get(node).is_some_and(|&index| rows[index].selectable);
    let open_of = |state: &TreeViewState<Id>, row: &ShellRow<Id>| {
        row.open
            .unwrap_or_else(|| state.is_open(&row.id).unwrap_or(true))
    };
    let mut outcome = ShellOutcome {
        selected: Vec::new(),
        toggled: Vec::new(),
        actions: Vec::new(),
    };
    // An outside selection syncs in and scrolls into view once
    // (`lists.md`); a selection the caller already holds does not.
    let mut reveal: Option<Id> = None;
    let main = selected.first();
    if let Some(main) = main {
        let shown = state.selected();
        let same = shown.len() == selected.len() && selected.iter().all(|id| shown.contains(id));
        if !same {
            if !shown.contains(main) {
                reveal = Some(main.clone());
            }
            state.set_selected(selected.to_vec());
        }
    }
    // The row to follow is shown when it changes, and only then: the user
    // may scroll away from it.
    let followed = follow.and_then(|id| by_id.get(id)).copied();
    let last_followed: Option<usize> = super::coord::temp_state(ui.ctx(), id.with("followed"));
    if followed.is_some() && followed != last_followed {
        reveal = follow.cloned();
    }
    super::coord::set_temp_state(ui.ctx(), id.with("followed"), followed);
    let tree_focused = ui.memory(|m| m.has_focus(id))
        || super::coord::temp_state::<bool>(ui.ctx(), id.with("row-focused"));
    // Plain ↑/↓ while this tree holds the keys: step over the
    // selectable rows, wrapping (`lists.md`) — the view's own
    // stepping neither wraps nor skips group headers, and it must
    // not also step, so the presses are taken before it sees them.
    // Modified arrows (Alt+Arrow's move, Shift's range) are not
    // plain and keep their meanings.
    if tree_focused {
        if let Some(step) = plain_arrow(ui.ctx()) {
            ui.input_mut(|i| {
                crate::view::take_key(&mut i.events, egui::Key::ArrowDown);
                crate::view::take_key(&mut i.events, egui::Key::ArrowUp);
            });
            let visible = visible_selectable(rows, &|row| open_of(&state, row));
            if !visible.is_empty() {
                let current = main
                    .and_then(|sel| visible.iter().position(|node| node == sel))
                    .or_else(|| {
                        state
                            .selected()
                            .first()
                            .and_then(|sel| visible.iter().position(|node| node == sel))
                    });
                let target = match current {
                    Some(index) => visible
                        [(index as i32 + step).rem_euclid(visible.len() as i32) as usize]
                        .clone(),
                    None if step > 0 => visible[0].clone(),
                    None => visible
                        .last()
                        .expect("visible selectable rows are nonempty")
                        .clone(),
                };
                state.set_one_selected(target.clone());
                outcome.selected = vec![target.clone()];
                reveal = Some(target);
            }
        }
    }
    // The reveal scroll, in the scroll area's own offset terms: the
    // target's row top against last frame's offset (kept in temp
    // state), moved only as far as showing it needs.
    let stride = config.row_height + ui.spacing().item_spacing.y;
    let mut area = egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false]);
    if let Some(target) = &reveal {
        let visible_index = visible_rows(rows, &|row| open_of(&state, row))
            .iter()
            .position(|&index| &rows[index].id == target);
        if let Some(visible_index) = visible_index {
            let viewport = ui.available_height();
            let last_offset: f32 = super::coord::temp_state(ui.ctx(), id.with("scroll-offset"));
            let top = visible_index as f32 * stride;
            let offset = if top < last_offset {
                top
            } else if top + stride > last_offset + viewport {
                top + stride - viewport
            } else {
                last_offset
            };
            area = area.vertical_scroll_offset(offset.max(0.0));
        }
    }
    // The view stores each row's label closure in its builder, so
    // the painter is shared behind a cell and borrowed per row.
    let paint = std::rc::Rc::new(std::cell::RefCell::new(paint));
    let output = area.show(ui, |ui| {
        // A finite max width (the scroll width) so row labels are
        // laid out — and cut short — against the panel, not an
        // infinite one (`surfaces.md` elision).
        let width = ui.available_width();
        // The guides are the shell's own: the view draws every
        // level's in one colour.
        let origin = ui.cursor().min;
        let shown = visible_rows(rows, &|row| open_of(&state, row));
        let (_response, actions) = TreeView::new(id)
            .allow_multi_selection(config.multi_select)
            .allow_drag_and_drop(config.allow_drag_and_drop)
            .indent_hint_style(IndentHintStyle::None)
            .override_indent(Some(indent().get()))
            .max_width(width)
            .show_state(ui, &mut state, |builder| {
                let mut pos = 0;
                let level = BuildLevel {
                    rows,
                    paint: &paint,
                    row_height: config.row_height,
                    allow_drag_and_drop: config.allow_drag_and_drop,
                    tree_focused,
                };
                build_level(builder, &level, &mut pos, 0);
            });
        paint_guides(ui, origin, stride, &guides(rows, &shown, main));
        actions
    });
    for action in &output.inner {
        match action {
            TreeAction::SetSelected(nodes)
            | TreeAction::Activate(Activate {
                selected: nodes, ..
            }) => {
                let picked: Vec<Id> = nodes.iter().filter(|id| selectable(id)).cloned().collect();
                if !picked.is_empty() {
                    outcome.selected = picked;
                }
            }
            TreeAction::Move(_) | TreeAction::Drag(_) => {
                outcome.actions.push(action.clone());
            }
            TreeAction::DragExternal(_) | TreeAction::MoveExternal(_) => {
                outcome.actions.push(action.clone());
            }
            TreeAction::DirOpened(node) | TreeAction::DirClosed(node) => {
                outcome.toggled.push(node.clone());
            }
        }
    }
    super::coord::set_temp_state(ui.ctx(), id.with("row-focused"), focused.get());
    super::coord::set_temp_state(
        ui.ctx(),
        id.with("scroll-offset"),
        output.state.clamped_offset().y,
    );
    state.store(ui, id);
    outcome
}

/// The step of a plain (unmodified) ↑/↓ press this frame, if any.
fn plain_arrow(ctx: &egui::Context) -> Option<i32> {
    ctx.input(|i| {
        i.events.iter().find_map(|event| match event {
            egui::Event::Key {
                key: egui::Key::ArrowDown,
                pressed: true,
                modifiers,
                ..
            } if modifiers.is_none() => Some(1),
            egui::Event::Key {
                key: egui::Key::ArrowUp,
                pressed: true,
                modifiers,
                ..
            } if modifiers.is_none() => Some(-1),
            _ => None,
        })
    })
}

/// The rows the view builds: every row not under a closed dir, in
/// pre-order (indices into `rows`).
fn visible_rows<Id>(rows: &[ShellRow<Id>], open_of: &impl Fn(&ShellRow<Id>) -> bool) -> Vec<usize> {
    let mut visible = Vec::new();
    let mut enclosing: Vec<bool> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        enclosing.truncate(row.depth);
        if !row.hidden && enclosing.iter().all(|open| *open) {
            visible.push(index);
        }
        if row.is_dir {
            enclosing.push(open_of(row));
        }
    }
    visible
}

/// How far each level stands in from the one holding it.
fn indent() -> Points {
    Points::from(sqyre_theme::Size::IconMark) * 2.0
}

/// One open row's guide (`lists.md`): the line from its arrow to the
/// rows directly inside it. Lines are places in the shown rows.
#[derive(Debug, PartialEq)]
struct Guide {
    line: usize,
    level: usize,
    color: Color,
    /// The selected row is directly inside.
    selected: bool,
    /// Each row directly inside: its line, and whether it leads with
    /// an arrow of its own.
    branches: Vec<(usize, bool)>,
}

/// The guides of the `shown` rows (indices into `rows`).
fn guides<Id: PartialEq>(
    rows: &[ShellRow<Id>],
    shown: &[usize],
    selected: Option<&Id>,
) -> Vec<Guide> {
    let mut guides: Vec<Guide> = Vec::new();
    // The dirs around the current row: each one's depth and guide.
    let mut around: Vec<(usize, usize)> = Vec::new();
    for (line, &index) in shown.iter().enumerate() {
        let row = &rows[index];
        while around.pop_if(|(depth, _)| *depth >= row.depth).is_some() {}
        if let Some(&(_, holder)) = around.last() {
            guides[holder].branches.push((line, row.is_dir));
            guides[holder].selected |= selected == Some(&row.id);
        }
        if row.is_dir {
            let level = around.len();
            around.push((row.depth, guides.len()));
            guides.push(Guide {
                line,
                level,
                color: row.guide,
                selected: false,
                branches: Vec::new(),
            });
        }
    }
    guides.retain(|guide| !guide.branches.is_empty());
    guides
}

/// Draw `guides` in the indent beside the rows, which stand `stride`
/// apart from `origin` down.
fn paint_guides(ui: &egui::Ui, origin: egui::Pos2, stride: f32, guides: &[Guide]) {
    let pen = Pen::new(ui.painter());
    let clip = ui.clip_rect();
    let arrow = ui.spacing().icon_width;
    let left =
        |level: usize| origin.x + ui.spacing().item_spacing.x + (indent() * level as f32).get();
    let middle = |line: usize| origin.y + (line as f32 + 0.5) * stride;
    for guide in guides {
        let x = left(guide.level) + arrow / 2.0;
        let top = middle(guide.line) + arrow / 2.0;
        let bottom = guide.branches.last().map_or(top, |(line, _)| middle(*line));
        if bottom < clip.top() || top > clip.bottom() {
            continue;
        }
        let (width, color) = if guide.selected {
            (Line::Focus, guide.color.guide_selected())
        } else {
            (Line::Mark, guide.color.guide())
        };
        let stroke = pen.stroke(Points::from(width), to_egui_color(color));
        pen.segment([egui::pos2(x, top), egui::pos2(x, bottom)], stroke);
        for &(line, has_arrow) in &guide.branches {
            let y = middle(line);
            if !clip.y_range().contains(y) {
                continue;
            }
            // A row with no arrow leaves its place empty: the branch
            // crosses it to reach the row.
            let row = left(guide.level + 1) + if has_arrow { 0.0 } else { arrow };
            pen.segment([egui::pos2(x, y), egui::pos2(row, y)], stroke);
        }
    }
}

/// The visible selectable rows' ids, in shown order.
fn visible_selectable<Id: Clone>(
    rows: &[ShellRow<Id>],
    open_of: &impl Fn(&ShellRow<Id>) -> bool,
) -> Vec<Id> {
    visible_rows(rows, open_of)
        .into_iter()
        .filter(|&index| rows[index].selectable)
        .map(|index| rows[index].id.clone())
        .collect()
}

/// What building one level needs beside the builder itself.
struct BuildLevel<'a, Id, F> {
    rows: &'a [ShellRow<Id>],
    paint: &'a std::rc::Rc<std::cell::RefCell<F>>,
    row_height: f32,
    allow_drag_and_drop: bool,
    tree_focused: bool,
}

fn build_level<Id, F>(
    builder: &mut TreeViewBuilder<'_, Id>,
    level: &BuildLevel<'_, Id, F>,
    pos: &mut usize,
    depth: usize,
) where
    Id: Clone + std::fmt::Debug + std::hash::Hash + Eq + Send + Sync + 'static,
    F: FnMut(usize, bool, &mut egui::Ui),
{
    let rows = level.rows;
    while *pos < rows.len() && rows[*pos].depth == depth {
        let index = *pos;
        *pos += 1;
        let row = &rows[index];
        let paint_node = std::rc::Rc::clone(level.paint);
        let tree_focused = level.tree_focused;
        let label = move |ui: &mut egui::Ui| {
            paint_node.borrow_mut()(index, tree_focused, ui);
        };
        if row.is_dir {
            let is_open = builder.node(
                NodeBuilder::dir(row.id.clone())
                    .flatten(row.hidden)
                    .height(level.row_height)
                    .drop_allowed(level.allow_drag_and_drop)
                    .label_ui(label),
            );
            if is_open {
                build_level(builder, level, pos, depth + 1);
            } else {
                // A closed dir's subtree is not built; skip past it
                // so the siblings below it still are.
                while *pos < rows.len() && rows[*pos].depth > depth {
                    *pos += 1;
                }
            }
            builder.close_dir();
        } else {
            builder.node(
                NodeBuilder::leaf(row.id.clone())
                    .height(level.row_height)
                    .label_ui(label),
            );
        }
    }
}

/// The shown row standing for `action`: its own, or that of the closest
/// row around it that hides it.
fn shown_holder(
    rows: &[TreeRow],
    shown: &[usize],
    action: EntityId<kind::Action>,
) -> Option<usize> {
    let own = rows
        .iter()
        .position(|row| row.node == TreeNode::Action(action))?;
    // Rows are in tree order, so what hides it is the last one shown
    // before it.
    let at = shown.partition_point(|&index| index <= own);
    shown[..at].last().copied()
}

/// How much of each shown row a run's highlight covers, 0 to 1: a
/// container's progress, and the running action's whole row.
fn run_marks(rows: &[TreeRow], shown: &[usize], run: &HighlightSnapshot) -> HashMap<usize, f32> {
    let mut marks: HashMap<usize, f32> = HashMap::new();
    if let Some(index) = run.running.and_then(|id| shown_holder(rows, shown, id)) {
        marks.insert(index, 1.0);
    }
    for &index in shown {
        if let TreeNode::Action(id) = rows[index].node {
            // No progress yet looks like an action that is not running.
            if let Some(fill) = run.fills.get(&id).filter(|fill| **fill > 0.0) {
                marks.insert(index, *fill as f32);
            }
        }
    }
    marks
}

/// Paint a run's highlight over the first `part` of this row, under its
/// label.
fn paint_mark(ui: &egui::Ui, part: f32, color: egui::Color32) {
    let mut rect = ui.available_rect_before_wrap();
    rect.set_width(rect.width() * part);
    Pen::new(ui.painter()).rect_filled(rect, Points::from(Radius::Xs), color.gamma_multiply(0.35));
}

/// The action tree's rows and what colours them.
pub(crate) struct TreeShown<'a> {
    pub rows: &'a [TreeRow],
    /// The selected actions, the one whose form shows first.
    pub selected: &'a [EntityId<kind::Action>],
    pub known: &'a sqyre_domain::KnownVariableNames,
    /// What a run of this macro highlights.
    pub run: &'a HighlightSnapshot,
}

/// Show the action tree in a vertical scroll area. `selected` syncs
/// the tree view's selection to the app's, the action whose form shows
/// first; the outcome reports changes.
pub(crate) fn tree_view(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    path: &Path,
    tree: TreeShown<'_>,
) -> TreeOutcome {
    let TreeShown {
        rows,
        selected,
        known,
        run,
    } = tree;
    let icon_side = Points::from(sqyre_theme::Size::Icon);
    let palette = theme.palette();
    let row_height = ui.spacing().interact_size.y.max(icon_side.get());
    let by_node: HashMap<TreeNode, usize> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| (row.node, index))
        .collect();
    let program_icons: HashMap<TreeNode, egui::TextureId> = rows
        .iter()
        .filter_map(|row| {
            let bytes = row.program_icon.as_deref()?;
            textures
                .bytes(ui.ctx(), "program-icon", bytes)
                .map(|tex| (row.node, tex.id()))
        })
        .collect();
    let mut view = Rows {
        marks: HashMap::new(),
        icon_side,
        pastels: palette.action_pastels,
        text_color: ui.visuals().text_color(),
        danger_color: to_egui_color(palette.danger),
        success_color: to_egui_color(palette.success),
        pill_fill: palette.accent,
        var_ref: palette.var_ref,
        warning: palette.action_pastels.warning,
        known: known.clone(),
        selected: selected.first().copied(),
        menu_pick: std::rc::Rc::new(std::cell::RefCell::new(None)),
        program_icons,
    };
    let shell_rows: Vec<ShellRow<TreeNode>> = rows
        .iter()
        .map(|row| ShellRow {
            id: row.node,
            depth: row.depth,
            is_dir: row.is_dir,
            selectable: !row.is_root(),
            open: row.is_root().then_some(true),
            hidden: row.is_root(),
            guide: by_node
                .get(&TreeNode::Action(row.node.owner()))
                .and_then(|&owner| rows[owner].category)
                .map_or(palette.accent, |category| {
                    pastel(category, &palette.action_pastels)
                }),
        })
        .collect();
    let state =
        TreeViewState::<TreeNode>::load(ui, ui.make_persistent_id(path)).unwrap_or_default();
    let shown = visible_rows(&shell_rows, &|row| {
        row.open.or(state.is_open(&row.id)).unwrap_or(true)
    });
    view.marks = run_marks(rows, &shown, run);
    let running = run
        .running
        .and_then(|id| shown_holder(rows, &shown, id))
        .map(|index| rows[index].node);
    let selected_nodes: Vec<TreeNode> = selected.iter().copied().map(TreeNode::Action).collect();
    let shell = tree_shell(
        ui,
        path,
        ShellRows {
            rows: &shell_rows,
            selected: &selected_nodes,
            follow: running.as_ref(),
        },
        ShellConfig {
            allow_drag_and_drop: true,
            multi_select: true,
            row_height,
        },
        // These rows take no focus of their own; the tree has it.
        &Cell::new(false),
        |index, tree_focused, ui| {
            if let Some(part) = view.marks.get(&index) {
                paint_mark(ui, *part, view.success_color);
            }
            let mut label = view.label_ui(&rows[index], tree_focused);
            label(ui, textures, theme);
        },
    );
    let mut outcome = TreeOutcome::default();
    for node in shell.selected {
        if !outcome.selected.contains(&node.owner()) {
            outcome.selected.push(node.owner());
        }
    }
    for action in &shell.actions {
        match action {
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
            TreeAction::SetSelected(_)
            | TreeAction::Activate(_)
            | TreeAction::DragExternal(_)
            | TreeAction::MoveExternal(_)
            | TreeAction::DirOpened(_)
            | TreeAction::DirClosed(_) => {}
        }
    }
    outcome.menu = view.menu_pick.borrow_mut().take();
    // Alt+Arrow moves the selected actions past a sibling, the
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
    outcome.nudge = move_down.filter(|_| !selected.is_empty());
    outcome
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
    // An Else moves only with its action, which holds it.
    let sources: Vec<EntityId<kind::Action>> = dnd
        .source
        .iter()
        .filter_map(|node| match node {
            TreeNode::Action(id) => Some(*id),
            TreeNode::Else(_) => None,
        })
        .collect();
    if sources.is_empty() {
        return None;
    }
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
    Some(TreeMove { sources, to, slot })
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

    /// A hidden root holding: loop (search (move, wait), set).
    fn nested(search_open: bool) -> Vec<ShellRow<&'static str>> {
        let row = |id, depth, open: Option<bool>, guide| ShellRow {
            id,
            depth,
            is_dir: open.is_some(),
            selectable: true,
            open,
            hidden: id == "root",
            guide,
        };
        let pastels = Theme::brand().palette().action_pastels;
        let (flow, detection) = (pastels.control_flow, pastels.detection);
        vec![
            row("root", 0, Some(true), flow),
            row("loop", 1, Some(true), flow),
            row("search", 2, Some(search_open), detection),
            row("move", 3, None, flow),
            row("wait", 3, None, flow),
            row("set", 2, None, flow),
        ]
    }

    fn guides_of(rows: &[ShellRow<&'static str>], selected: &'static str) -> Vec<Guide> {
        let shown = visible_rows(rows, &|row| row.open.unwrap_or(true));
        guides(rows, &shown, Some(&selected))
    }

    #[test]
    fn a_guide_branches_to_the_rows_directly_inside() {
        let rows = nested(true);
        assert_eq!(
            guides_of(&rows, "wait"),
            [
                Guide {
                    line: 0,
                    level: 0,
                    color: rows[1].guide,
                    selected: false,
                    branches: vec![(1, true), (4, false)],
                },
                Guide {
                    line: 1,
                    level: 1,
                    color: rows[2].guide,
                    selected: true,
                    branches: vec![(2, false), (3, false)],
                },
            ]
        );
    }

    #[test]
    fn a_closed_row_has_no_guide() {
        let rows = nested(false);
        let guides = guides_of(&rows, "set");
        assert_eq!(guides.len(), 1);
        assert_eq!(guides[0].branches, [(1, true), (2, false)]);
        assert!(guides[0].selected);
    }

    #[test]
    fn a_run_marks_the_running_row_or_the_closed_one_that_hides_it() {
        let ids: Vec<EntityId<kind::Action>> = (0..4).map(|_| EntityId::new()).collect();
        let list = TreeNodeRef::Action(ids[0]);
        let row = |id, depth, is_dir| TreeRow {
            node: TreeNode::Action(id),
            label: String::new(),
            icon: ActionIconSpec::Glyph(""),
            category: None,
            containing_list: list,
            depth,
            disabled: false,
            is_dir,
            problem: None,
            has_else: false,
            else_visible: false,
            pills: Vec::new(),
            tip: Vec::new(),
            targets_tip: Vec::new().into(),
            program_icon: None,
        };
        // A loop holding an action, then another action.
        let rows = [
            row(ids[0], 0, true),
            row(ids[1], 1, true),
            row(ids[2], 2, false),
            row(ids[3], 1, false),
        ];
        let mut run = HighlightSnapshot {
            running: Some(ids[2]),
            ..Default::default()
        };
        assert_eq!(
            run_marks(&rows, &[1, 2, 3], &run),
            HashMap::from([(2, 1.0)])
        );
        assert_eq!(run_marks(&rows, &[1, 3], &run), HashMap::from([(1, 1.0)]));
        run.fills.insert(ids[1], 0.5);
        assert_eq!(
            run_marks(&rows, &[1, 2, 3], &run),
            HashMap::from([(1, 0.5), (2, 1.0)])
        );
        assert_eq!(run_marks(&rows, &[1, 3], &run), HashMap::from([(1, 0.5)]));
    }
}
