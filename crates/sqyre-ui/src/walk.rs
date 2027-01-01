//! The form walk (I15, I21): a saved type's `Visit` table rendered
//! field by field, one exhaustive match over the kind-carrying
//! [`FieldMut`]. Ignored fields are hidden (checked against the
//! type's own `Unused` rule before any() editing); advanced fields
//! gather in one Advanced block, whose title counts those that differ
//! from a new value's; every edit emits `Edited`.

use std::collections::HashSet;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::LazyLock;

use sqyre_domain::{
    kind, Action, Bounded, CellSelection, ColorSource, CoordRef, Count, EntityKind, FieldKind,
    FieldMut, FieldRef, FieldSpec, ItemRef, Key, KeyedRows, MonitorSlot, NameKey, NumberMut,
    NumberRef, ProgramEntityKind, Rgb, RowList, ScalarValue, TagFilter, TagName, Visit,
};
use sqyre_ports::Monitor;
use sqyre_theme::Size;

use crate::intent::Intent;
use crate::path::Segment;
use crate::problem::ProblemMark;
use crate::view::{RefOption, ShowCx};
use crate::widgets;
use crate::widgets::coord::{area_preview, AreaCanvas, AreaGeometry};
use crate::widgets::icon::{glyph, ActionIconSpec};

impl ShowCx<'_> {
    /// Render a saved value's fields as a form, editing it in place.
    pub fn form(&mut self, value: &mut dyn Visit) {
        show_form_dyn(self, value);
    }

    /// Render only the non-advanced fields (the Settings page's
    /// basic panel; advanced fields gather on the right).
    pub fn form_basic(&mut self, value: &mut dyn Visit) {
        let ignored = ignored_keys(value);
        in_name_column(self, value, FormPart::Basic, |cx, value| {
            show_form_filtered(cx, value, &ignored, false);
        });
    }

    /// Render only the advanced fields (the Settings page's right
    /// panel), without the collapsing wrapper `form` gives them.
    pub fn form_advanced(&mut self, value: &mut dyn Visit) {
        let ignored = ignored_keys(value);
        in_name_column(self, value, FormPart::Advanced, |cx, value| {
            show_form_filtered(cx, value, &ignored, true);
        });
    }

    /// A field's bordered pair (`layout.md`), for a field no form
    /// walks: the icon of the field named `label`, the separator,
    /// then `edit`. `help` joins the name on the field's tooltip.
    pub fn field_pair<R>(
        &mut self,
        label: &str,
        help: &str,
        edit: impl FnOnce(&mut ShowCx<'_>) -> R,
    ) -> R {
        let names = self.names;
        let ui = self.ui();
        let names = names.beside(lone_pair(ui));
        self.sharing(names, |cx| form_pair(cx, label, help, None, edit))
    }

    /// The cells of the search area `value` names, as the popup of a form's
    /// field has them; nothing for one that is not known. Returns whether they
    /// changed.
    pub fn cells_field(&mut self, value: &mut CoordRef<kind::SearchArea>) -> bool {
        let Some(geometry) = self.area_geometry(value) else {
            return false;
        };
        cells_edit(self, value, &geometry)
    }

    /// The picker of a question's one answer, `current`, under the
    /// question's own text: the wire text picked this frame.
    pub fn answer_choice(
        &mut self,
        label: &str,
        current: &str,
        options: &[RefOption],
    ) -> Option<String> {
        let chosen = options.iter().find(|option| option.wire == current);
        let shown = chosen.map_or(current, |option| &option.label);
        let (ui, mut rest) = self.split();
        let width = ui.available_width();
        widgets::picker(ui, &mut rest, label, shown, options, None, width)
    }

    /// The picker of a question answered with several items, then those of
    /// `value` as icons, in the `groups` the app made of them. Returns
    /// whether they changed.
    pub fn items_choice(
        &mut self,
        label: &str,
        options: &[RefOption],
        groups: &[crate::TargetGroup],
        value: &mut Vec<ItemRef>,
    ) -> bool {
        // Its answers are items.
        let offers = widgets::Several {
            items: options,
            variables: &[],
        };
        let picked = item_picker(self, (label, true), offers, None, value);
        picked | held_items(self, groups, value)
    }

    /// A key choice by name (the walk's Key picker), shown inside a
    /// [`Self::field_pair`]: the chosen key's wire name, when one was
    /// picked this frame. It leaves room for `buttons` icon buttons after
    /// it.
    pub fn key_choice(&mut self, label: &str, current: &str, buttons: usize) -> Option<String> {
        let (ui, mut rest) = self.split();
        let reserve = widgets::bare_icon_width(ui) * buttons as f32;
        widgets::picker_frameless(ui, &mut rest, label, current, key_options(), None, reserve)
    }

    /// A field's pair choosing among `options`, showing `current`: the
    /// chosen one's wire text, when one was picked this frame.
    pub fn choice(
        &mut self,
        label: &str,
        current: &str,
        options: &[crate::RefOption],
    ) -> Option<String> {
        self.choice_or(label, current, options, None)
    }

    /// [`Self::choice`] with a button beside its search.
    fn choice_or(
        &mut self,
        label: &str,
        current: &str,
        options: &[crate::RefOption],
        add: Option<widgets::AddOption<'_>>,
    ) -> Option<String> {
        self.field_pair(label, "", |cx| {
            let (ui, mut rest) = cx.split();
            widgets::picker_frameless(ui, &mut rest, label, current, options, add, 0.0)
        })
    }

    /// [`Self::choice`] among the references of `kind` (the pickers'
    /// options `FrameCx` derived), whose `+` makes one
    /// where a picker can (`lists.md`).
    pub fn ref_choice(
        &mut self,
        label: &str,
        current: &str,
        kind: sqyre_domain::EntityKind,
    ) -> Option<String> {
        let options = self.ref_options(kind);
        let add = make_option(self, kind, None);
        let made = add.as_ref().and_then(|_| take_made(self));
        self.choice_or(label, current, &options, add).or(made)
    }

    /// Render only `section` of a saved value's form (a button's
    /// popup holds one section, `shell.md`), its fields by icon alone.
    pub fn form_section(&mut self, value: &mut dyn Visit, section: &str) {
        let ignored = ignored_keys(value);
        // Only as wide as its fields.
        let ui = self.ui();
        widgets::keep_width(ui, FieldNames::IconOnly.value_width(ui));
        self.sharing(FieldNames::IconOnly, |cx| {
            show_section(cx, value, &ignored, section, false);
        });
    }

    /// The column that `part` of `value`'s form and the fields named
    /// `beside`, shown around it, share for their names ([`Self::sharing`]).
    pub fn shared_names(
        &mut self,
        beside: &[&str],
        value: &dyn Visit,
        part: FormPart,
    ) -> FieldNames {
        let ui = self.ui();
        let pair = lone_pair(ui);
        let beside = beside.iter().map(|name| (*name, pair));
        names_with(ui, beside, Some((value, part)))
    }

    /// The column that fields named `names` share, in a form written out
    /// by hand.
    pub fn shared_names_of(&mut self, names: &[&str]) -> FieldNames {
        let ui = self.ui();
        let pair = lone_pair(ui);
        names_with(ui, names.iter().map(|name| (*name, pair)), None)
    }

    /// Run `f` with its fields' names in the column `names`.
    pub fn sharing<R>(&mut self, names: FieldNames, f: impl FnOnce(&mut ShowCx<'_>) -> R) -> R {
        let path = self.path().clone();
        let (ui, mut rest) = self.split();
        rest.names = names;
        f(&mut rest.at(ui, path))
    }

    /// Render one macro action: its flags, then its kind's fields.
    pub fn action_form(&mut self, action: &mut Action) {
        show_action_form(self, action);
    }
}

/// How the fields of a form show their names (`layout.md`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FieldNames {
    /// Each beside its icon, with every value between these two edges.
    Column(egui::Rangef),
    /// Beside its icon, in a column of its own: no form holds the field.
    Own,
    /// On a line above the value, which does not fit beside it and ends at
    /// this x.
    Above(f32),
    /// On the icon's tooltip alone.
    IconOnly,
}

impl FieldNames {
    /// How a field of the form shows its name, when its pair is `pair`
    /// wide, its icon outside it: above where that does not fit beside the
    /// column. The form's other names stay in theirs.
    fn beside(self, pair: f32) -> Self {
        let slack = sqyre_theme::Line::Hairline.width();
        match self {
            Self::Column(values) if values.span() + slack < pair => Self::Above(values.max),
            names => names,
        }
    }

    /// How wide the value of every field is that has the room: its icon
    /// stands outside its pair where the form shows names.
    fn value_width(self, ui: &egui::Ui) -> f32 {
        let pair = widgets::pair_cap(ui, 1);
        match self {
            Self::IconOnly => pair,
            Self::Column(_) | Self::Own | Self::Above(_) => beside_name(ui, pair),
        }
    }

    /// Where a value starts that ends at the right of `room`: on a whole
    /// pixel, as text does.
    fn value_left(self, ui: &egui::Ui, room: egui::Rangef) -> f32 {
        use egui::emath::GuiRounding as _;
        let left = room.max - self.value_width(ui);
        left.round_to_pixels(ui.pixels_per_point()).max(room.min)
    }

    /// Where the value of a field shown next in `ui` ends.
    fn right(self, ui: &egui::Ui) -> f32 {
        let room = ui.available_rect_before_wrap().right();
        match self {
            Self::Column(egui::Rangef { max: right, .. }) | Self::Above(right) => right.min(room),
            Self::Own | Self::IconOnly => room,
        }
    }
}

/// Which of a form's fields are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormPart {
    Whole,
    Basic,
    Advanced,
}

/// The column of a form's names being measured. It holds the names under a
/// closed Advanced too, so opening that moves nothing.
struct NameColumn {
    /// How narrow each field's pair gets.
    pairs: Vec<f32>,
    /// How far right the names measured so far reach.
    reach: f32,
    /// How far right they reach at least, broken between words.
    least: f32,
    /// Where the values end: at the form's right edge.
    right: f32,
}

impl NameColumn {
    fn new(ui: &egui::Ui) -> Self {
        let room = ui.available_rect_before_wrap();
        Self {
            pairs: Vec::new(),
            reach: room.left(),
            least: room.left(),
            right: room.right(),
        }
    }

    /// Hold `name`, whose field stands in `room`. Its pair is at least
    /// `pair` wide, if one stands beside the name.
    fn add(&mut self, ui: &egui::Ui, name: &str, pair: Option<f32>, room: egui::Rect) {
        let gap = ui.spacing().item_spacing.x;
        let reach = |name: f32| room.left() + Size::Icon.points() + gap + name + gap;
        let body = egui::TextStyle::Body;
        let whole = widgets::names::widest(ui, body.clone(), [name]);
        let word = widgets::names::widest(ui, body, name.split_whitespace());
        self.reach = self.reach.max(reach(whole));
        self.least = self.least.max(reach(word));
        self.right = self.right.min(room.right());
        self.pairs.extend(pair);
    }

    /// Hold the names `part` of `value`'s form shows in this column, the
    /// form standing in `room`.
    fn add_form(
        &mut self,
        ui: &egui::Ui,
        value: &dyn Visit,
        ignored: &HashSet<&'static str>,
        part: FormPart,
        room: egui::Rect,
    ) {
        value.visit(&mut |spec, field| {
            let shown = match part {
                FormPart::Whole => is_shown(spec, ignored, spec.advanced),
                FormPart::Basic => is_shown(spec, ignored, false),
                FormPart::Advanced => is_shown(spec, ignored, true),
            };
            if !shown {
                return;
            }
            let mut room = room;
            if spec.advanced && part == FormPart::Whole {
                room.min.x += ui.spacing().indent;
            }
            let inner = match &field {
                FieldRef::Nested(inner) => {
                    // Its name is the heading above its fields.
                    self.add_form(ui, *inner, &ignored_keys(*inner), FormPart::Whole, room);
                    return;
                }
                FieldRef::Toggle(inner) => *inner,
                // These stand under their name, which has the column's room.
                FieldRef::Rows(_) | FieldRef::Keyed(_) | FieldRef::Action(_) => {
                    self.add(ui, spec.label, None, room);
                    return;
                }
                _ => None,
            };
            let pair = least_pair(ui, spec, &field, None);
            self.add(ui, spec.label, Some(beside_name(ui, pair)), room);
            if let Some(inner) = inner {
                self.add_form(ui, inner, &ignored_keys(inner), FormPart::Whole, room);
            }
        });
    }

    /// The names break between words where that keeps a pair beside them.
    /// One too wide even then stands under its own name
    /// ([`FieldNames::beside`]) and moves no other.
    fn names(&self) -> FieldNames {
        // Where the values start at most, for each pair to fit.
        let most = self.pairs.iter().map(|pair| self.right - pair);
        let fitting = most.filter(|most| *most >= self.least);
        let left = fitting.fold(self.reach, f32::min);
        FieldNames::Column(egui::Rangef::new(left, self.right))
    }
}

/// How `form`, a value and the part of its form shown, shows its names in
/// one column with the fields `beside` it, each a name and how narrow its
/// pair gets.
fn names_with<'a>(
    ui: &egui::Ui,
    beside: impl Iterator<Item = (&'a str, f32)>,
    form: Option<(&dyn Visit, FormPart)>,
) -> FieldNames {
    let mut column = NameColumn::new(ui);
    let room = ui.available_rect_before_wrap();
    for (name, pair) in beside {
        column.add(ui, name, Some(pair), room);
    }
    if let Some((value, part)) = form {
        column.add_form(ui, value, &ignored_keys(value), part, room);
    }
    column.names()
}

/// How wide a pair `width` wide is with its icon outside it, beside the
/// field's name.
fn beside_name(ui: &egui::Ui, width: f32) -> f32 {
    width - widgets::pair_lead_width(ui)
}

/// How narrow the pair of a field outside any form gets, its icon outside
/// it: a text box or a choice, with one button at most.
fn lone_pair(ui: &egui::Ui) -> f32 {
    beside_name(ui, widgets::pair_width(ui, Size::EditorMin.points(), 1))
}

/// Run `f` with `part` of `value`'s form's names in one column: the one
/// around it when it stands in one.
fn in_name_column(
    cx: &mut ShowCx<'_>,
    value: &mut dyn Visit,
    part: FormPart,
    f: impl FnOnce(&mut ShowCx<'_>, &mut dyn Visit),
) {
    let names = match cx.names {
        FieldNames::Own => cx.shared_names(&[], value, part),
        names => names,
    };
    cx.sharing(names, |cx| f(cx, value));
}

/// Run `f` on a descendant context scoped by `segment` in egui's id
/// stack, so widget state keys by path.
fn scoped<T>(cx: &mut ShowCx<'_>, segment: Segment, f: impl FnOnce(&mut ShowCx<'_>) -> T) -> T {
    let path = cx.child_path(segment);
    let (ui, mut rest) = cx.split();
    ui.push_id(path.clone(), |ui| f(&mut rest.at(ui, path)))
        .inner
}

fn ignored_keys(value: &dyn Visit) -> HashSet<&'static str> {
    let mut ignored = HashSet::new();
    value.visit(&mut |spec, _| {
        if value.ignores(spec) {
            ignored.insert(spec.key);
        }
    });
    ignored
}

/// Whether a form shows `spec`'s field on its basic or `advanced`
/// side. A list of actions is the action tree's (`action-tree.md`).
fn is_shown(spec: &FieldSpec, ignored: &HashSet<&'static str>, advanced: bool) -> bool {
    spec.advanced == advanced
        && !ignored.contains(spec.key)
        && !matches!(spec.kind, FieldKind::Actions)
}

fn show_form_dyn(cx: &mut ShowCx<'_>, value: &mut dyn Visit) {
    let ignored = ignored_keys(value);
    in_name_column(cx, value, FormPart::Whole, |cx, value| {
        show_form_without(cx, value, &ignored);
    });
}

/// The title of the group a form's advanced fields are in.
pub(crate) const ADVANCED: &str = "Advanced";

/// A form that leaves out the fields whose keys are `ignored`.
fn show_form_without(cx: &mut ShowCx<'_>, value: &mut dyn Visit, ignored: &HashSet<&'static str>) {
    show_form_filtered(cx, value, ignored, false);
    let new = cx.split().1.cx.new_values();
    let mut has_advanced = false;
    let mut changed = 0;
    value.visit(&mut |spec, _| {
        if is_shown(spec, ignored, true) {
            has_advanced = true;
            changed += usize::from(value.changed(spec, new));
        }
    });
    if has_advanced {
        let title = match changed {
            0 => ADVANCED.to_owned(),
            changed => format!("{ADVANCED} ({changed} changed)"),
        };
        let path = cx.path().clone();
        let mut open_for_cue = false;
        {
            let cue = cx.split().1.cx;
            value.visit(&mut |spec, _| {
                if is_shown(spec, ignored, true)
                    && cue.cue_matches(&path.child(Segment::Field(spec.key)))
                {
                    open_for_cue = true;
                }
            });
        }
        let (ui, mut rest) = cx.split();
        // Its id is not its title, which an edit inside it changes.
        let header = egui::CollapsingHeader::new(title)
            .id_salt(ADVANCED)
            .open(open_for_cue.then_some(true))
            .show(ui, |ui| {
                show_form_filtered(&mut rest.at(ui, path), value, ignored, true);
            })
            .header_response;
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            header.id,
            false,
        );
        if widgets::list::header_keys_toggle(ui, &header, state.is_open()) {
            state.toggle(ui);
            state.store(ui.ctx());
        }
    }
}

/// One side of the basic/advanced split: its fields, each section
/// (`layout.md`) under its title, in the order the
/// sections first appear.
fn show_form_filtered(
    cx: &mut ShowCx<'_>,
    value: &mut dyn Visit,
    ignored: &HashSet<&'static str>,
    advanced: bool,
) {
    let mut sections: Vec<&'static str> = Vec::new();
    value.visit(&mut |spec, _| {
        if is_shown(spec, ignored, advanced) && !sections.contains(&spec.section) {
            sections.push(spec.section);
        }
    });
    for section in sections {
        show_section(cx, value, ignored, section, advanced);
    }
}

/// The longest text a monitor's field shows (see [`monitor_edit`]).
const WIDEST_MONITOR: &str = "Monitor 10 (not connected)";

/// How narrow the pair of `field` gets (`layout.md`): the widest value
/// its kind can hold, its buttons and the problem mark it has.
#[deny(clippy::wildcard_enum_match_arm)]
fn least_pair(
    ui: &egui::Ui,
    spec: &FieldSpec,
    field: &FieldRef<'_>,
    problem: Option<&ProblemMark>,
) -> f32 {
    use widgets::{choice_width, number_width, pair_width};

    let mark = widgets::problem_mark::problem_mark_width(ui, problem);
    let text = Size::EditorMin.points();
    let toggle = widgets::toggle_width(ui);
    // An optional number's checkbox, and the gap after it.
    let set_toggle = toggle + ui.spacing().item_spacing.x;
    let number = |value: &NumberRef, range| {
        let number = number_width(ui, spec, value.get(), range);
        let before = match value {
            NumberRef::Int(_)
            | NumberRef::Float(_)
            | NumberRef::Byte(_)
            | NumberRef::Positive(_) => 0.0,
            NumberRef::OptionalPositive(_) | NumberRef::OptionalFloat(_) => set_toggle,
        };
        pair_width(ui, before + number, 0) + mark
    };
    // Text gives way to the mark, and scrolls.
    let row = |buttons| pair_width(ui, text, buttons);
    match field {
        // No check is about a yes or no.
        FieldRef::Bool(_) => pair_width(ui, toggle, 0),
        FieldRef::OptionalBool(_) => pair_width(ui, toggle, 1),
        FieldRef::Number(value) => number(value, None),
        FieldRef::Bounded(value, range) => number(value, Some(range)),
        FieldRef::Positive(value) => number(&NumberRef::Positive(*value), None),
        FieldRef::OptionalPositive(value) => number(&NumberRef::OptionalPositive(*value), None),
        FieldRef::NumberExpr(_) => pair_width(ui, text, 1),
        FieldRef::Count(_) => pair_width(ui, text, 0),
        FieldRef::FixedColor(_) => pair_width(ui, set_toggle + text, 1),
        FieldRef::Color(_) | FieldRef::HexColor(_) => pair_width(ui, text, 1),
        FieldRef::Key(_) | FieldRef::OptionalKey(_) => {
            let names = Key::ALL.iter().map(|key| key.as_str());
            pair_width(ui, choice_width(ui, names), 0) + mark
        }
        FieldRef::Monitor(_) => {
            let widest = choice_width(ui, [WIDEST_MONITOR].into_iter());
            pair_width(ui, widest, 0) + mark
        }
        FieldRef::Enum(value) => {
            let labels = value.choices().iter().map(|choice| choice.label);
            pair_width(ui, choice_width(ui, labels), 0) + mark
        }
        FieldRef::Point(_) | FieldRef::Area(_) | FieldRef::Ref(..) => row(1),
        FieldRef::OneOf(value) => {
            let (spec, field) = value.chosen();
            least_pair(ui, spec, &field, problem)
        }
        FieldRef::Toggle(_) => pair_width(ui, toggle, 0),
        FieldRef::Text(_)
        | FieldRef::Name(_)
        | FieldRef::Output(..)
        | FieldRef::Value(_)
        | FieldRef::ItemRefs(_)
        | FieldRef::Keys(_)
        | FieldRef::Tags(_)
        | FieldRef::TagFilters(_)
        | FieldRef::Rows(_)
        | FieldRef::Keyed(_)
        | FieldRef::Nested(_)
        | FieldRef::Action(_)
        | FieldRef::Actions(_) => row(0),
    }
}

/// A field about to be shown in a form.
struct Shown {
    key: &'static str,
    names: FieldNames,
    problem: Option<ProblemMark>,
}

/// One section's fields under its title, or untitled when they
/// are in none, each on a line of its own.
fn show_section(
    cx: &mut ShowCx<'_>,
    value: &mut dyn Visit,
    ignored: &HashSet<&'static str>,
    section: &str,
    advanced: bool,
) {
    let mut fields = |cx: &mut ShowCx<'_>| {
        let mut shown: Vec<Shown> = Vec::new();
        value.visit(&mut |spec, field| {
            if spec.section == section && is_shown(spec, ignored, advanced) {
                shown.push(measured(cx, spec, &field));
            }
        });
        for shown in shown {
            show_field(cx, value, shown);
        }
    };
    if !section.is_empty() {
        cx.section_heading(section, None, "", |_| {});
    }
    fields(cx);
}

/// `field` as [`show_section`] is about to show it.
fn measured(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, field: &FieldRef<'_>) -> Shown {
    let problem = cx.field_problem(&cx.child_path(Segment::Field(spec.key)));
    let mut names = cx.names;
    // A nested group's name is its heading; its fields decide for
    // themselves.
    if !matches!(field, FieldRef::Nested(_)) {
        let ui = cx.ui();
        let pair = least_pair(ui, spec, field, problem.as_ref());
        names = names.beside(beside_name(ui, pair));
    }
    Shown {
        key: spec.key,
        names,
        problem,
    }
}

/// The one field of `value` that `shown` is.
fn show_field(cx: &mut ShowCx<'_>, value: &mut dyn Visit, shown: Shown) {
    let mut problem = shown.problem;
    cx.sharing(shown.names, |cx| {
        value.visit_mut(&mut |spec, field| {
            if spec.key == shown.key {
                edit_field(cx, spec, field, problem.take());
            }
        });
    });
}

/// One action's form: its name when the kind has one, Disabled, the
/// Else toggle when the kind has an Else branch, then the kind's other
/// fields.
fn show_action_form(cx: &mut ShowCx<'_>, action: &mut Action) {
    let mut shown_or_ignored = ignored_keys(&action.kind);
    // Enabling the branch reads "Add else" while it is
    // hidden (`action-tree.md`).
    let mut on = action.else_folder_visible();
    let else_label = if on { "Else" } else { "Add else" };
    let ui = cx.ui();
    let flag = widgets::pair_width(ui, widgets::toggle_width(ui), 0);
    let flag = beside_name(ui, flag);
    let beside = [Some(DISABLED), action.has_else().then_some(else_label)];
    let beside = beside.into_iter().flatten().map(|name| (name, flag));
    let names = names_with(ui, beside, Some((&action.kind, FormPart::Whole)));
    cx.sharing(names, |cx| {
        action.kind.visit_mut(&mut |spec, field| {
            if spec.is_name() && shown_or_ignored.insert(spec.key) {
                let problem = cx.field_problem(&cx.child_path(Segment::Field(spec.key)));
                let ui = cx.ui();
                let names = names.beside(lone_pair(ui));
                cx.sharing(names, |cx| edit_field(cx, spec, field, problem));
            }
        });
        flag_edit(cx, "disabled", DISABLED, &mut action.flags.disabled);
        if action.has_else() && flag_edit(cx, "elseenabled", else_label, &mut on) {
            if on {
                action.enable_else_folder();
            } else {
                action.disable_else_folder();
            }
        }
        show_form_without(cx, &mut action.kind, &shown_or_ignored);
    });
}

/// The flag every action has.
const DISABLED: &str = "Disabled";

/// One flag as a checkbox in a field's pair. Emits
/// `Edited` at the flag, as [`edit_field`] does at a field, and
/// returns whether it was toggled.
pub(crate) fn flag_edit(
    cx: &mut ShowCx<'_>,
    key: &'static str,
    label: &str,
    on: &mut bool,
) -> bool {
    let toggled = scoped(cx, Segment::Field(key), |cx| {
        form_pair(cx, label, "", None, |row| {
            let response = widgets::checkbox_response(row.ui(), "", on, label);
            row.field_control(&response);
            response.changed()
        })
    });
    if toggled {
        cx.intent(Intent::Edited(cx.child_path(Segment::Field(key))));
    }
    toggled
}

/// The one tooltip of a field's icon, name and value (`layout.md`): the
/// field's name, and its help where it has any.
fn field_tip(label: &str, help: &str) -> Rc<str> {
    if help.is_empty() {
        label.into()
    } else {
        format!("{label}\n\n{help}").into()
    }
}

/// A field's icon, and its name where the form shows names, then
/// `contents`: more than one pair, or a pair with more after it. The
/// problem mark stands beside the icon. It is one row of the form.
fn led<R>(
    cx: &mut ShowCx<'_>,
    label: &str,
    help: &str,
    problem: Option<&ProblemMark>,
    contents: impl FnOnce(&mut ShowCx<'_>) -> R,
) -> R {
    cx.row(|cx| led_line(cx, label, help, problem, contents))
}

/// What [`led`] shows, on its row.
fn led_line<R>(
    cx: &mut ShowCx<'_>,
    label: &str,
    help: &str,
    problem: Option<&ProblemMark>,
    contents: impl FnOnce(&mut ShowCx<'_>) -> R,
) -> R {
    let path = cx.path().clone();
    let (ui, mut rest) = cx.split();
    if rest.names == FieldNames::Own {
        let pair = lone_pair(ui);
        rest.names = names_with(ui, std::iter::once((label, pair)), None).beside(pair);
    }
    let theme = rest.theme;
    let gap = ui.spacing().item_spacing.x;
    let lead = Size::Icon.points() + gap + widgets::problem_mark::problem_mark_width(ui, problem);
    let above = matches!(rest.names, FieldNames::Above(_));
    let name = match rest.names {
        FieldNames::Column(values) => {
            let left = ui.available_rect_before_wrap().left() + lead;
            Some((values.min - gap - left).max(0.0))
        }
        FieldNames::Above(_) => {
            let name = widgets::names::widest(ui, egui::TextStyle::Body, [label]);
            let room = (ui.available_width() - lead).max(0.0);
            Some(name.min(room))
        }
        FieldNames::Own | FieldNames::IconOnly => None,
    };
    let name = name.map(|width| widgets::names::NameCell::new(ui, label, width));
    let line = widgets::pair_height(ui);
    let height = name.as_ref().map_or(line, widgets::names::NameCell::height);
    rest.tip = Some(field_tip(label, help));
    // The lead and the contents show one after the other.
    let rest = std::cell::RefCell::new(rest);
    let lead = |ui: &mut egui::Ui| {
        let mut rest = rest.borrow_mut();
        let icon = widgets::icon::field_icon(ui, label);
        rest.field_tip(ui, &icon);
        if let Some(problem) = problem {
            widgets::problem_mark::problem_mark(ui, theme, problem, rest.intents);
        }
        if let Some(name) = name {
            let name = name.show(ui);
            rest.field_tip(ui, &name);
        }
    };
    let contents = |ui: &mut egui::Ui| contents(&mut rest.borrow_mut().at(ui, path));
    if above {
        ui.vertical(|ui| {
            crate::layout::centred_row(ui, lead);
            contents(ui)
        })
        .inner
    } else {
        widgets::names::led_row(ui, height, line, lead, contents)
    }
}

/// Run `contents` where the value of a field stands in the room it has:
/// against the right edge, as wide as every other value (`layout.md`).
fn at_right_end<R>(cx: &mut ShowCx<'_>, contents: impl FnOnce(&mut ShowCx<'_>) -> R) -> R {
    let path = cx.path().clone();
    let (ui, mut rest) = cx.split();
    let room = ui.available_rect_before_wrap();
    let room = room.with_max_x(rest.names.right(ui));
    let room = room.with_min_x(rest.names.value_left(ui, room.x_range()));
    let builder = egui::UiBuilder::new().max_rect(room);
    ui.scope_builder(builder, |ui| contents(&mut rest.at(ui, path)))
        .inner
}

/// A nested struct's label titles its group (`layout.md`): bold
/// above its fields, its problem mark beside it.
fn group_label(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, problem: Option<&ProblemMark>) {
    cx.marked(problem, |cx| {
        let theme = cx.theme();
        let (ui, _) = cx.split();
        let label = widgets::heading::group_heading(ui, theme, spec.label);
        if !spec.help.is_empty() {
            crate::surface::tip(ui, &label, spec.help);
        }
    });
}

/// The generic field row: the field icon inside its pair, then
/// the walk's editor. A nested group keeps its text heading.
fn generic_edit(
    cx: &mut ShowCx<'_>,
    spec: &'static FieldSpec,
    problem: Option<&ProblemMark>,
    field: FieldMut<'_>,
) -> bool {
    scoped(cx, Segment::Field(spec.key), |cx| {
        let changed = match field {
            FieldMut::Nested(value) => {
                group_label(cx, spec, problem);
                edit_value(cx, spec, FieldMut::Nested(value))
            }
            FieldMut::Toggle(value) => {
                let changed = form_pair(cx, spec.label, spec.help, problem, |row| {
                    let mut on = value.on().is_some();
                    let response = widgets::checkbox_response(row.ui(), "", &mut on, spec.label);
                    row.field_control(&response);
                    let toggled = response.changed();
                    if toggled {
                        value.set_on(on);
                    }
                    toggled
                });
                if let Some(inner_value) = value.on_mut() {
                    cx.vertical(|inner| {
                        show_form_dyn(inner, inner_value);
                    });
                }
                changed
            }
            FieldMut::Keys(value) => led(cx, spec.label, spec.help, problem, |cx| {
                at_right_end(cx, |cx| key_list_edit(cx, spec, value))
            }),
            FieldMut::ItemRefs(value) => cx.row(|cx| {
                let added = form_pair(cx, spec.label, spec.help, problem, |cx| {
                    item_entry(cx, spec, value)
                });
                // Under the name too: the grid has the form's whole width.
                let groups = cx.split().1.cx.target_groups();
                added | held_items(cx, &groups, value)
            }),
            field @ (FieldMut::Rows(_) | FieldMut::Keyed(_) | FieldMut::Action(_)) => {
                // Its entries are forms: under a name they have the width.
                if cx.names == FieldNames::IconOnly {
                    led(cx, spec.label, spec.help, problem, |cx| {
                        edit_value(cx, spec, field)
                    })
                } else {
                    led(cx, spec.label, spec.help, problem, |_| ());
                    let names = match field {
                        FieldMut::Action(_) => FieldNames::Own,
                        _ => FieldNames::IconOnly,
                    };
                    cx.sharing(names, |cx| edit_value(cx, spec, field))
                }
            }
            FieldMut::Tags(value) => {
                tags_edit(cx, spec.label, spec.help, problem, tags_of(spec), value)
            }
            FieldMut::TagFilters(value) => tag_filters_edit(cx, spec, problem, value),
            field => form_pair(cx, spec.label, spec.help, problem, |row| {
                edit_value(row, spec, field)
            }),
        };
        cx.settle_cue();
        changed
    })
}

/// What the tags in `spec`'s field are on.
fn tags_of(spec: &FieldSpec) -> EntityKind {
    match spec.kind {
        FieldKind::Tags(kind) => kind,
        _ => EntityKind::Of(ProgramEntityKind::Item),
    }
}

/// A field that holds tags of `kind`: its entry box in the field's pair,
/// then one pill for each under it, wrapping (`fields.md`).
pub(crate) fn tags_edit(
    cx: &mut ShowCx<'_>,
    label: &str,
    help: &str,
    problem: Option<&ProblemMark>,
    kind: EntityKind,
    value: &mut Vec<TagName>,
) -> bool {
    let parse = |part: &str| Some(TagName::new(part)).filter(|tag| !tag.key().is_empty());
    named(cx, label, help, |cx| {
        let theme = cx.theme();
        let added = pair(cx, label, problem, |row| {
            let (ui, mut rest) = row.split();
            let offers = widgets::Offers::Tags(rest.cx.known_tags(kind));
            let (added, entry) = widgets::list_entry(
                (ui, &mut rest),
                label,
                TAG_HINT,
                value,
                offers,
                parse,
                TagName::eq,
            );
            rest.field_control(ui, &entry);
            added
        });
        pills_under(cx, value, |ui, value| {
            widgets::pill::removable_pills(ui, theme, value, TagName::as_str)
        }) || added
    })
}

/// The pills of the tags `value` holds, wrapping under their entry box.
/// Returns whether `show` changed them.
fn pills_under<T>(
    cx: &mut ShowCx<'_>,
    value: &mut Vec<T>,
    show: impl FnOnce(&mut egui::Ui, &mut Vec<T>) -> bool,
) -> bool {
    !value.is_empty() && cx.horizontal_wrapped(|cx| show(cx.ui(), value))
}

/// What an empty entry box of a field that holds tags says.
const TAG_HINT: &str = "Add tag\u{2026}";

/// A field that holds `+tag` / `-tag` filters: like [`tags_edit`], its
/// pills in the colour of what they do. A tag is filtered on once.
fn tag_filters_edit(
    cx: &mut ShowCx<'_>,
    spec: &'static FieldSpec,
    problem: Option<&ProblemMark>,
    value: &mut Vec<TagFilter>,
) -> bool {
    let parse = |part: &str| Some(TagFilter::new(part)).filter(|filter| !filter.is_blank());
    let same = |held: &TagFilter, new: &TagFilter| held.tag() == new.tag();
    let items = EntityKind::Of(ProgramEntityKind::Item);
    named(cx, spec.label, spec.help, |cx| {
        let theme = cx.theme();
        let added = pair(cx, spec.label, problem, |row| {
            let (ui, mut rest) = row.split();
            let offers = widgets::Offers::TagFilters(rest.cx.known_tags(items));
            let (added, entry) = widgets::list_entry(
                (ui, &mut rest),
                spec.label,
                TAG_HINT,
                value,
                offers,
                parse,
                same,
            );
            rest.field_control(ui, &entry);
            added
        });
        pills_under(cx, value, |ui, value| {
            widgets::pill::filter_pills(ui, theme, value)
        }) || added
    })
}

/// One form field: its icon and name, then its bordered pair around
/// `edit`, with its problem mark after that. Where the form shows no
/// names the icon stands inside the pair, before a separator.
fn form_pair<R>(
    cx: &mut ShowCx<'_>,
    label: &str,
    help: &str,
    problem: Option<&ProblemMark>,
    edit: impl FnOnce(&mut ShowCx<'_>) -> R,
) -> R {
    named(cx, label, help, |cx| pair(cx, label, problem, edit))
}

/// `contents`, beginning with a [`pair`], after the field's icon and name
/// where the form shows names, against the right edge.
fn named<R>(
    cx: &mut ShowCx<'_>,
    label: &str,
    help: &str,
    contents: impl FnOnce(&mut ShowCx<'_>) -> R,
) -> R {
    if cx.names == FieldNames::IconOnly {
        return cx.row(|cx| {
            cx.tip = Some(field_tip(label, help));
            at_right_end(cx, contents)
        });
    }
    led(cx, label, help, None, |cx| at_right_end(cx, contents))
}

/// The pair of [`form_pair`], without the name before it. All of it has the
/// field's tooltip, but for the buttons that say what they do themselves.
fn pair<R>(
    cx: &mut ShowCx<'_>,
    label: &str,
    problem: Option<&ProblemMark>,
    edit: impl FnOnce(&mut ShowCx<'_>) -> R,
) -> R {
    let path = cx.path().clone();
    let (ui, mut rest) = cx.split();
    let theme = rest.theme;
    let width = ui.available_width();
    let mut intents = Vec::new();
    let shown = widgets::form_pair_frame(ui, theme, width, problem, &mut intents, |ui| {
        // The room that no control takes, each of which has its own.
        let room = ui.response();
        if room.contains_pointer() && !control_under_pointer(ui.ctx(), room.rect) {
            rest.field_tip(ui, &room);
        }
        crate::layout::centred_row(ui, |ui| {
            let mut row = rest.at(ui, path);
            if row.names == FieldNames::IconOnly {
                widgets::icon::field_icon(row.ui(), label);
                widgets::row_separator(row.ui(), theme);
            }
            edit(&mut row)
        })
    });
    rest.intents.extend(intents);
    shown
}

/// Whether the pointer, or a finger, which hovers nothing, is on a control
/// that stands in `room`.
fn control_under_pointer(ctx: &egui::Context, room: egui::Rect) -> bool {
    let under = ctx.interaction_snapshot(|now| now.contains_pointer.clone());
    let mut under = under.into_iter().filter_map(|id| ctx.read_response(id));
    let room = room.expand(sqyre_theme::Line::Hairline.width());
    under.any(|response| response.sense.interactive() && room.contains_rect(response.rect))
}

/// Label, problem mark, and the one editor for a field. Emits
/// `Edited(path)` when the value changed.
#[deny(clippy::wildcard_enum_match_arm)]
fn edit_field(
    cx: &mut ShowCx<'_>,
    spec: &'static FieldSpec,
    field: FieldMut<'_>,
    problem: Option<ProblemMark>,
) {
    let path = cx.child_path(Segment::Field(spec.key));
    let changed = generic_edit(cx, spec, problem.as_ref(), field);
    if changed {
        cx.intent(Intent::Edited(path));
    }
}

/// Whether cells can be picked on the desktop: not on Android, which
/// sees no touch in another app (`recording-input.md`).
#[cfg(target_os = "android")]
pub const PICKS_OVER_OTHER_APPS: bool = false;
#[cfg(not(target_os = "android"))]
pub const PICKS_OVER_OTHER_APPS: bool = true;

/// The button that leads a field naming a known search area, and the popup
/// with the area's cells that hangs from it (`data-editor-forms.md`): the
/// icon of the area's program while the whole area is chosen, else a grid.
/// `None` for an area that is not known, which has no button; else whether
/// the cells changed.
fn cells_button(cx: &mut ShowCx<'_>, value: &mut CoordRef<kind::SearchArea>) -> Option<bool> {
    let geometry = cx.area_geometry(value)?;
    let CoordRef::Entity(target) = &*value else {
        return None;
    };
    let chosen = target.cells.is_some();
    let program = area_program(value)?;
    let path = cx.path().clone();
    let (ui, mut rest) = cx.split();
    let saved = rest.cx.program_icon(&program).filter(|_| !chosen);
    let icon = saved
        .and_then(|bytes| rest.textures.saved_icon(ui.ctx(), &bytes))
        .map_or_else(|| glyph::SQUARES_FOUR.into(), widgets::RowIcon::Texture);
    let color = if chosen {
        crate::shell::to_egui_color(rest.theme.palette().accent)
    } else {
        ui.visuals().text_color()
    };
    let id = ui.make_persistent_id(path.child(Segment::Field("cells")));
    let open = egui::Popup::is_id_open(ui.ctx(), id);
    let anchor = widgets::toggle_response(ui, icon, "Choose cells", color, open);
    let mut changed = false;
    crate::surface::Surface::menu(id, &anchor).show(ui, |ui| {
        changed = cells_edit(&mut rest.at(ui, path), value, &geometry);
    });
    Some(changed)
}

/// The cells of the known search area `value` names, whose grid is
/// `geometry`'s (`data-editor-forms.md`): a button each for the whole area
/// and every cell, and the canvas, with the button over it that picks the
/// cells on the desktop.
fn cells_edit(
    cx: &mut ShowCx<'_>,
    value: &mut CoordRef<kind::SearchArea>,
    geometry: &AreaGeometry,
) -> bool {
    let CoordRef::Entity(target) = value else {
        return false;
    };
    cx.vertical(|cx| {
        let before = target.cells.clone();
        let (rows, cols) = geometry.grid;
        let every = Some(CellSelection::whole(rows as i32, cols as i32));
        cx.horizontal(|cx| {
            let whole = ActionIconSpec::Glyph(glyph::SQUARE);
            if cx.tab_button(whole, "Whole area", target.cells.is_none()) {
                target.cells = None;
            }
            let grid = ActionIconSpec::Glyph(glyph::SQUARES_FOUR);
            if cx.tab_button(grid, "Every cell", target.cells == every) {
                target.cells = every;
            }
        });
        let mut cells = target.cells.take().unwrap_or_default();
        let mut rect = geometry.rect;
        let pick = cx.child_path(Segment::Field("pick-cells"));
        let canvas = AreaCanvas {
            on: geometry.on,
            grid: geometry.grid,
            cells: Some(&mut cells),
            image: geometry.image.as_deref(),
            pick: PICKS_OVER_OTHER_APPS.then_some(Intent::Edited(pick)),
        };
        area_preview(cx, &mut rect, canvas, "Cell selection canvas");
        target.set_cells(cells);
        target.cells != before
    })
}

#[deny(clippy::wildcard_enum_match_arm)]
fn edit_value(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, field: FieldMut<'_>) -> bool {
    match field {
        FieldMut::Text(value) => variable_text(cx, spec, value, 0.0),
        FieldMut::Name(mut value) | FieldMut::Output(mut value, _) => {
            let mut text = value.as_str().to_string();
            let response =
                widgets::singleline_bounded_frameless_response(cx.ui(), spec.label, &mut text, 0.0);
            cx.field_control(&response);
            let changed = response.changed();
            if changed {
                value.set(text);
            }
            changed
        }
        FieldMut::Ref(mut value, kind) => {
            // Its picker hangs from the row's picker button; the text
            // itself stays editable here. Editor and picker are one
            // bordered pair (`layout.md`).
            let mut text = value.as_str().to_string();
            // A program reference leads its editor with that
            // program's saved icon when it has one (`fields.md`).
            let program = (kind == EntityKind::Program)
                .then(|| NameKey::of(text.trim()))
                .filter(|key| !key.is_empty());
            let options = cx.ref_options(kind);
            let add = make_option(cx, kind, None);
            let made = take_made(cx);
            let (ui, mut rest) = cx.split();
            if let Some(program) = &program {
                paint_program_icon(ui, rest.textures, rest.cx, program);
            }
            let reserve = widgets::bare_icon_width(ui);
            let response =
                widgets::singleline_bounded_frameless_response(ui, spec.label, &mut text, reserve);
            rest.field_control(ui, &response);
            let changed = response.changed();
            let picked = widgets::picker_slot(ui, &mut rest, spec.label, &text, &options, add);
            let picked = picked.or(made);
            let changed = changed || picked.is_some();
            if changed {
                value.set(picked.unwrap_or(text));
            }
            changed
        }
        FieldMut::Bool(value) => {
            let response = widgets::checkbox_response(cx.ui(), "", value, spec.label);
            cx.field_control(&response);
            response.changed()
        }
        FieldMut::OptionalBool(value) => cx.horizontal(|row| {
            let mut on = matches!(value, Some(true));
            let response = widgets::checkbox_response(row.ui(), "", &mut on, spec.label);
            row.field_control(&response);
            let mut changed = response.changed();
            if changed {
                *value = Some(on);
            }
            let theme = row.theme();
            if value.is_some() {
                row.space_before_last(1);
            }
            if value.is_some()
                && widgets::icon_button_kind(
                    row.ui(),
                    &ActionIconSpec::Glyph(glyph::X),
                    "Clear",
                    widgets::ButtonKind::Danger,
                    theme,
                    true,
                    "",
                )
            {
                *value = None;
                changed = true;
            }
            changed
        }),
        FieldMut::Number(value) => number_edit(cx, spec, value, None),
        FieldMut::Bounded(value, range) => number_edit(cx, spec, value, Some(&range)),
        FieldMut::Positive(value) => number_edit(cx, spec, NumberMut::Positive(value), None),
        FieldMut::OptionalPositive(value) => {
            number_edit(cx, spec, NumberMut::OptionalPositive(value), None)
        }
        FieldMut::Monitor(value) => monitor_edit(cx, spec, value),
        FieldMut::Value(value) => scalar_text_edit(cx, spec, value, 0.0),
        FieldMut::NumberExpr(value) => number_expr_edit(cx, spec, value),
        FieldMut::Point(value) => {
            let program = point_program(value);
            coord_edit(cx, spec, &value.to_wire(), program, |wire| {
                *value = CoordRef::parse(wire);
            })
        }
        FieldMut::Area(value) => {
            let cells = cells_button(cx, value);
            // That button has the program's icon.
            let program = area_program(value).filter(|_| cells.is_none());
            let edited = coord_edit(cx, spec, &value.to_wire(), program, |wire| {
                *value = CoordRef::parse(wire);
            });
            edited || cells == Some(true)
        }
        FieldMut::Color(value) => {
            let mut text = value.to_wire();
            let reserve = widgets::bare_icon_width(cx.ui());
            let mut changed = variable_text(cx, spec, &mut text, reserve);
            if changed {
                *value = ColorSource::parse(&text);
            }
            let current = match value {
                ColorSource::Rgb(rgb) => Some(*rgb),
                ColorSource::Unset | ColorSource::Var(_) | ColorSource::Malformed(_) => None,
            };
            let name = format!("Sample {} on screen", spec.label);
            let mut sampled = false;
            let sample = Some((name.as_str(), &mut sampled));
            if let Some(picked) = widgets::color_slot(cx.ui(), spec.label, current, sample) {
                *value = picked.into();
                changed = true;
            }
            if sampled {
                cx.intent(pick_on_screen(cx));
            }
            changed
        }
        FieldMut::Count(value) => {
            let mut text = match value.as_ref() {
                None => String::new(),
                Some(Count::Times(n)) => n.to_string(),
                Some(Count::Expr(s) | Count::Malformed(s)) => s.clone(),
            };
            let changed = variable_text(cx, spec, &mut text, 0.0);
            if changed {
                *value = if text.trim().is_empty() {
                    None
                } else {
                    Some(Count::parse(&text))
                };
            }
            changed
        }
        FieldMut::ItemRefs(value) => item_entry(cx, spec, value),
        FieldMut::Tags(value) => tags_edit(cx, spec.label, spec.help, None, tags_of(spec), value),
        FieldMut::TagFilters(value) => tag_filters_edit(cx, spec, None, value),
        FieldMut::Enum(value) => {
            let choices = value.choices().iter();
            let options: Vec<RefOption> = choices
                .map(|choice| RefOption::new(choice.label, choice.wire))
                .collect();
            let (ui, mut rest) = cx.split();
            let label = value.label();
            match widgets::picker_frameless(ui, &mut rest, spec.label, label, &options, None, 0.0) {
                Some(wire) => value.set_wire(&wire),
                None => false,
            }
        }
        FieldMut::Key(value) => {
            let wire = recorded_key(cx, spec, value.as_str(), key_options());
            let key = wire.and_then(|wire| Key::try_parse(&wire));
            if let Some(key) = key {
                *value = key;
            }
            key.is_some()
        }
        FieldMut::OptionalKey(value) => {
            let current = value.map_or("", |k| k.as_str());
            let wire = recorded_key(cx, spec, current, &KEY_OPTIONS);
            if let Some(wire) = &wire {
                *value = Key::try_parse(wire);
            }
            wire.is_some()
        }
        FieldMut::Keys(value) => key_list_edit(cx, spec, value),
        FieldMut::FixedColor(value) => fixed_color_edit(cx, spec, value),
        FieldMut::HexColor(value) => hex_edit(cx, spec.label, value),
        FieldMut::OneOf(value) => {
            let (alt_spec, alt_field) = value.chosen_mut();
            edit_value(cx, alt_spec, alt_field)
        }
        FieldMut::Rows(value) => rows_edit(cx, spec, value),
        FieldMut::Keyed(value) => keyed_edit(cx, spec, value),
        FieldMut::Nested(value) => {
            // Under its label, which `generic_edit` titles as the
            // group heading (`layout.md`).
            show_form_dyn(cx, value);
            false
        }
        FieldMut::Toggle(value) => {
            let mut on = value.on().is_some();
            let response = widgets::checkbox_response(cx.ui(), "", &mut on, spec.label);
            cx.field_control(&response);
            let toggled = response.changed();
            if toggled {
                value.set_on(on);
            }
            toggled
        }
        FieldMut::Action(value) => {
            // Its flags and fields each emit their own `Edited`.
            show_action_form(cx, value);
            false
        }
        // The action tree's, never a form's (`is_shown`).
        FieldMut::Actions(_) => false,
    }
}

/// `text` in one line, offering variables after a `{` and leaving
/// `reserve` for what follows it.
fn variable_text(cx: &mut ShowCx<'_>, spec: &FieldSpec, text: &mut String, reserve: f32) -> bool {
    let response = variable_text_response(cx, spec, text, reserve);
    cx.field_control(&response);
    response.changed()
}

/// [`variable_text`], for a caller that hangs a tooltip on it.
fn variable_text_response(
    cx: &mut ShowCx<'_>,
    spec: &FieldSpec,
    text: &mut String,
    reserve: f32,
) -> egui::Response {
    let names = cx.variable_names();
    let variables = widgets::Variables {
        names: &names,
        theme: cx.theme(),
    };
    widgets::singleline_bounded_frameless_with_var_completion(
        cx.ui(),
        spec.label,
        text,
        reserve,
        variables,
    )
}

/// What asks for the value of the field at `cx` to be taken from the screen.
fn pick_on_screen(cx: &ShowCx<'_>) -> Intent {
    Intent::Edited(cx.child_path(Segment::Field("pick-screen")))
}

/// What was made for the field at `cx`, by its reference text.
fn take_made(cx: &ShowCx<'_>) -> Option<String> {
    cx.take_made(cx.path())
}

/// The `+` of a picker of `kind` for the field at `cx`, where such a one is
/// made blank (`lists.md`). `held` is the program that the field's value
/// names.
fn make_option(
    cx: &ShowCx<'_>,
    kind: EntityKind,
    held: Option<&str>,
) -> Option<widgets::AddOption<'static>> {
    use sqyre_domain::PROGRAM_DELIMITER;
    let in_program = match kind {
        EntityKind::Macro | EntityKind::Program => false,
        EntityKind::Of(
            ProgramEntityKind::Item | ProgramEntityKind::Mask | ProgramEntityKind::Atlas,
        ) => true,
        // Picked on the screen, or not of a picker.
        EntityKind::Of(
            ProgramEntityKind::Point
            | ProgramEntityKind::SearchArea
            | ProgramEntityKind::OverlayButton,
        )
        | EntityKind::Action
        | EntityKind::Variable
        | EntityKind::Variant => return None,
    };
    let programs = cx.ref_options(EntityKind::Program);
    let program = move |name: &str| {
        let key = NameKey::of(name);
        let mut programs = programs.iter().map(|option| &option.wire);
        programs.find(|wire| NameKey::of(wire) == key).cloned()
    };
    let making = cx.making();
    let held = held.and_then(&program);
    let label = format!("New {kind}");
    let (field, new) = (cx.path().clone(), label.clone());
    let ask = move |typed: &str| -> widgets::Asked {
        if let Some(why) = making.blocked {
            return Err(why.to_string());
        }
        let mut made = crate::NewEntity {
            field: field.clone(),
            kind,
            program: None,
            name: typed.trim().to_string(),
        };
        if !in_program {
            return Ok((Intent::Make(made), new.clone()));
        }
        let of = match typed.split_once(PROGRAM_DELIMITER) {
            Some((of, name)) => {
                made.name = name.trim().to_string();
                program(of).ok_or_else(|| format!("There is no program {}", of.trim()))
            }
            None => held.clone().map_or_else(|| making.program.clone(), Ok),
        }?;
        let tip = format!("{new} in {of}");
        made.program = Some(of);
        Ok((Intent::Make(made), tip))
    };
    Some(widgets::AddOption {
        by: widgets::AddBy::New,
        label,
        ask: Box::new(ask),
    })
}

/// The record circle in the picker of the keys at `cx`.
fn record_option(cx: &ShowCx<'_>, spec: &FieldSpec) -> widgets::AddOption<'static> {
    let label = format!("Record {}", spec.label);
    let record = Intent::Edited(cx.child_path(Segment::Field("record")));
    widgets::AddOption::fixed(widgets::AddBy::Record, label, record)
}

/// A key's picker, which records one too: the wire text picked.
fn recorded_key(
    cx: &mut ShowCx<'_>,
    spec: &FieldSpec,
    current: &str,
    options: &[RefOption],
) -> Option<String> {
    let add = Some(record_option(cx, spec));
    let (ui, mut rest) = cx.split();
    widgets::picker_frameless(ui, &mut rest, spec.label, current, options, add, 0.0)
}

fn coord_edit(
    cx: &mut ShowCx<'_>,
    spec: &'static FieldSpec,
    current: &str,
    program: Option<NameKey>,
    mut set: impl FnMut(&str),
) -> bool {
    let mut text = current.to_string();
    let entity = match spec.kind {
        sqyre_domain::FieldKind::Coord(entity) => entity,
        _ => {
            let response =
                widgets::singleline_bounded_frameless_response(cx.ui(), spec.label, &mut text, 0.0);
            cx.field_control(&response);
            let changed = response.changed();
            if changed {
                set(&text);
            }
            return changed;
        }
    };
    let kind = sqyre_domain::EntityKind::Of(entity);
    let options = cx.ref_options(kind);
    let mut changed;
    let picked;
    {
        let (ui, rest) = cx.split();
        // A reference into a program leads its editor
        // with that program's saved icon (`fields.md`).
        if let Some(program) = &program {
            paint_program_icon(ui, rest.textures, rest.cx, program);
        }
    }
    let reserve = widgets::bare_icon_width(cx.ui());
    let editor = variable_text_response(cx, spec, &mut text, reserve);
    cx.field_control(&editor);
    changed = editor.changed();
    let label = format!("Pick {} on screen", spec.label);
    let add = widgets::AddOption::fixed(widgets::AddBy::New, label, pick_on_screen(cx));
    {
        let (ui, mut rest) = cx.split();
        // What the box names now, typed or not, is what it pictures.
        if crate::layout::pointer_on(&editor) {
            let place = crate::PlaceRef::parse(entity, &text);
            widgets::place_tip::place_tip(ui, &mut rest, &editor, place.as_ref());
        }
        picked = widgets::picker_slot(ui, &mut rest, spec.label, &text, &options, Some(add));
    }
    if let Some(wire) = picked {
        set(&wire);
        changed = true;
    } else if changed {
        set(&text);
    }
    changed
}

/// The grid picker of a list of items: a pick adds the item to `value`,
/// or drops it when it is there. Returns whether one was picked.
fn item_picker(
    cx: &mut ShowCx<'_>,
    (label, framed): (&str, bool),
    options: widgets::Several<'_>,
    add: Option<widgets::AddOption<'_>>,
    value: &mut Vec<ItemRef>,
) -> bool {
    let (ui, mut rest) = cx.split();
    let item_of = |option: &RefOption| ItemRef::parse(&option.wire);
    let holds = |option: &RefOption| value.contains(&item_of(option));
    let picked = widgets::grid_picker(ui, &mut rest, label, options, add, framed, holds);
    let Some(item) = picked.map(item_of) else {
        return false;
    };
    if value.contains(&item) {
        value.retain(|held| *held != item);
    } else {
        value.push(item);
    }
    true
}

/// The items of `value` as icons, in the `groups` the app made of them. The
/// menu of one of its own removes it (`fields.md`). Returns whether one did.
fn held_items(
    cx: &mut ShowCx<'_>,
    groups: &[crate::TargetGroup],
    value: &mut Vec<ItemRef>,
) -> bool {
    let known = cx.known_variables();
    let (ui, rest) = cx.split();
    let mut changed = false;
    for group in groups {
        let removed = widgets::icon_grid::target_group(
            ui,
            rest.textures,
            rest.theme,
            group,
            &known,
            Some(value),
        );
        if let Some(item) = removed {
            value.retain(|held| *held != item);
            changed = true;
        }
    }
    changed
}

/// What adds to a field that holds items: its picker, whose `+` makes one.
fn item_entry(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, value: &mut Vec<ItemRef>) -> bool {
    let kind = EntityKind::Of(ProgramEntityKind::Item);
    let options = cx.ref_options(kind);
    let held = value.iter().rev().find_map(|held| match held {
        ItemRef::Item(target) => Some(target.item.program.as_str()),
        ItemRef::Var(_) | ItemRef::Malformed(_) => None,
    });
    let add = make_option(cx, kind, held);
    let variables = widgets::variable_options(&cx.item_variable_names());
    let offers = widgets::Several {
        items: &options,
        variables: &variables,
    };
    let picked = item_picker(cx, (spec.label, false), offers, add, value);
    let made = take_made(cx).map(|made| ItemRef::parse(&made));
    picked | made.map(|made| value.push(made)).is_some()
}

fn key_list_edit(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, value: &mut Vec<Key>) -> bool {
    let mut changed = false;
    let mut remove_at = None;
    let add = Some(record_option(cx, spec));
    {
        let (ui, mut rest) = cx.split();
        widgets::keys_row(ui, |ui| {
            for (index, key) in value.iter().enumerate() {
                let row_label = format!("{} {}", spec.label, index + 1);
                if widgets::key_pair(ui, &rest, &row_label, key.as_str()) {
                    remove_at = Some(index);
                }
            }
            let options = key_options();
            if let Some(wire) = widgets::picker(ui, &mut rest, spec.label, "", options, add, 0.0) {
                if let Some(key) = Key::try_parse(&wire) {
                    value.push(key);
                    changed = true;
                }
            }
        });
    }
    if let Some(index) = remove_at {
        value.remove(index);
        changed = true;
    }
    changed
}

/// A colour's text and its picker. Text that is no colour stays as typed.
fn hex_edit(cx: &mut ShowCx<'_>, label: &str, text: &mut String) -> bool {
    let reserve = widgets::bare_icon_width(cx.ui());
    let response = widgets::singleline_bounded_frameless_response(cx.ui(), label, text, reserve);
    cx.field_control(&response);
    let typed = response.changed();
    let picked = widgets::color_slot(cx.ui(), label, Rgb::parse(text), None);
    if let Some(picked) = picked {
        *text = picked.to_string();
    }
    typed || picked.is_some()
}

fn fixed_color_edit(
    cx: &mut ShowCx<'_>,
    spec: &'static FieldSpec,
    value: &mut Option<Rgb>,
) -> bool {
    let before = *value;
    cx.horizontal(|row| {
        let mut on = value.is_some();
        let response = widgets::checkbox_response(row.ui(), "", &mut on, spec.label);
        row.field_control(&response);
        if response.changed() {
            *value = on.then_some(Rgb::WHITE);
        }
        if let Some(rgb) = value {
            let mut text = rgb.to_wire();
            if hex_edit(row, spec.label, &mut text) {
                *rgb = Rgb::parse(&text).unwrap_or(*rgb);
            }
        } else {
            widgets::space_before_last(row.ui(), 1);
            *value = widgets::color_slot(row.ui(), spec.label, None, None);
        }
    });
    *value != before
}

fn rows_edit(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, value: &mut dyn RowList) -> bool {
    let mut changed = false;
    let mut remove_at = None;
    for index in 0..value.len() {
        let entry = |cx: &mut ShowCx<'_>| {
            let path = cx.path().clone();
            let (ui, mut rest) = cx.split();
            let theme = rest.theme;
            let line = widgets::pair_height(ui);
            let remove = |ui: &mut egui::Ui| {
                if widgets::icon_button_kind(
                    ui,
                    &ActionIconSpec::Glyph(glyph::TRASH),
                    &format!("Remove {} {}", spec.label, index + 1),
                    widgets::ButtonKind::Danger,
                    theme,
                    true,
                    "",
                ) {
                    remove_at = Some(index);
                }
            };
            widgets::names::led_row(ui, line, line, remove, |ui| {
                show_form_dyn(&mut rest.at(ui, path), value.row_mut(index));
            });
        };
        cx.row(|cx| scoped(cx, Segment::Index(index), entry));
    }
    if let Some(index) = remove_at {
        value.remove(index);
        changed = true;
    }
    if cx.row(|cx| cx.add_button(&format!("Add {}", spec.label))) {
        value.add();
        changed = true;
    }
    changed
}

fn keyed_edit(cx: &mut ShowCx<'_>, _spec: &'static FieldSpec, value: &mut dyn KeyedRows) -> bool {
    for index in 0..value.len() {
        let key = value.key(index);
        cx.row(|cx| {
            cx.text(&key);
            scoped(cx, Segment::Index(index), |cx| {
                show_form_dyn(cx, value.row_mut(index));
            });
        });
    }
    false
}

/// The one number editor, over each shape a number is stored in.
fn number_edit(
    cx: &mut ShowCx<'_>,
    spec: &FieldSpec,
    value: NumberMut<'_>,
    range: Option<&Bounded>,
) -> bool {
    let optional_range = Bounded::new(spec.label, 0.0, 1_000_000.0);
    match value {
        NumberMut::Int(value) => widgets::number(cx, spec, value, range),
        NumberMut::Float(value) => widgets::number(cx, spec, value, range),
        NumberMut::Byte(value) => widgets::number(cx, spec, value, range),
        NumberMut::Positive(value) => positive_edit(cx, spec, value, range),
        NumberMut::OptionalPositive(value) => {
            let range = range.unwrap_or(&optional_range);
            let first = NonZeroU32::new(range.min as u32).unwrap_or(NonZeroU32::MIN);
            widgets::optional(cx, spec.label, value, first, |cx, value| {
                positive_edit(cx, spec, value, Some(range))
            })
        }
        NumberMut::OptionalFloat(value) => {
            let range = range.unwrap_or(&optional_range);
            widgets::optional(cx, spec.label, value, range.min, |cx, value| {
                widgets::number(cx, spec, value, Some(range))
            })
        }
    }
}

/// A number or an expression (`fields.md`): while it holds a number, the
/// number entry, to type, drag or step; otherwise its text, with
/// `{variable}` completion. The button after it switches between them.
fn number_expr_edit(cx: &mut ShowCx<'_>, spec: &FieldSpec, value: &mut ScalarValue) -> bool {
    let reserve = widgets::bare_icon_width(cx.ui());
    let edited = match value {
        ScalarValue::Int(number) => widgets::number_reserving(cx, spec, number, None, reserve),
        ScalarValue::Float(number) => widgets::number_reserving(cx, spec, number, None, reserve),
        ScalarValue::String(_) | ScalarValue::Bool(_) | ScalarValue::Null => {
            scalar_text_edit(cx, spec, value, reserve)
        }
    };
    number_expr_switch(cx, spec, value) || edited
}

/// A scalar as its text, with `{variable}` completion, read back as typed.
fn scalar_text_edit(
    cx: &mut ShowCx<'_>,
    spec: &FieldSpec,
    value: &mut ScalarValue,
    reserve: f32,
) -> bool {
    let mut text = value.as_display();
    let changed = variable_text(cx, spec, &mut text, reserve);
    if changed {
        *value = ScalarValue::parse_edit(&text);
    }
    changed
}

/// What a number-or-expression field starts at when it is
/// switched back to a number with none it held before.
const FIRST_NUMBER: ScalarValue = ScalarValue::Int(0);

/// The button after a number-or-expression field. While it holds a number,
/// it opens the known variables (and a row to type an expression), and
/// the number is kept for the way back. Otherwise it puts back that
/// number, or [`FIRST_NUMBER`]. Returns whether it switched.
fn number_expr_switch(cx: &mut ShowCx<'_>, spec: &FieldSpec, value: &mut ScalarValue) -> bool {
    let names = cx.variable_names();
    let path = cx.path().clone();
    let (ui, mut rest) = cx.split();
    let kept = ui.make_persistent_id((&path, "number-before-variable"));
    let is_number = match value {
        ScalarValue::Int(_) | ScalarValue::Float(_) => true,
        ScalarValue::String(_) | ScalarValue::Bool(_) | ScalarValue::Null => false,
    };
    if !is_number {
        let label = format!("Use a number for {}", spec.label);
        let icon = ActionIconSpec::Glyph(glyph::HASH);
        let kind = widgets::ButtonKind::Neutral;
        if !widgets::icon_button_kind(ui, &icon, &label, kind, rest.theme, true, &label) {
            return false;
        }
        let before: Option<ScalarValue> = widgets::temp::temp_state(ui.ctx(), kept);
        *value = before.unwrap_or(FIRST_NUMBER);
        return true;
    }
    let mut options = widgets::variable_options(&names);
    options.push(RefOption::new(TYPE_AN_EXPRESSION, ""));
    let label = format!("Use a variable for {}", spec.label);
    let slot = (glyph::BRACKETS_CURLY, label.as_str(), label.as_str());
    let current = value.as_display();
    let picked = widgets::picker_slot_of(ui, &mut rest, slot, &current, &options, None);
    let Some(wire) = picked else {
        return false;
    };
    widgets::temp::set_temp_state(ui.ctx(), kept, Some(value.clone()));
    *value = ScalarValue::parse_edit(&wire);
    true
}

/// The picker row of a number-or-expression field that empties it, to
/// type an expression in.
const TYPE_AN_EXPRESSION: &str = "Type an expression";

/// A positive number: an entry of 0 lands on 1.
fn positive_edit(
    cx: &mut ShowCx<'_>,
    spec: &FieldSpec,
    value: &mut NonZeroU32,
    range: Option<&Bounded>,
) -> bool {
    let mut number = value.get();
    let changed = widgets::number(cx, spec, &mut number, range);
    *value = NonZeroU32::new(number).unwrap_or(NonZeroU32::MIN);
    changed
}

/// A choice among the connected monitors, each with its size. One that is
/// not connected stays chosen, and says so.
fn monitor_edit(cx: &mut ShowCx<'_>, spec: &FieldSpec, value: &mut MonitorSlot) -> bool {
    let named = |monitor: &Monitor| {
        let (w, h) = (monitor.rect.w, monitor.rect.h);
        format!("Monitor {} ({w}×{h})", monitor.slot.get())
    };
    let monitors = cx.monitors().to_vec();
    let current = match Monitor::in_slot(&monitors, *value) {
        Some(monitor) => named(&monitor),
        // Which monitors there are is not known yet.
        None if monitors.is_empty() => format!("Monitor {}", value.get()),
        None => format!("Monitor {} (not connected)", value.get()),
    };
    let options: Vec<RefOption> = monitors
        .iter()
        .map(|monitor| RefOption::new(named(monitor), monitor.slot.get().to_string()))
        .collect();
    let (ui, mut rest) = cx.split();
    let picked =
        widgets::picker_frameless(ui, &mut rest, spec.label, &current, &options, None, 0.0);
    let monitor = picked.and_then(|wire| {
        let mut slots = monitors.iter().map(|monitor| monitor.slot);
        slots.find(|slot| slot.get().to_string() == wire)
    });
    match monitor {
        Some(monitor) => std::mem::replace(value, monitor) != monitor,
        None => false,
    }
}

/// What a key that may be left out is chosen from: none, then every key.
static KEY_OPTIONS: LazyLock<Vec<RefOption>> = LazyLock::new(|| {
    let keys = Key::ALL.iter().map(|key| key.as_str());
    std::iter::once(RefOption::new(sqyre_domain::EMPTY_NOT_SET, ""))
        .chain(keys.map(|key| RefOption::new(key, key)))
        .collect()
});

/// Every key.
fn key_options() -> &'static [RefOption] {
    &KEY_OPTIONS[1..]
}

/// Paint `program`'s saved process icon at the one icon size,
/// when the app derived one and it decodes (`fields.md`).
fn paint_program_icon(
    ui: &mut egui::Ui,
    textures: &mut crate::widgets::texture::TextureStore,
    cx: &crate::FrameCx,
    program: &NameKey,
) {
    if let Some(bytes) = cx.program_icon(program) {
        paint_saved_icon(ui, textures, &bytes);
    }
}

/// Paint a saved icon's bytes at the one icon size, when they
/// decode.
fn paint_saved_icon(
    ui: &mut egui::Ui,
    textures: &mut crate::widgets::texture::TextureStore,
    bytes: &[u8],
) {
    if let Some(tex) = textures.saved_icon(ui.ctx(), bytes) {
        widgets::icon::texture_icon(ui, tex);
    }
}

/// The program a point reference reaches into, when it names an
/// entity (a variable or malformed text names none).
fn point_program(value: &CoordRef<kind::Point>) -> Option<NameKey> {
    value.program().map(|program| program.key().clone())
}

/// The program an area reference reaches into, when it names an
/// entity.
fn area_program(value: &CoordRef<kind::SearchArea>) -> Option<NameKey> {
    value.program().map(|program| program.key().clone())
}

#[cfg(test)]
mod tests {
    use sqyre_domain::{Action, ActionKind, ImageSearch};

    use super::*;

    #[test]
    fn ignored_keys_follow_the_types_unused_rule() {
        let search = ImageSearch {
            sort_by: sqyre_domain::ItemSortBy::Name,
            ..Default::default()
        };
        // sort_then is used unless Manual (name sort uses it), tag_priority unused unless Tags.
        let ignored = ignored_keys(&search);
        assert!(ignored.contains("tagpriority"), "got {ignored:?}");
        assert!(!ignored.contains("sortthen"));
    }

    #[test]
    fn action_form_kinds_visit_their_fields() {
        let action = Action::new(ActionKind::ImageSearch(Box::default()));
        assert!(action.has_else());
        assert!(!action.else_folder_visible());
    }
}
