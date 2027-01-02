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
use sqyre_theme::{ActionPastels, Color, Line, Palette, Radius, Theme};

use super::button::ButtonKind;
use super::drawn::{Pen, Points};
use super::list::MenuItem;
use super::pill::PillRun;
use super::place_tip::PlacePictures;
use crate::intent::HistoryStep;
use crate::path::{Path, Segment};
use crate::shell::to_egui_color;
use crate::view::Rest;
use crate::widgets::icon::{self, glyph, ActionIconSpec};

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

    /// The action this node is; none for an Else, which is never acted on
    /// by itself.
    pub fn action(self) -> Option<EntityId<kind::Action>> {
        match self {
            Self::Action(id) => Some(id),
            Self::Else(_) => None,
        }
    }

    /// Where the walk names this node.
    pub fn path(self) -> Path {
        match self {
            Self::Action(id) => Path::action(id),
            Self::Else(id) => Path::action(id).child(Segment::Else),
        }
    }

    /// The node that `path` goes through.
    pub fn at(path: &Path) -> Option<Self> {
        let id = path.action_id()?;
        Some(if path.segments().contains(&Segment::Else) {
            Self::Else(id)
        } else {
            Self::Action(id)
        })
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
    /// The action's whole name: the row's accessible name, and its
    /// shown text only while it has no pills (`action-tree.md`).
    pub label: String,
    /// How many actions an Else holds, in a bubble after its label.
    pub count: Option<usize>,
    pub icon: ActionIconSpec,
    /// The action's category: its row paints the pastel type badge
    /// behind the icon. `None` (an Else folder row) paints plain.
    pub category: Option<ActionCategory>,
    /// The list containing this row (where a beside-drop lands).
    pub containing_list: TreeNodeRef,
    pub depth: usize,
    pub disabled: bool,
    pub is_dir: bool,
    /// The problems at this row's action that no field on show marks
    /// (I17). Derived by the app, never computed by the walk.
    pub problem: Option<crate::ProblemMark>,
    /// Those and the ones on the rows that closing this one hides: its
    /// mark while it is closed.
    pub closed_problem: Option<crate::ProblemMark>,
    /// The row's action has an Else branch (its menu offers
    /// "Add else" while the branch is hidden).
    pub has_else: bool,
    /// The row's action's Else folder shows in the tree.
    pub else_visible: bool,
    /// Inline summary pill texts (`fields.md` pills and tips),
    /// derived by the app at commit.
    pub pills: Vec<String>,
    /// What the row's tooltip says; an Else has none.
    pub tip: Option<RowTip>,
    /// The points and search areas its shown fields name, pictured
    /// above the tip lines.
    pub places: Vec<crate::PlaceRef>,
    /// Image Search only: its tag filters' items, then the set it
    /// will search, as icon grids above the tip lines
    /// (`action-tree.md`).
    pub targets_tip: std::sync::Arc<[crate::TargetGroup]>,
    /// The saved process icon of the first program this action
    /// references, when the app stamped one: painted before
    /// its pills (`lists.md`, `action-tree.md`).
    pub program_icon: Option<std::sync::Arc<[u8]>>,
}

/// What an action row's tooltip says (`fields.md` pills and tips).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowTip {
    /// The action's type.
    pub title: String,
    /// Its shown fields, by the section they are in on the form.
    pub sections: Vec<TipSection>,
}

/// The fields a tooltip shows of one section of a form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TipSection {
    /// The section's title, empty for fields in none.
    pub title: &'static str,
    /// The `(label, value)` lines, in form order.
    pub lines: Vec<(String, String)>,
}

impl RowTip {
    /// The lines of every section.
    pub fn lines(&self) -> impl Iterator<Item = &(String, String)> {
        self.sections.iter().flat_map(|section| &section.lines)
    }

    /// The type after its `badge`.
    fn show_title(&self, ui: &mut egui::Ui, theme: &Theme, badge: (&ActionIconSpec, Color)) {
        crate::layout::centred_row(ui, |ui| {
            show_badge(ui, badge.0, badge.1);
            super::heading::group_heading(ui, theme, &self.title);
        });
    }

    /// The fields under their sections' titles, their values at one x in
    /// all of them.
    fn show_fields(
        &self,
        ui: &mut egui::Ui,
        theme: &Theme,
        known: &sqyre_domain::KnownVariableNames,
    ) {
        let names = self.lines().map(|(label, _)| label.as_str());
        let names = super::names::widest(ui, egui::TextStyle::Body, names);
        let width = names.min(super::names::most_width(ui.available_width()));
        for section in &self.sections {
            if !section.title.is_empty() {
                super::heading::tip_section_heading(ui, theme, section.title);
            }
            for (label, value) in &section.lines {
                let runs = super::pill::pill_runs(value, known);
                let name = super::names::NameCell::delimited(ui, label, width);
                let line = super::pill::chip_line_height(ui, &runs);
                super::names::led_row(
                    ui,
                    name.height(),
                    line,
                    |ui| {
                        let shown = name.show(ui);
                        super::labeled(&shown, egui::Role::Label, true, label);
                    },
                    |ui| {
                        // Brighter than its name.
                        let strong = ui.visuals().strong_text_color();
                        ui.visuals_mut().override_text_color = Some(strong);
                        super::pill::chip_line(ui, theme, &runs);
                    },
                );
            }
        }
    }
}

impl TreeRow {
    /// Whether this is the macro's root loop, which holds the tree
    /// but is not a row of it (`action-tree.md`).
    fn is_root(&self) -> bool {
        self.depth == 0
    }

    /// The problem mark it shows while it is `open`, or closed.
    fn mark(&self, open: bool) -> Option<&crate::ProblemMark> {
        let mark = if open {
            &self.problem
        } else {
            &self.closed_problem
        };
        mark.as_ref()
    }

    /// Whether this row goes on from the one before it at its level, as
    /// an Else does from its action (`action-tree.md`).
    pub fn continues(&self) -> bool {
        matches!(self.node, TreeNode::Else(_))
    }

    /// Whether this row holds `next`, the row after it or after others it
    /// holds: one inside it, or its Else, which stands at its level.
    pub fn holds(&self, next: &TreeRow) -> bool {
        next.depth > self.depth || (next.depth == self.depth && next.continues())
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

/// What the tree's menus may do now to the macro it shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeCommands {
    /// Why the macro may not change now, if it may not.
    pub blocked: Option<&'static str>,
    /// The steps there are to take, and what each says it would do.
    pub steps: Vec<(HistoryStep, String)>,
}

/// What one of the tree's menus picked (`action-tree.md`): a row's acts
/// on that row, and the one of the space no row covers on the macro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeMenuPick {
    Edit(EntityId<kind::Action>),
    AddElse(EntityId<kind::Action>),
    ToggleDisabled(EntityId<kind::Action>),
    Copy(EntityId<kind::Action>),
    Cut(EntityId<kind::Action>),
    /// Paste where a new action goes while this row alone is selected.
    PasteAt(TreeNode),
    Delete(EntityId<kind::Action>),
    HideElse(EntityId<kind::Action>),
    /// Add an action at the macro's end.
    AddAtEnd,
    /// Paste at the macro's end.
    PasteAtEnd,
    /// Undo or redo a change of the library.
    Step(HistoryStep),
}

/// What one tree frame produced.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeOutcome {
    /// The selection changed to these rows. Empty when nothing changed,
    /// unless [`Self::cleared`].
    pub selected: Vec<TreeNode>,
    /// Empty space of the tree was clicked: no row is selected.
    pub cleared: bool,
    /// A drop completed.
    pub moved: Option<TreeMove>,
    /// Alt+Arrow asked to move the selected actions one place: down, or
    /// else up.
    pub nudge: Option<bool>,
    /// A context-menu pick, on one row or beside them all.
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
    /// Its text was cut short to fit.
    cut: bool,
}

impl PreparedPill {
    /// Lay `runs` out on a `fill` pill at most `room` wide, cutting the
    /// text short where it does not fit (`surfaces.md`). Each reference
    /// is a smaller pill nested in the outer one, in the warning colour
    /// while its variable is unknown (`fields.md`).
    fn new(
        ui: &egui::Ui,
        theme: &Theme,
        font: &egui::FontId,
        runs: &[PillRun],
        fill: Color,
        room: f32,
    ) -> Self {
        let gap = ui.spacing().item_spacing.x;
        let pen = Pen::new(ui.painter());
        let has_ref = runs
            .iter()
            .any(|run| matches!(run, PillRun::Reference { .. }));
        let band_pad_y = if has_ref { gap } else { 0.0 };
        let mut size = egui::vec2(gap * 2.0, 0.0);
        let mut prepared = Vec::new();
        let mut cut = false;
        for run in runs {
            let (text, chip) = match run {
                PillRun::Text(text) => (text, None),
                PillRun::Reference { name, known } => {
                    let fill = super::pill::chip_fill(theme, *known);
                    let colors = (to_egui_color(fill), to_egui_color(fill.readable_on()));
                    (name, Some(colors))
                }
            };
            let chip_pad = chip.map_or(0.0, |_| gap * 2.0);
            let shown = super::elide::elided_shown(ui, text, font, room - size.x - chip_pad);
            cut = shown != *text;
            let fg = chip.map_or(to_egui_color(fill.readable_on()), |(_, fg)| fg);
            let galley = pen.layout_no_wrap(shown, font.clone(), fg);
            let width = galley.size().x + chip_pad;
            size.x += width;
            size.y = size.y.max(galley.size().y);
            prepared.push(PreparedRun {
                galley,
                width,
                chip,
            });
            if cut {
                break;
            }
        }
        size.y += (band_pad_y + gap) * 2.0;
        Self {
            runs: prepared,
            size,
            band_pad_y,
            cut,
        }
    }

    /// Paint the pill at `rect`, its text struck through when `struck`.
    fn paint(&self, ui: &egui::Ui, rect: egui::Rect, fill: Color, struck: bool) {
        let gap = ui.spacing().item_spacing.x;
        let fg = to_egui_color(fill.readable_on());
        let pen = Pen::new(ui.painter());
        pen.rect_filled(rect, Points::from(Radius::Md), to_egui_color(fill));
        let band = rect.shrink(gap);
        let mut x = band.min.x;
        for run in &self.runs {
            let mut text_pos = egui::pos2(x, band.min.y + self.band_pad_y);
            if let Some((chip_fill, _)) = run.chip {
                let chip = egui::Rect::from_min_size(
                    egui::pos2(x, band.min.y),
                    egui::vec2(run.width, band.height()),
                );
                // An action's fill may be close to the chip's.
                pen.rect(
                    chip,
                    Points::from(Radius::Xs),
                    chip_fill,
                    pen.stroke(
                        Points::from(Line::Hairline),
                        to_egui_color(fill.outline_on()),
                    ),
                    egui::StrokeKind::Inside,
                );
                text_pos.x += gap;
            }
            let run_fg = run.chip.map_or(fg, |(_, fg)| fg);
            let text = egui::Rect::from_min_size(text_pos, run.galley.size());
            pen.galley(text_pos, run.galley.clone(), run_fg);
            if struck {
                let stroke =
                    egui::Stroke::new(ui.visuals().widgets.inactive.fg_stroke.width, run_fg);
                pen.segment([text.left_center(), text.right_center()], stroke);
            }
            x += run.width;
        }
    }
}

struct Rows {
    /// What a run's highlight covers of each row, by place in the rows.
    marks: HashMap<usize, f32>,
    icon_side: Points,
    palette: Palette,
    text_color: egui::Color32,
    /// The palette's success green, for a run's highlight.
    success_color: egui::Color32,
    /// The selected macro's known variable names: a pill
    /// reference chips known or unknown against them.
    known: sqyre_domain::KnownVariableNames,
    /// The main selected row, for Shift+F10 on it.
    selected: Option<TreeNode>,
    /// A context-menu pick made inside a row's `label_ui`.
    menu_pick: std::rc::Rc<std::cell::RefCell<Option<TreeMenuPick>>>,
    /// Why the rows' menus may not change the macro now, if they may not.
    blocked: Option<&'static str>,
    /// Only what a search found shows: no row moves.
    searched: bool,
    /// Whether the pointer is on a row's grip, made in its `label_ui`.
    on_grip: std::rc::Rc<Cell<bool>>,
    /// Whether a problem mark was clicked this frame, so the click is
    /// not a row click (`layout.md`).
    mark_clicked: std::rc::Rc<Cell<bool>>,
    /// Rows' stamped program icons resolved to textures for this
    /// frame, by node.
    program_icons: HashMap<TreeNode, egui::TextureId>,
}

/// The pastel fill of `category` (exhaustive: a new category is a
/// new arm here and a new theme field).
pub(super) fn pastel(category: ActionCategory, pastels: &ActionPastels) -> Color {
    match category {
        ActionCategory::MouseKeyboard => pastels.mouse_keyboard,
        ActionCategory::Detection => pastels.detection,
        ActionCategory::Variables => pastels.variables,
        ActionCategory::ControlFlow => pastels.control_flow,
        ActionCategory::Wait => pastels.wait,
        ActionCategory::Miscellaneous => pastels.miscellaneous,
    }
}

/// The one colour of an action's badge, pills and guide
/// (`action-tree.md`); the accent where there is no action.
fn action_fill(category: Option<ActionCategory>, palette: &Palette) -> Color {
    category.map_or(palette.accent, |category| {
        pastel(category, &palette.action_pastels)
    })
}

/// The text of a row's label, and of its pills.
const LABEL_STYLE: egui::TextStyle = egui::TextStyle::Body;
const PILL_STYLE: egui::TextStyle = egui::TextStyle::Small;

/// The room of the grip, `side` wide, at the right end of `node`'s row. An
/// action is moved by one, and an Else only with its action
/// (`action-tree.md`).
fn grip_width(ui: &egui::Ui, node: TreeNode, side: Points) -> f32 {
    match node {
        TreeNode::Action(_) => side.get() + ui.spacing().item_spacing.x,
        TreeNode::Else(_) => 0.0,
    }
}

impl Rows {
    /// How wide the row's contents are when nothing is cut short: what
    /// [`Self::label_ui`] shows, and its grip.
    fn width(&self, ui: &egui::Ui, theme: &Theme, row: &TreeRow, open: bool) -> f32 {
        let gap = ui.spacing().item_spacing.x;
        let icon = self.icon_side.get() + gap;
        let program = self.program_icons.contains_key(&row.node);
        let icons = icon * (1.0 + f32::from(program)) + grip_width(ui, row.node, self.icon_side);
        let mark = super::problem_mark::problem_mark_width(ui, row.mark(open));
        let text = if row.pills.is_empty() {
            let count = row.count.map_or(0.0, |count| {
                super::count::CountBubble::new(ui, theme, count).size().x
            });
            super::names::widest(ui, LABEL_STYLE, [row.label.as_str()]) + gap + count
        } else {
            let font = PILL_STYLE.resolve(ui.style());
            let fill = action_fill(row.category, &self.palette);
            let pills = row.pills.iter().map(|pill| {
                let runs = super::pill::pill_runs(pill, &self.known);
                PreparedPill::new(ui, theme, &font, &runs, fill, f32::INFINITY)
                    .size
                    .x
                    + gap
            });
            pills.sum()
        };
        icons + mark + text
    }

    fn label_ui(
        &self,
        row: &TreeRow,
        open: bool,
        tree_focused: bool,
    ) -> impl FnMut(&mut egui::Ui, &mut Rest<'_>) {
        let icon = row.icon.clone();
        let label = row.label.clone();
        let count = row.count;
        let has_badge = row.category.is_some();
        let fill = action_fill(row.category, &self.palette);
        let side = self.icon_side;
        let text = self.text_color;
        let disabled = row.disabled;
        let problem = row.mark(open).cloned();
        let node = row.node;
        let menu_lines = row_menu_lines(row, self.blocked);
        let is_selected = self.selected == Some(node);
        let menu_pick = self.menu_pick.clone();
        let over_grip = self.on_grip.clone();
        let searched = self.searched;
        let mark_clicked = self.mark_clicked.clone();
        let pills = row.pills.clone();
        let tip = row.tip.clone();
        let places = row.places.clone();
        let targets_tip = row.targets_tip.clone();
        let program_tex = self.program_icons.get(&row.node).copied();
        let known = self.known.clone();
        move |ui: &mut egui::Ui, rest: &mut Rest<'_>| {
            let theme = rest.theme;
            let label = label.clone();
            let rect = ui.available_rect_before_wrap();
            let font = PILL_STYLE.resolve(ui.style());
            let mark_w = super::problem_mark::problem_mark_width(ui, problem.as_ref());
            let grip_w = grip_width(ui, node, side);
            let mut on_mark = false;
            crate::layout::centred_row(ui, |ui| {
                if disabled {
                    ui.multiply_opacity(ui.visuals().disabled_alpha());
                }
                if has_badge {
                    show_badge(ui, &icon, fill);
                } else {
                    icon::action_icon(ui, &icon, side, text);
                }
                // The referenced program's icon leads the pills
                // (`action-tree.md`).
                if let Some(tex) = program_tex {
                    icon::texture_icon(ui, tex);
                }
                if pills.is_empty() {
                    // A long name is cut short in its row, with its
                    // whole text as its accessible name and on hover
                    // (`surfaces.md`).
                    let bubble =
                        count.map(|count| super::count::CountBubble::new(ui, theme, count));
                    let mut room = ui.available_width() - mark_w - grip_w;
                    if let Some(bubble) = &bubble {
                        room -= bubble.size().x;
                    }
                    let look = |mut name: egui::RichText| {
                        if disabled {
                            name = name.strikethrough();
                        }
                        // Not selectable: selecting its text would keep the
                        // row's own clicks and drags from the tree.
                        egui::Label::new(name).selectable(false)
                    };
                    let (response, cut) =
                        super::elide::elided_label(ui, &label, LABEL_STYLE, room, look);
                    if cut {
                        crate::surface::tip(ui, &response, &label);
                    }
                    if let Some(bubble) = bubble {
                        let name = bubble.name(&label);
                        super::labeled(&response, egui::Role::Label, true, &name);
                        bubble.on_name(ui, &response);
                    }
                } else {
                    let mut pills_rect = egui::Rect::NOTHING;
                    for pill in &pills {
                        // The pill that does not fit is cut short, and those
                        // after it are left to the tooltip (`action-tree.md`).
                        let room = ui.available_width() - mark_w - grip_w;
                        let runs = super::pill::pill_runs(pill, &known);
                        let prepared = PreparedPill::new(ui, theme, &font, &runs, fill, room);
                        if prepared.size.x > room {
                            break;
                        }
                        let (rect, _) = ui.allocate_exact_size(prepared.size, egui::Sense::hover());
                        prepared.paint(ui, rect, fill, disabled);
                        pills_rect = pills_rect.union(rect);
                        if prepared.cut {
                            break;
                        }
                    }
                    // The pills stand for the action's name, which stays the
                    // row's accessible name.
                    if !pills_rect.is_positive() {
                        pills_rect = ui.min_rect();
                    }
                    let name = ui.interact(
                        pills_rect,
                        ui.make_persistent_id(("tree-row-name", node)),
                        egui::Sense::hover(),
                    );
                    super::labeled(&name, egui::Role::Label, true, &label);
                }
                if let Some(problem) = &problem {
                    let mark = super::problem_mark::problem_mark(ui, theme, problem, rest.intents);
                    on_mark = mark.contains_pointer();
                    if mark.clicked() {
                        mark_clicked.set(true);
                    }
                }
            });
            let mut on_grip = false;
            if grip_w > 0.0 {
                let square = egui::vec2(side.get(), rect.height());
                let square = egui::Align2::RIGHT_CENTER.align_size_within_rect(square, rect);
                // Sensed as the press beside a button is (`layout.md`).
                let reach = egui::vec2(ui.style().interaction.interact_radius, 0.0);
                let grip = ui.interact(
                    square.expand2(reach),
                    ui.make_persistent_id(("tree-row-grip", node)),
                    egui::Sense::hover(),
                );
                let weak = ui.visuals().weak_text_color();
                let (grip, color, tip) = if searched {
                    let off = weak.gamma_multiply(ui.visuals().disabled_alpha());
                    (grip, off, "Clear the search to move actions")
                } else {
                    let grip = grip.on_hover_cursor(egui::CursorIcon::Grab);
                    (grip, weak, "Drag to move")
                };
                let dots = ActionIconSpec::Glyph(glyph::DOTS_SIX_VERTICAL);
                icon::paint(ui.painter(), square, &dots, color);
                super::labeled(&grip, egui::Role::Label, !searched, tip);
                crate::surface::tip(ui, &grip, tip);
                on_grip = grip.contains_pointer();
                over_grip.set(over_grip.get() || (on_grip && !searched));
            }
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
            let menu_id = ui.make_persistent_id(("tree-row-menu", node));
            let secondary = menu_asked(ui, &sense, menu_id, !on_grip);
            let (open_now, anchor) =
                super::list::row_menu_open(ui, rect, secondary, is_selected && tree_focused);
            let picked = super::list::menu_pick(ui, theme, menu_id, anchor, open_now, &menu_lines);
            if let Some(pick) = picked {
                *menu_pick.borrow_mut() = Some(pick);
            }
            // Hovering the row shows its fields in a tooltip
            // (`fields.md` pills and tips), anchored on the row;
            // the pictures of its places and an Image Search row's
            // item grids lead them (`action-tree.md`). The problem mark and the grip have
            // their own tips.
            if !on_mark && !on_grip && (tip.is_some() || !targets_tip.is_empty()) {
                let named = if crate::layout::pointer_on(&sense) {
                    places.as_slice()
                } else {
                    &[]
                };
                let marked = named.iter().cloned().map(crate::Intent::Preview);
                rest.intents.extend(marked);
                let pictures = PlacePictures::of(ui.ctx(), rest, named);
                crate::surface::Surface::tooltip(&sense).show(ui, |ui| {
                    if let Some(tip) = &tip {
                        tip.show_title(ui, theme, (&icon, fill));
                    }
                    // Before the fields, which may be more than the window
                    // has room for.
                    pictures.show_small(ui, rest);
                    for group in targets_tip.iter() {
                        super::icon_grid::target_group(
                            ui,
                            rest.textures,
                            theme,
                            group,
                            &known,
                            None,
                        );
                    }
                    if let Some(tip) = &tip {
                        tip.show_fields(ui, theme, &known);
                    }
                });
            }
        }
    }
}

/// Whether the pointer asks for the menu of `area`: a secondary click
/// there, or a finger held on it where `holds`.
fn menu_asked(ui: &egui::Ui, area: &egui::Response, menu: egui::Id, holds: bool) -> bool {
    let held =
        holds && !egui::Popup::is_id_open(ui.ctx(), menu) && crate::surface::finger_rests(ui.ctx());
    area.contains_pointer() && (held || ui.input(|i| i.pointer.secondary_clicked()))
}

/// What an item of the tree's menus picks, or why it is off.
type Pick = Result<TreeMenuPick, &'static str>;

type MenuLines = Vec<Vec<MenuItem<TreeMenuPick>>>;

/// `pick`, unless the macro may not change now.
fn unless(blocked: Option<&'static str>, pick: TreeMenuPick) -> Pick {
    blocked.map_or(Ok(pick), Err)
}

/// The line of Cut, Paste and Copy every menu of the tree has. Cut and
/// Copy act on `on`, and are off with the reason when there is none.
fn clipboard_line(
    on: Result<EntityId<kind::Action>, &'static str>,
    paste: TreeMenuPick,
    blocked: Option<&'static str>,
) -> Vec<MenuItem<TreeMenuPick>> {
    let neutral = |pick, label, icon| MenuItem::new(pick, label, icon, ButtonKind::Neutral);
    let cut = on.and_then(|id| unless(blocked, TreeMenuPick::Cut(id)));
    vec![
        neutral(cut, "Cut", glyph::SCISSORS),
        neutral(unless(blocked, paste), "Paste", glyph::CLIPBOARD),
        neutral(on.map(TreeMenuPick::Copy), "Copy", glyph::COPY),
    ]
}

/// The menu of `row` (`action-tree.md`), line by line.
fn row_menu_lines(row: &TreeRow, blocked: Option<&'static str>) -> MenuLines {
    let neutral =
        |pick, label, icon| vec![MenuItem::new(Ok(pick), label, icon, ButtonKind::Neutral)];
    let paste = TreeMenuPick::PasteAt(row.node);
    let owner = match row.node {
        TreeNode::Action(id) => id,
        TreeNode::Else(id) => {
            return vec![
                neutral(TreeMenuPick::HideElse(id), "Disable", glyph::STOP),
                clipboard_line(Err("An Else goes with its action"), paste, blocked),
            ];
        }
    };
    let mut lines = vec![neutral(TreeMenuPick::Edit(owner), "Edit", glyph::PENCIL)];
    if row.has_else && !row.else_visible {
        let add = Ok(TreeMenuPick::AddElse(owner));
        let add = MenuItem::new(add, "Add else", glyph::PLUS, ButtonKind::Create);
        lines.push(vec![add]);
    }
    let (label, icon) = if row.disabled {
        ("Enable", glyph::PLAY)
    } else {
        ("Disable", glyph::STOP)
    };
    let delete = unless(blocked, TreeMenuPick::Delete(owner));
    let delete = MenuItem::new(delete, "Delete", glyph::TRASH, ButtonKind::Danger);
    lines.extend([
        neutral(TreeMenuPick::ToggleDisabled(owner), label, icon),
        clipboard_line(Ok(owner), paste, blocked),
        vec![delete],
    ]);
    lines
}

/// The menu of the space no row covers (`action-tree.md`), line by line.
/// Cut and Copy act on what is `selected`.
fn space_menu_lines(commands: &TreeCommands, selected: &[TreeNode]) -> MenuLines {
    let blocked = commands.blocked;
    let add = unless(blocked, TreeMenuPick::AddAtEnd);
    let on = selected.iter().find_map(|node| node.action());
    let on = on.ok_or("No action is selected");
    let mut lines = vec![
        vec![MenuItem::new(
            add,
            "Add action",
            glyph::PLUS,
            ButtonKind::Create,
        )],
        clipboard_line(on, TreeMenuPick::PasteAtEnd, blocked),
    ];
    lines.extend(commands.steps.iter().map(|(step, tip)| {
        let pick = Ok(TreeMenuPick::Step(*step));
        let mut item = MenuItem::new(pick, step.label(), step.icon(), ButtonKind::Neutral);
        item.tip.clone_from(tip);
        vec![item]
    }));
    lines
}

/// An action's type badge, an icon wide.
fn show_badge(ui: &mut egui::Ui, spec: &ActionIconSpec, fill: Color) {
    let side = egui::Vec2::splat(sqyre_theme::Size::Icon.points());
    let (rect, _) = ui.allocate_exact_size(side, egui::Sense::hover());
    paint_badge(ui.painter(), rect, spec, fill);
}

/// The pastel type badge in `rect`: a rounded category fill with a
/// hairline stroke, the type's icon centred in the fill's contrast colour
/// (today's tree chrome, on theme steps).
pub(super) fn paint_badge(
    painter: &egui::Painter,
    rect: egui::Rect,
    spec: &ActionIconSpec,
    fill: Color,
) {
    let egui_fill = to_egui_color(fill);
    let pen = Pen::new(painter);
    pen.rect(
        rect,
        Points::from(Radius::Md),
        egui_fill,
        pen.stroke(Points::from(Line::Hairline), egui_fill.gamma_multiply(0.7)),
        egui::StrokeKind::Outside,
    );
    let fg = to_egui_color(fill.readable_on());
    icon::paint(painter, rect.expand(-1.0), spec, fg);
}

/// How an open dir shows which rows it holds (`lists.md`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Nesting {
    /// A line in this colour, with a branch in its own colour to each row
    /// directly inside.
    Guide(Color),
    /// A block of this tint behind the dir and all it holds. Blocks lie on
    /// the blocks around them, so each level is a step stronger.
    Block(Color),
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
    /// Dirs only: this row goes on from the dir before it at its own
    /// level (an action's Else): it is hidden while that one is closed,
    /// and that one's guide runs down to it.
    pub continues: bool,
    /// How a dir shows what it holds. Its colour is also that of the branch
    /// that reaches the row, dir or not.
    pub nesting: Nesting,
}

impl<Id: Clone + std::fmt::Debug + std::hash::Hash + Eq + Send + Sync + 'static> ShellRow<Id> {
    /// Whether the row is open, by the view's `state` where the caller does
    /// not say.
    fn is_open(&self, state: &TreeViewState<Id>) -> bool {
        self.open.or(state.is_open(&self.id)).unwrap_or(true)
    }
}

/// What one shell frame produced: the selected selectable row, the
/// dirs opened or closed, and the raw drag actions for the caller
/// that allows drag-and-drop to map.
pub(crate) struct ShellOutcome<Id> {
    /// The rows a click or key selected, or none.
    pub selected: Vec<Id>,
    /// An arrow key selected them, stepping through the rows.
    pub stepped: bool,
    /// Empty space of the tree was clicked.
    pub cleared: bool,
    pub toggled: Vec<Id>,
    pub actions: Vec<TreeAction<Id>>,
    /// The space under the last row, if any shows.
    pub(crate) space: Option<egui::Rect>,
}

/// How wide the contents of the row at a place in the rows are.
type RowWidth<'a> = dyn Fn(&egui::Ui, usize) -> f32 + 'a;

/// The rows a shell shows, and which of them matter most.
pub(crate) struct ShellRows<'a, Id> {
    pub rows: &'a [ShellRow<Id>],
    /// The selected rows, the main one first.
    pub selected: &'a [Id],
    /// The row to scroll to when it changes.
    pub follow: Option<&'a Id>,
    /// How wide what a row shows is, where the rows scroll sideways when
    /// they do not fit; else each is cut short in the panel.
    pub widths: Option<&'a RowWidth<'a>>,
}

/// How the shared shell is shown: drag-and-drop or not, and the
/// row height every row is built at.
pub(crate) struct ShellConfig {
    pub allow_drag_and_drop: bool,
    pub row_height: f32,
    /// Ctrl and Shift with a click or an arrow select several rows.
    pub multi_select: bool,
    /// Scrolled to its end, the tree shows a row's height of space under
    /// its last row, for the menu of that space.
    pub space_below: bool,
    /// A click on empty space leaves the selection as it is.
    pub keep_selection: bool,
    /// A row that holds others leads with an arrow that opens and closes it.
    pub arrows: bool,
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
        widths,
    } = shown;
    let id = ui.make_persistent_id(path);
    let indent = indent();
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
    let mut outcome = ShellOutcome {
        selected: Vec::new(),
        stepped: false,
        cleared: false,
        toggled: Vec::new(),
        actions: Vec::new(),
        space: None,
    };
    // An outside selection syncs in and scrolls into view once
    // (`lists.md`); a selection the caller already holds does not.
    let mut reveal: Option<Id> = None;
    let main = selected.first();
    if selected.is_empty() {
        if !state.selected().is_empty() {
            state.set_selected(Vec::new());
        }
    } else if let Some(main) = main {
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
    let last_followed: Option<usize> = super::temp::temp_state(ui.ctx(), id.with("followed"));
    if followed.is_some() && followed != last_followed {
        reveal = follow.cloned();
    }
    super::temp::set_temp_state(ui.ctx(), id.with("followed"), followed);
    let tree_focused = ui.memory(|m| m.has_focus(id))
        || super::temp::temp_state::<bool>(ui.ctx(), id.with("row-focused"));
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
            let visible = visible_selectable(rows, &|row| row.is_open(&state));
            let current = main
                .and_then(|sel| visible.iter().position(|node| node == sel))
                .or_else(|| {
                    state
                        .selected()
                        .first()
                        .and_then(|sel| visible.iter().position(|node| node == sel))
                });
            if let Some(next) = super::list::stepped(current, step, visible.len()) {
                let target = visible[next].clone();
                state.set_one_selected(target.clone());
                outcome.selected = vec![target.clone()];
                outcome.stepped = true;
                reveal = Some(target);
            }
        }
    }
    // ← and → close and open the one selected row, and go nowhere else
    // (`lists.md`): the view's own would move the selection. A row that has
    // the keyboard itself takes them where it is painted.
    if ui.memory(|m| m.has_focus(id)) {
        if let Some(open) = super::list::take_open_key(ui) {
            let only = main.filter(|_| selected.len() == 1);
            let row = only.and_then(|id| by_id.get(id)).map(|&index| &rows[index]);
            if let Some(row) = row.filter(|row| row.is_dir && row.is_open(&state) != open) {
                state.set_openness(row.id.clone(), open);
                outcome.toggled.push(row.id.clone());
                // The caller has laid this frame's rows out as they were.
                ui.ctx().request_repaint();
            }
        }
    }
    let shown = visible_rows(rows, &|row| row.is_open(&state));
    let room = ui.available_width();
    let spans = widths.map(|width| row_spans(ui, rows, &shown, room, width));
    // The reveal scroll, in the scroll area's own offset terms: the
    // target's row against last frame's offset (kept in temp
    // state), moved only as far as showing it needs.
    let stride = config.row_height + ui.spacing().item_spacing.y;
    let mut area = egui::ScrollArea::new([spans.is_some(), true])
        .id_salt(id)
        .auto_shrink([false, false]);
    if let Some(target) = &reveal {
        let line = shown.iter().position(|&index| &rows[index].id == target);
        if let Some(line) = line {
            let last: egui::Vec2 = super::temp::temp_state(ui.ctx(), id.with("scroll-offset"));
            let top = line as f32 * stride;
            let row = egui::Rangef::new(top, top + stride);
            area = area.vertical_scroll_offset(revealing(last.y, row, ui.available_height()));
            if let Some(spans) = &spans {
                area = area.horizontal_scroll_offset(revealing(last.x, spans[line], room));
            }
        }
    }
    let widest = spans.iter().flatten().map(|span| span.max);
    let widest = widest.fold(0.0, f32::max);
    // The view stores each row's label closure in its builder, so
    // the painter is shared behind a cell and borrowed per row.
    let paint = std::rc::Rc::new(std::cell::RefCell::new(paint));
    let show_rows = |ui: &mut egui::Ui| {
        super::list::fit_to_whole_viewport(ui);
        if !config.arrows {
            ui.spacing_mut().icon_width = 0.0;
        }
        // A finite max width (the scroll width) so row labels are
        // laid out — and cut short — against the panel, or the widest
        // row that scrolls, not an infinite one (`surfaces.md` elision).
        let width = ui.available_width().max(widest);
        // The guides are the shell's own: the view draws every
        // level's in one colour.
        let origin = ui.cursor().min;
        let height = shown.len() as f32 * stride;
        // The view's own mark of a selected row is lost on a stripe while
        // the keyboard is elsewhere.
        let marked = |line: usize| selected.contains(&rows[shown[line]].id);
        let tint = ui.visuals().widgets.hovered.weak_bg_fill;
        super::stripe::stripes(ui, origin.y, stride, shown.len(), marked, tint);
        let guides = guides(rows, &shown, main);
        paint_blocks(ui, origin, stride, indent, &guides);
        // The view fills a panel taller than this, so only one that the
        // rows fill scrolls for it.
        let least = if config.space_below {
            height + stride
        } else {
            0.0
        };
        let (response, actions) = TreeView::new(id)
            .allow_multi_selection(config.multi_select)
            .allow_drag_and_drop(config.allow_drag_and_drop)
            .indent_hint_style(IndentHintStyle::None)
            .override_indent(Some(indent.get()))
            .min_width(width)
            .max_width(width)
            .min_height(least)
            .show_state(ui, &mut state, |builder| {
                let mut pos = 0;
                let level = BuildLevel {
                    rows,
                    paint: &paint,
                    row_height: config.row_height,
                    allow_drag_and_drop: config.allow_drag_and_drop,
                    tree_focused,
                    arrows: config.arrows,
                };
                build_level(builder, &level, &mut pos, 0);
            });
        paint_guides(ui, origin, stride, &guides);
        // The view takes the drag that begins on it, for a click when it
        // moves no row; that one scrolls instead, as over any other list.
        let scrolls = response.drag_started() && !config.allow_drag_and_drop;
        let end = origin.y + height;
        (scrolls, if scrolls { Vec::new() } else { actions }, end)
    };
    let empty = super::list::sense_empty(ui, ui.available_rect_before_wrap(), id.with("away"));
    let output = super::list::scroll_at_edge(ui, area, |ui, area| area.show(ui, show_rows));
    let (scrolls, actions, end) = output.inner;
    let space = output.inner_rect;
    let space = space.with_min_y(end.max(space.top()));
    outcome.space = space.is_positive().then_some(space);
    // The space under the last row is the tree's empty space: a click
    // there unselects, unless this tree keeps its selection (`lists.md`).
    if outcome
        .space
        .is_some_and(|space| empty.clicked_empty(ui, space, false))
    {
        empty_click(&config, &mut state, selected, &mut outcome);
    }
    if scrolls {
        ui.ctx().set_dragged_id(output.id.with("area"));
        // The view has selected the row the drag began on.
        state.set_selected(selected.to_vec());
    }
    for action in &actions {
        match action {
            TreeAction::SetSelected(nodes)
            | TreeAction::Activate(Activate {
                selected: nodes, ..
            }) => {
                let picked: Vec<Id> = nodes.iter().filter(|id| selectable(id)).cloned().collect();
                if !picked.is_empty() {
                    outcome.selected = picked;
                } else if nodes.is_empty() {
                    empty_click(&config, &mut state, selected, &mut outcome);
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
    super::temp::set_temp_state(ui.ctx(), id.with("row-focused"), focused.get());
    super::temp::set_temp_state(
        ui.ctx(),
        id.with("scroll-offset"),
        output.state.clamped_offset(),
    );
    state.store(ui, id);
    outcome
}

/// Empty space of the tree was clicked: keep the selection, or clear it
/// (`lists.md`).
fn empty_click<Id>(
    config: &ShellConfig,
    state: &mut TreeViewState<Id>,
    selected: &[Id],
    outcome: &mut ShellOutcome<Id>,
) where
    Id: Clone + std::fmt::Debug + std::hash::Hash + Eq + Send + Sync + 'static,
{
    outcome.cleared = true;
    let kept = if config.keep_selection { selected } else { &[] };
    state.set_selected(kept.to_vec());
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

/// How many of `rows`, whose caller says which dirs are open, show.
pub(crate) fn shown_lines<Id>(rows: &[ShellRow<Id>]) -> usize {
    visible_rows(rows, &|row| row.open.unwrap_or(true)).len()
}

/// The rows the view builds: every row not under a closed dir, in
/// pre-order (indices into `rows`).
fn visible_rows<Id>(rows: &[ShellRow<Id>], open_of: &impl Fn(&ShellRow<Id>) -> bool) -> Vec<usize> {
    let mut visible = Vec::new();
    let mut enclosing: Vec<bool> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        // At a row's own level still stands the dir it may go on from.
        let continued_open = !row.continues || enclosing.get(row.depth).is_none_or(|open| *open);
        enclosing.truncate(row.depth);
        if !row.hidden && continued_open && enclosing.iter().all(|open| *open) {
            visible.push(index);
        }
        if row.is_dir {
            enclosing.push(continued_open && open_of(row));
        }
    }
    visible
}

/// The scroll offset that shows `span` in a `viewport` that long: the
/// `last` one, moved no further than that takes. Of a longer one the
/// start shows.
fn revealing(last: f32, span: egui::Rangef, viewport: f32) -> f32 {
    last.max(span.max - viewport).min(span.min).max(0.0)
}

/// From where to where each of the `shown` rows reaches when it is not cut
/// short. A long one is, in a panel `room` wide, once it is as wide as the
/// widest entry box, or as a row of the first level gets there
/// (`action-tree.md`). `width` measures only rows that may not fit.
fn row_spans<Id>(
    ui: &egui::Ui,
    rows: &[ShellRow<Id>],
    shown: &[usize],
    room: f32,
    width: &RowWidth<'_>,
) -> Vec<egui::Rangef> {
    let gap = ui.spacing().item_spacing.x;
    let first = shown.iter().map(|&index| rows[index].depth).min();
    // The arrow, with a gap on each side, and one after the row.
    let around = ui.spacing().icon_width + gap * 3.0;
    let most = ui.spacing().text_edit_width.min(room - around);
    let spans = shown.iter().map(|&index| {
        let level = rows[index].depth - first.unwrap_or_default();
        let left = (indent() * level as f32).get();
        let full = left + around + most;
        let right = if full > room {
            full.min(left + around + width(ui, index))
        } else {
            full
        };
        egui::Rangef::new(left, right)
    });
    spans.collect()
}

/// How far each level stands in from the one holding it.
fn indent() -> Points {
    Points::from(sqyre_theme::Size::IconMark) * 2.0
}

/// What one open row's guide or block (`lists.md`) goes round: the rows
/// directly inside it, and the row that continues it. Lines are places in
/// the shown rows.
#[derive(Debug, PartialEq)]
struct Guide {
    line: usize,
    /// The line of the last row inside it, however deep.
    end: usize,
    level: usize,
    nesting: Nesting,
    /// The selected row is directly inside, or continues it.
    selected: bool,
    /// The line of the row that goes on from this one, at its level.
    continued: Option<usize>,
    /// The branch to each row directly inside.
    branches: Vec<Branch>,
}

/// What a guide's branch to one row needs of that row.
#[derive(Debug, PartialEq)]
struct Branch {
    line: usize,
    /// The row leads with an arrow of its own.
    has_arrow: bool,
    nesting: Nesting,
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
        while around.pop_if(|(depth, _)| *depth > row.depth).is_some() {}
        let before = around.pop_if(|(depth, _)| *depth == row.depth);
        let hangs_from = if let Some((_, before)) = before.filter(|_| row.continues) {
            guides[before].continued = Some(line);
            Some(before)
        } else if let Some(&(_, holder)) = around.last() {
            guides[holder].branches.push(Branch {
                line,
                has_arrow: row.is_dir,
                nesting: row.nesting,
            });
            Some(holder)
        } else {
            None
        };
        for &(_, holder) in &around {
            guides[holder].end = line;
        }
        if let Some(guide) = hangs_from {
            guides[guide].selected |= selected == Some(&row.id);
        }
        if row.is_dir {
            let level = around.len();
            around.push((row.depth, guides.len()));
            guides.push(Guide {
                line,
                end: line,
                level,
                nesting: row.nesting,
                selected: false,
                continued: None,
                branches: Vec::new(),
            });
        }
    }
    guides.retain(|guide| guide.continued.is_some() || !guide.branches.is_empty());
    guides
}

/// Fill the blocks among `guides` behind the rows, which stand `stride`
/// apart from `origin` down: each from its row's indent to the panel's edge.
fn paint_blocks(ui: &egui::Ui, origin: egui::Pos2, stride: f32, indent: Points, guides: &[Guide]) {
    let pen = Pen::new(ui.painter());
    let right = crate::layout::container_width(ui).max;
    // So that blocks that follow each other stand apart.
    let inset = Line::Hairline.width();
    for guide in guides {
        let Nesting::Block(tint) = guide.nesting else {
            continue;
        };
        let left = origin.x + (indent * guide.level as f32).get();
        let top = origin.y + guide.line as f32 * stride + inset;
        let bottom = origin.y + (guide.end + 1) as f32 * stride - inset;
        let block = egui::Rect::from_x_y_ranges(left..=right, top..=bottom);
        pen.rect_filled(block, Points::from(Radius::Sm), to_egui_color(tint));
    }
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
        let Nesting::Guide(hue) = guide.nesting else {
            continue;
        };
        let x = left(guide.level) + arrow / 2.0;
        let top = middle(guide.line) + arrow / 2.0;
        let bottom = match (guide.continued, guide.branches.last()) {
            (Some(line), _) => middle(line) - arrow / 2.0,
            (None, Some(last)) => middle(last.line),
            (None, None) => top,
        };
        if bottom < clip.top() || top > clip.bottom() {
            continue;
        }
        let stroke = |hue: Color| {
            let (width, color) = if guide.selected {
                (Line::Focus, hue.guide_selected())
            } else {
                (Line::Mark, hue.guide())
            };
            pen.stroke(Points::from(width), to_egui_color(color))
        };
        for branch in &guide.branches {
            let y = middle(branch.line);
            if !clip.y_range().contains(y) {
                continue;
            }
            // A row with no arrow leaves its place empty: the branch
            // crosses it to reach the row.
            let row = left(guide.level + 1) + if branch.has_arrow { 0.0 } else { arrow };
            let (Nesting::Guide(hue) | Nesting::Block(hue)) = branch.nesting;
            pen.segment([egui::pos2(x, y), egui::pos2(row, y)], stroke(hue));
        }
        // Over the branches, so that their colours do not cut into it.
        pen.segment([egui::pos2(x, top), egui::pos2(x, bottom)], stroke(hue));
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
    arrows: bool,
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
            let mut dir = NodeBuilder::dir(row.id.clone())
                .flatten(row.hidden)
                .height(level.row_height)
                .drop_allowed(level.allow_drag_and_drop)
                .label_ui(label);
            if !level.arrows {
                dir = dir.closer(|_, _| {});
            }
            let is_open = builder.node(dir);
            if is_open {
                build_level(builder, level, pos, depth + 1);
            } else {
                // A closed dir's subtree is not built; skip past it
                // so the siblings below it still are. A row that goes
                // on from it is closed with it.
                while rows
                    .get(*pos)
                    .is_some_and(|row| row.depth > depth || (row.depth == depth && row.continues))
                {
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
    /// They are only what a search found.
    pub searched: bool,
    /// The selected rows, the one whose form shows first.
    pub selected: &'a [TreeNode],
    pub known: &'a sqyre_domain::KnownVariableNames,
    /// What a run of this macro highlights.
    pub run: &'a HighlightSnapshot,
    /// What the menus may do to the macro; none while there is no macro.
    pub commands: Option<&'a TreeCommands>,
}

/// Show the action tree in a vertical scroll area. `selected` syncs
/// the tree view's selection to the app's, the row whose form shows
/// first; the outcome reports changes.
pub(crate) fn tree_view(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    path: &Path,
    tree: TreeShown<'_>,
) -> TreeOutcome {
    let TreeShown {
        rows,
        searched,
        selected,
        known,
        run,
        commands,
    } = tree;
    let icon_side = Points::from(sqyre_theme::Size::Icon);
    let palette = rest.theme.palette();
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
            Some((row.node, rest.textures.saved_icon(ui.ctx(), bytes)?))
        })
        .collect();
    let mut view = Rows {
        marks: HashMap::new(),
        icon_side,
        palette: *palette,
        text_color: ui.visuals().text_color(),
        success_color: to_egui_color(palette.success),
        known: known.clone(),
        selected: selected.first().copied(),
        menu_pick: std::rc::Rc::new(std::cell::RefCell::new(None)),
        blocked: commands.and_then(|commands| commands.blocked),
        searched,
        on_grip: std::rc::Rc::new(Cell::new(false)),
        mark_clicked: std::rc::Rc::new(Cell::new(false)),
        program_icons,
    };
    let shell_rows: Vec<ShellRow<TreeNode>> = rows
        .iter()
        .map(|row| ShellRow {
            id: row.node,
            depth: row.depth,
            is_dir: row.is_dir,
            selectable: !row.is_root(),
            open: (row.is_root() || searched).then_some(true),
            hidden: row.is_root(),
            continues: row.continues(),
            nesting: Nesting::Guide(action_fill(
                by_node
                    .get(&TreeNode::Action(row.node.owner()))
                    .and_then(|&owner| rows[owner].category),
                palette,
            )),
        })
        .collect();
    let mut state =
        TreeViewState::<TreeNode>::load(ui, ui.make_persistent_id(path)).unwrap_or_default();
    let cue = rest.cx.problem_cue().as_ref().and_then(TreeNode::at);
    // One selected elsewhere, as in a search's rows, is scrolled to.
    let main = selected.first().copied();
    let main = main.filter(|main| !state.selected().contains(main));
    if cue.is_some() || main.is_some() {
        for target in cue.iter().chain(&main) {
            open_over(&mut state, &shell_rows, target);
        }
        state.clone().store(ui, ui.make_persistent_id(path));
    }
    let shown = visible_rows(&shell_rows, &|row| row.is_open(&state));
    view.marks = run_marks(rows, &shown, run);
    let running = run
        .running
        .and_then(|id| shown_holder(rows, &shown, id))
        .map(|index| rows[index].node);
    let theme = rest.theme;
    // Only a drag that began on a grip moves a row.
    let grip_held = ui.make_persistent_id((path, "grip-held"));
    let shell = tree_shell(
        ui,
        path,
        ShellRows {
            rows: &shell_rows,
            selected,
            follow: running.as_ref(),
            widths: Some(&|ui, index| {
                let open = shell_rows[index].is_open(&state);
                view.width(ui, theme, &rows[index], open)
            }),
        },
        ShellConfig {
            allow_drag_and_drop: super::temp::temp_state(ui.ctx(), grip_held),
            multi_select: true,
            space_below: true,
            keep_selection: false,
            arrows: true,
            row_height,
        },
        // These rows take no focus of their own; the tree has it.
        &Cell::new(false),
        |index, tree_focused, ui| {
            if let Some(part) = view.marks.get(&index) {
                paint_mark(ui, *part, view.success_color);
            }
            let open = shell_rows[index].is_open(&state);
            let mut label = view.label_ui(&rows[index], open, tree_focused);
            label(ui, rest);
        },
    );
    if ui.input(|i| i.pointer.any_pressed()) {
        super::temp::set_temp_state(ui.ctx(), grip_held, view.on_grip.get());
    }
    let mut outcome = TreeOutcome {
        selected: if view.mark_clicked.get() {
            Vec::new()
        } else {
            shell.selected
        },
        cleared: !view.mark_clicked.get() && shell.cleared,
        ..Default::default()
    };
    if let Some(cue) = rest.cx.problem_cue() {
        if cue.first_field().is_none() {
            if let Some(target) = TreeNode::at(&cue) {
                if shown.iter().any(|&index| shell_rows[index].id == target) {
                    rest.cx.cue_arrived();
                }
            }
        }
    }
    for action in &shell.actions {
        match action {
            TreeAction::Move(dnd) => {
                if let Some(mv) = map_move(&dnd.source, dnd.target, &dnd.position, rows, &by_node) {
                    outcome.moved = Some(mv);
                }
            }
            TreeAction::Drag(dnd) => {
                if map_move(&dnd.source, dnd.target, &dnd.position, rows, &by_node).is_none() {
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
    if let Some((commands, space)) = commands.zip(shell.space) {
        let id = ui.make_persistent_id((path, "space-menu"));
        // Sensed as a row's own is, so a left click stays the tree's.
        let sense = ui.interact(space, id.with("sense"), egui::Sense::hover());
        let secondary = menu_asked(ui, &sense, id, true);
        let (open_now, anchor) = super::list::row_menu_open(ui, space, secondary, false);
        let lines = space_menu_lines(commands, selected);
        let picked = super::list::menu_pick(ui, rest.theme, id, anchor, open_now, lines);
        outcome.menu = outcome.menu.or(picked);
    }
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
    outcome.nudge = move_down.filter(|_| !searched && !selected.is_empty());
    outcome
}

/// Open every closed dir that hides `target`.
fn open_over<Id: Clone + Eq + std::hash::Hash + std::fmt::Debug>(
    state: &mut TreeViewState<Id>,
    rows: &[ShellRow<Id>],
    target: &Id,
) {
    let Some(index) = rows.iter().position(|row| &row.id == target) else {
        return;
    };
    let mut under = &rows[index];
    for row in rows[..index].iter().rev() {
        // One that goes on from a dir at its level is closed with it.
        let hides = if under.continues {
            row.depth == under.depth
        } else {
            row.depth < under.depth
        };
        if hides && row.is_dir {
            state.set_openness(row.id.clone(), true);
            under = row;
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

/// The move a drop asks for; none when nothing would move, or when it
/// would put an action beside or inside itself.
fn map_move(
    source: &[TreeNode],
    target: TreeNode,
    position: &DirPosition<TreeNode>,
    rows: &[TreeRow],
    by_node: &HashMap<TreeNode, usize>,
) -> Option<TreeMove> {
    // An Else moves only with its action, which holds it.
    let sources: Vec<EntityId<kind::Action>> =
        source.iter().filter_map(|node| node.action()).collect();
    if sources.is_empty() {
        return None;
    }
    let (to, slot) = match *position {
        DirPosition::First => (target.list(), InsertSlot::First),
        DirPosition::Last => (target.list(), InsertSlot::Last),
        DirPosition::Before(sibling) => match sibling {
            TreeNode::Action(id) => (
                containing_list(sibling, rows, by_node)?,
                InsertSlot::Before(id),
            ),
            // Before the Else folder row is the end of the owner's children.
            TreeNode::Else(owner) => (TreeNodeRef::Action(owner), InsertSlot::Last),
        },
        // After an action's Else, which stands level with it, is after
        // the action.
        DirPosition::After(sibling) => (
            containing_list(TreeNode::Action(sibling.owner()), rows, by_node)?,
            InsertSlot::After(sibling.owner()),
        ),
    };
    if let InsertSlot::Before(id) | InsertSlot::After(id) = slot {
        if sources.contains(&id) {
            return None;
        }
    }
    let mut holders = std::iter::successors(Some(to.owner()), |&holder| {
        let around = containing_list(TreeNode::Action(holder), rows, by_node)?.owner();
        // The root is in no other action's list.
        (around != holder).then_some(around)
    });
    if holders.any(|holder| sources.contains(&holder)) {
        return None;
    }
    Some(TreeMove { sources, to, slot })
}

/// A row with nothing to say, for tests.
#[cfg(test)]
pub(crate) fn tree_row(
    node: TreeNode,
    containing_list: TreeNodeRef,
    depth: usize,
    is_dir: bool,
) -> TreeRow {
    TreeRow {
        node,
        label: String::new(),
        count: None,
        icon: ActionIconSpec::Glyph(""),
        category: None,
        containing_list,
        depth,
        disabled: false,
        is_dir,
        problem: None,
        closed_problem: None,
        has_else: false,
        else_visible: false,
        pills: Vec::new(),
        tip: None,
        places: Vec::new(),
        targets_tip: Vec::new().into(),
        program_icon: None,
    }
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

    #[test]
    fn a_node_is_found_at_its_path_and_below_it() {
        let id = EntityId::new();
        for node in [TreeNode::Action(id), TreeNode::Else(id)] {
            assert_eq!(TreeNode::at(&node.path()), Some(node));
            let below = node.path().child(Segment::Field("move-up"));
            assert_eq!(TreeNode::at(&below), Some(node));
        }
        assert_eq!(TreeNode::at(&Path::root()), None);
    }

    fn shell_row(
        id: &'static str,
        depth: usize,
        open: Option<bool>,
        hue: Color,
    ) -> ShellRow<&'static str> {
        ShellRow {
            id,
            depth,
            is_dir: open.is_some(),
            selectable: true,
            open,
            hidden: id == "root",
            continues: id == "else",
            nesting: Nesting::Guide(hue),
        }
    }

    /// `nested`, its search with an Else that holds a click.
    fn nested_with_else(search_open: bool) -> Vec<ShellRow<&'static str>> {
        let mut rows = nested(search_open);
        let hue = Theme::brand().palette().action_pastels.detection;
        let added = [
            shell_row("else", 2, Some(true), hue),
            shell_row("click", 3, None, hue),
        ];
        rows.splice(5..5, added);
        rows
    }

    #[test]
    fn an_actions_guide_runs_on_to_its_else() {
        let rows = nested_with_else(true);
        let guides = guides_of(&rows, "else");
        let lines: Vec<_> = guides
            .iter()
            .map(|guide| (guide.line, guide.level, guide.continued, guide.selected))
            .collect();
        assert_eq!(
            lines,
            [
                (0, 0, None, false),
                (1, 1, Some(4), true),
                (4, 1, None, false),
            ]
        );
        assert_eq!(
            guides[0].branches,
            [branch(&rows, 1), branch(&rows, 6)],
            "not the Else"
        );
        assert_eq!(guides[1].branches, [branch(&rows, 2), branch(&rows, 3)]);
        assert_eq!(guides[2].branches, [branch(&rows, 5)]);
    }

    #[test]
    fn closing_an_action_hides_its_else() {
        let rows = nested_with_else(false);
        let shown = visible_rows(&rows, &|row| row.open.unwrap_or(true));
        let ids: Vec<_> = shown.iter().map(|&index| rows[index].id).collect();
        assert_eq!(ids, ["loop", "search", "set"]);
    }

    /// A drop beside an Else goes where its marker shows, and never puts
    /// an action beside or inside itself.
    #[test]
    fn a_drop_after_an_else_goes_after_its_action() {
        let [root, find, inside, last] = std::array::from_fn(|_| EntityId::new());
        let list = TreeNodeRef::Action(root);
        let in_else = TreeNodeRef::ElseFolder { parent_id: find };
        let rows = [
            tree_row(TreeNode::Action(root), list, 0, true),
            tree_row(TreeNode::Action(find), list, 1, true),
            tree_row(TreeNode::Else(find), TreeNodeRef::Action(find), 1, true),
            tree_row(TreeNode::Action(inside), in_else, 2, false),
            tree_row(TreeNode::Action(last), list, 1, false),
        ];
        let by_node = rows.iter().enumerate().map(|(i, row)| (row.node, i));
        let by_node = by_node.collect();
        let drop = |source, target, position| {
            let to = map_move(
                &[TreeNode::Action(source)],
                target,
                &position,
                &rows,
                &by_node,
            );
            to.map(|to| (to.to, to.slot))
        };
        let (top, own_else) = (TreeNode::Action(root), TreeNode::Else(find));
        let (before, after) = (DirPosition::Before(own_else), DirPosition::After(own_else));
        assert_eq!(
            drop(last, top, before),
            Some((TreeNodeRef::Action(find), InsertSlot::Last))
        );
        assert_eq!(
            drop(last, top, after),
            Some((list, InsertSlot::After(find)))
        );
        assert_eq!(
            drop(last, own_else, DirPosition::First),
            Some((in_else, InsertSlot::First))
        );
        for (target, position) in [
            (top, before),
            (top, after),
            (own_else, DirPosition::Last),
            (own_else, DirPosition::After(TreeNode::Action(inside))),
        ] {
            assert_eq!(drop(find, target, position), None);
        }
    }

    /// A hidden root holding: loop (search (move, wait), set).
    fn nested(search_open: bool) -> Vec<ShellRow<&'static str>> {
        let row = shell_row;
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

    /// The branch to the row on `line`, in that row's own colour. All of
    /// `rows` but the hidden root are shown.
    fn branch(rows: &[ShellRow<&'static str>], line: usize) -> Branch {
        let row = &rows[line + 1];
        Branch {
            line,
            has_arrow: row.is_dir,
            nesting: row.nesting,
        }
    }

    #[test]
    fn a_branch_is_in_the_colour_of_the_row_it_reaches() {
        let pastels = Theme::brand().palette().action_pastels;
        let guides = guides_of(&nested(true), "set");
        assert_eq!(guides[0].nesting, Nesting::Guide(pastels.control_flow));
        let hues: Vec<_> = guides[0].branches.iter().map(|to| to.nesting).collect();
        assert_eq!(
            hues,
            [
                Nesting::Guide(pastels.detection),
                Nesting::Guide(pastels.control_flow),
            ]
        );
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
                    end: 4,
                    nesting: rows[1].nesting,
                    selected: false,
                    continued: None,
                    branches: vec![branch(&rows, 1), branch(&rows, 4)],
                },
                Guide {
                    line: 1,
                    level: 1,
                    end: 3,
                    nesting: rows[2].nesting,
                    selected: true,
                    continued: None,
                    branches: vec![branch(&rows, 2), branch(&rows, 3)],
                },
            ]
        );
    }

    #[test]
    fn a_closed_row_has_no_guide() {
        let rows = nested(false);
        let guides = guides_of(&rows, "set");
        assert_eq!(guides.len(), 1);
        let [search, set] = guides[0].branches.as_slice() else {
            panic!("the loop branches to the search and the set");
        };
        assert_eq!((search.line, search.has_arrow), (1, true));
        assert_eq!((set.line, set.has_arrow), (2, false));
        assert!(guides[0].selected);
    }

    #[test]
    fn a_run_marks_the_running_row_or_the_closed_one_that_hides_it() {
        let ids: Vec<EntityId<kind::Action>> = (0..4).map(|_| EntityId::new()).collect();
        let list = TreeNodeRef::Action(ids[0]);
        let row = |id, depth, is_dir| tree_row(TreeNode::Action(id), list, depth, is_dir);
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
