//! The form walk (I15, I21): a saved type's `Visit` table rendered
//! field by field, one exhaustive match over the kind-carrying
//! [`FieldMut`]. Ignored fields are hidden (checked against the
//! type's own `Unused` rule before any() editing); advanced fields
//! gather in one Advanced block, whose title counts those that differ
//! from a new value's; every edit emits `Edited`.

use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;

use sqyre_domain::{
    kind, Action, Bounded, CellSelection, ColorSource, CoordRef, Count, EntityKind, FieldKind,
    FieldMut, FieldRef, FieldSpec, ItemRef, Key, KeyedRows, MonitorSlot, NameKey, NumberMut,
    NumberRef, ProgramEntityKind, Rgb, RowList, ScalarValue, TagFilter, TagName, Visit,
};
use sqyre_ports::Monitor;
use sqyre_theme::Size;

use crate::intent::Intent;
use crate::layout::{FieldColumns, FieldSpan};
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
    /// then `edit`. `help` joins the name on the icon's tooltip.
    pub fn field_pair<R>(
        &mut self,
        label: &str,
        help: &str,
        edit: impl FnOnce(&mut ShowCx<'_>) -> R,
    ) -> R {
        let names = self.names;
        let ui = self.ui();
        let names = names.beside(ui, lone_pair(ui));
        self.sharing(names, |cx| form_pair(cx, label, help, None, edit))
    }

    /// The cells of the search area `value` names (the walk's cell
    /// grid); nothing for one that is not known. Returns whether they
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
        widgets::picker(ui, &mut rest, label, shown, options, None)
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
        let picked = item_picker(self, label, options, None, value);
        picked | held_items(self, groups, value)
    }

    /// A key choice by name (the walk's Key picker), shown inside a
    /// [`Self::field_pair`]: the chosen key's wire name, when one was
    /// picked this frame.
    pub fn key_choice(&mut self, label: &str, current: &str) -> Option<String> {
        let options = key_options();
        let (ui, mut rest) = self.split();
        widgets::picker_frameless(ui, &mut rest, label, current, &options, None)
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
            widgets::picker_frameless(ui, &mut rest, label, current, options, add)
        })
    }

    /// [`Self::choice`] among the references of `kind` (the pickers'
    /// options `ViewCx` derived), whose `+` makes one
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
        names_with(ui, beside, value, part)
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
    /// Each beside its icon, with the values starting at this x.
    Column(f32),
    /// Beside its icon, in a column of its own: no form holds the field.
    Own,
    /// On a line above the value, which does not fit beside it.
    Above,
    /// On the icon's tooltip alone.
    IconOnly,
}

impl FieldNames {
    /// How a field shown next in `ui` shows its name, when its pair is
    /// `pair` wide, its icon outside it: above where that does not fit
    /// beside the column. The form's other names stay in theirs.
    fn beside(self, ui: &egui::Ui, pair: f32) -> Self {
        let right = ui.available_rect_before_wrap().right();
        let slack = sqyre_theme::Line::Hairline.width();
        match self {
            Self::Column(values) if values + pair > right + slack => Self::Above,
            names => names,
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
    left: f32,
    /// How far right the values start at most, for each field's pair to
    /// fit beside its name.
    most: Vec<f32>,
    /// How far right the names measured so far reach.
    reach: f32,
    /// How far right they reach at least, broken between words.
    least: f32,
}

impl NameColumn {
    fn new(ui: &egui::Ui) -> Self {
        Self {
            left: ui.available_rect_before_wrap().left(),
            most: Vec::new(),
            reach: 0.0,
            least: 0.0,
        }
    }

    /// Hold `name`, whose field stands `inset` in from the form's edges
    /// and whose pair is at least `pair` wide.
    fn add(&mut self, ui: &egui::Ui, name: &str, pair: f32, inset: f32) {
        let gap = ui.spacing().item_spacing.x;
        let reach = |widest: f32| {
            let cell = widgets::names::cell_width(ui, widest);
            inset + Size::Icon.points() + gap + cell + gap
        };
        let body = egui::TextStyle::Body;
        let whole = widgets::names::widest(ui, body.clone(), [name]);
        let word = widgets::names::widest(ui, body, name.split_whitespace());
        self.reach = self.reach.max(reach(whole));
        self.least = self.least.max(reach(word));
        let right = ui.available_rect_before_wrap().right() - inset;
        self.most.push(right - pair);
    }

    /// Hold the names `part` of `value`'s form shows in this column.
    fn add_form(
        &mut self,
        ui: &egui::Ui,
        value: &dyn Visit,
        ignored: &HashSet<&'static str>,
        part: FormPart,
        inset: f32,
    ) {
        let card = widgets::card::card_inset(ui);
        value.visit(&mut |spec, field| {
            let shown = match part {
                FormPart::Whole => is_shown(spec, ignored, spec.advanced),
                FormPart::Basic => is_shown(spec, ignored, false),
                FormPart::Advanced => is_shown(spec, ignored, true),
            };
            if !shown || spec.icon_only {
                return;
            }
            let mut inset = inset;
            if spec.advanced && part == FormPart::Whole {
                inset += ui.spacing().indent;
            }
            if !spec.section.is_empty() {
                inset += card;
            }
            let inner = match &field {
                FieldRef::Nested(inner) => {
                    // Its name is the heading above its card.
                    self.add_form(
                        ui,
                        *inner,
                        &ignored_keys(*inner),
                        FormPart::Whole,
                        inset + card,
                    );
                    return;
                }
                FieldRef::Toggle(inner) => *inner,
                // These stand under their name.
                FieldRef::Rows(_) | FieldRef::Keyed(_) | FieldRef::Action(_) => return,
                _ => None,
            };
            let pair = FieldSpan::of(ui, spec, &field, None).pair();
            self.add(ui, spec.label, beside_name(ui, pair), inset);
            if let Some(inner) = inner {
                self.add_form(ui, inner, &ignored_keys(inner), FormPart::Whole, inset);
            }
        });
    }

    /// The names break between words where that keeps a pair beside them.
    /// One too wide even then stands under its own name
    /// ([`FieldNames::beside`]) and moves no other.
    fn names(&self) -> FieldNames {
        let least = self.left + self.least;
        let fitting = self.most.iter().copied().filter(|most| *most >= least);
        FieldNames::Column(fitting.fold(self.left + self.reach, f32::min))
    }
}

/// How `part` of `value`'s form shows its names in one column with the
/// fields `beside` it, each a name and how narrow its pair gets.
fn names_with<'a>(
    ui: &egui::Ui,
    beside: impl Iterator<Item = (&'a str, f32)>,
    value: &dyn Visit,
    part: FormPart,
) -> FieldNames {
    let mut column = NameColumn::new(ui);
    for (name, pair) in beside {
        column.add(ui, name, pair, 0.0);
    }
    column.add_form(ui, value, &ignored_keys(value), part, 0.0);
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
        let (ui, mut rest) = cx.split();
        // Its id is not its title, which an edit inside it changes.
        egui::CollapsingHeader::new(title)
            .id_salt(ADVANCED)
            .show(ui, |ui| {
                show_form_filtered(&mut rest.at(ui, path), value, ignored, true);
            });
    }
}

/// One side of the basic/advanced split: its fields, each section
/// (`layout.md`) in one card under its title, in the order the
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

impl FieldSpan {
    /// How much of a form's width `field` takes where it shows its icon
    /// alone (`layout.md`): one with a short value the columns that hold
    /// the widest it gets, and the problem mark it has; one whose value may
    /// be long, or which shows more below itself, the whole row.
    #[deny(clippy::wildcard_enum_match_arm)]
    fn of(
        ui: &egui::Ui,
        spec: &FieldSpec,
        field: &FieldRef<'_>,
        problem: Option<&ProblemMark>,
    ) -> Self {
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
            Self::Columns(pair_width(ui, before + number, 0) + mark)
        };
        // Text gives way to the mark, and scrolls.
        let row = |buttons| Self::Row(pair_width(ui, text, buttons));
        match field {
            // No check is about a yes or no.
            FieldRef::Bool(_) => Self::Columns(pair_width(ui, toggle, 0)),
            FieldRef::OptionalBool(_) => Self::Columns(pair_width(ui, toggle, 1)),
            FieldRef::Number(value) => number(value, None),
            FieldRef::Bounded(value, range) => number(value, Some(range)),
            FieldRef::Positive(value) => number(&NumberRef::Positive(*value), None),
            FieldRef::OptionalPositive(value) => number(&NumberRef::OptionalPositive(*value), None),
            FieldRef::NumberExpr(_) | FieldRef::Count(_) => Self::Columns(pair_width(ui, text, 0)),
            FieldRef::Color(_) => Self::Columns(pair_width(ui, text, 2)),
            FieldRef::FixedColor(_) => Self::Columns(pair_width(ui, set_toggle + text, 1)),
            FieldRef::HexColor(_) => Self::Columns(pair_width(ui, text, 1)),
            FieldRef::Key(_) | FieldRef::OptionalKey(_) => {
                let names = Key::ALL.iter().map(|key| key.as_str());
                Self::Columns(pair_width(ui, choice_width(ui, names), 1) + mark)
            }
            FieldRef::Monitor(_) => {
                let widest = choice_width(ui, [WIDEST_MONITOR].into_iter());
                Self::Columns(pair_width(ui, widest, 0) + mark)
            }
            FieldRef::Enum(value) => {
                let labels = value.choices().iter().map(|choice| choice.label);
                Self::Columns(pair_width(ui, choice_width(ui, labels), 0) + mark)
            }
            FieldRef::Point(_) | FieldRef::Area(_) | FieldRef::Ref(..) => row(1),
            FieldRef::OneOf(value) => {
                let (spec, field) = value.chosen();
                Self::Row(Self::of(ui, spec, &field, problem).pair())
            }
            FieldRef::Toggle(_) => Self::Row(pair_width(ui, toggle, 0)),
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
}

/// One section's fields in a card under its title, or bare when they
/// are in none, the small ones side by side on columns.
fn show_section(
    cx: &mut ShowCx<'_>,
    value: &mut dyn Visit,
    ignored: &HashSet<&'static str>,
    section: &str,
    advanced: bool,
) {
    let mut fields = |cx: &mut ShowCx<'_>| {
        let mut columns = FieldColumns::new(cx.ui());
        let mut spans = HashMap::new();
        value.visit(&mut |spec, field| {
            if spec.section == section && is_shown(spec, ignored, advanced) {
                let problem = cx.field_problem(&cx.child_path(Segment::Field(spec.key)));
                let span = FieldSpan::of(cx.ui(), spec, &field, problem.as_ref());
                spans.insert(spec.key, (span, problem));
            }
        });
        value.visit_mut(&mut |spec, field| {
            if let Some((span, problem)) = spans.remove(spec.key) {
                let path = cx.path().clone();
                let (ui, mut rest) = cx.split();
                if spec.icon_only {
                    rest.names = FieldNames::IconOnly;
                }
                // A field that shows its name has a line of its own.
                let span = match rest.names {
                    FieldNames::IconOnly => span,
                    _ => FieldSpan::Row(span.pair()),
                };
                // A nested group's name is its heading; its fields decide
                // for themselves.
                if !matches!(field, FieldMut::Nested(_)) {
                    rest.names = rest.names.beside(ui, beside_name(ui, span.pair()));
                }
                columns.place(ui, span, |ui| {
                    edit_field(&mut rest.at(ui, path), spec, field, problem);
                });
            }
        });
    };
    if section.is_empty() {
        fields(cx);
    } else {
        cx.group_heading(section);
        card(cx, fields);
    }
}

/// Run `f` inside one card (`layout.md`).
fn card(cx: &mut ShowCx<'_>, f: impl FnOnce(&mut ShowCx<'_>)) {
    let path = cx.path().clone();
    let (ui, mut rest) = cx.split();
    widgets::card::card(ui, rest.theme, |ui| {
        f(&mut rest.at(ui, path));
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
    let names = names_with(ui, beside, &action.kind, FormPart::Whole);
    cx.sharing(names, |cx| {
        action.kind.visit_mut(&mut |spec, field| {
            if spec.is_name() && shown_or_ignored.insert(spec.key) {
                let problem = cx.field_problem(&cx.child_path(Segment::Field(spec.key)));
                let ui = cx.ui();
                let names = names.beside(ui, lone_pair(ui));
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
            widgets::checkbox(row.ui(), "", on, label)
        })
    });
    if toggled {
        cx.intent(Intent::Edited(cx.child_path(Segment::Field(key))));
    }
    toggled
}

/// The field's icon (`layout.md`): the field name is its
/// accessible name and tooltip, with help on the same tip.
/// Returns that tip.
fn field_mark(row: &mut ShowCx<'_>, text: &str, help: &str) -> String {
    let response = widgets::icon::field_icon(row.ui(), text);
    let mut tip = text.to_string();
    if !help.is_empty() {
        tip.push_str("\n\n");
        tip.push_str(help);
    }
    crate::surface::tip(row.ui(), &response, &tip);
    tip
}

/// A field's icon, and its name where the form shows names, then
/// `contents`: more than one pair, or a pair with more after it. The
/// problem mark stands beside the icon.
fn led<R>(
    cx: &mut ShowCx<'_>,
    label: &str,
    help: &str,
    problem: Option<&ProblemMark>,
    contents: impl FnOnce(&mut ShowCx<'_>) -> R,
) -> R {
    let path = cx.path().clone();
    let (ui, mut rest) = cx.split();
    if rest.names == FieldNames::Own {
        let mut column = NameColumn::new(ui);
        let pair = lone_pair(ui);
        column.add(ui, label, pair, 0.0);
        rest.names = column.names().beside(ui, pair);
    }
    let theme = rest.theme;
    let gap = ui.spacing().item_spacing.x;
    let lead = Size::Icon.points() + gap + widgets::problem_mark::problem_mark_width(ui, problem);
    let above = rest.names == FieldNames::Above;
    let name = match rest.names {
        FieldNames::Column(values) => {
            let left = ui.available_rect_before_wrap().left() + lead;
            Some((values - gap - left).max(0.0))
        }
        FieldNames::Above => {
            let name = widgets::names::widest(ui, egui::TextStyle::Body, [label]);
            let room = (ui.available_width() - lead).max(0.0);
            Some(widgets::names::cell_width(ui, name).min(room))
        }
        FieldNames::Own | FieldNames::IconOnly => None,
    };
    let name = name.map(|width| widgets::names::NameCell::new(ui, label, width));
    let line = widgets::pair_height(ui);
    let height = name.as_ref().map_or(line, widgets::names::NameCell::height);
    let lead_path = path.clone();
    // The lead and the contents show one after the other.
    let rest = std::cell::RefCell::new(rest);
    let lead = |ui: &mut egui::Ui| {
        let mut rest = rest.borrow_mut();
        let tip = field_mark(&mut rest.at(ui, lead_path), label, help);
        if let Some(problem) = problem {
            widgets::problem_mark::problem_mark(ui, theme, problem);
        }
        if let Some(name) = name {
            let name = name.show(ui);
            crate::surface::tip(ui, &name, tip);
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

/// A nested struct's label titles its group (`layout.md`): bold
/// small above its card, its problem mark beside it.
fn group_label(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, problem: Option<&ProblemMark>) {
    let theme = cx.theme();
    widgets::problem_mark::marked_row(cx.ui(), theme, problem, |ui| {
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
    scoped(cx, Segment::Field(spec.key), |cx| match field {
        FieldMut::Nested(value) => {
            group_label(cx, spec, problem);
            edit_value(cx, spec, FieldMut::Nested(value))
        }
        FieldMut::Toggle(value) => {
            let changed = form_pair(cx, spec.label, spec.help, problem, |row| {
                let mut on = value.on().is_some();
                let toggled = widgets::checkbox(row.ui(), "", &mut on, spec.label);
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
            key_list_edit(cx, spec, value)
        }),
        FieldMut::ItemRefs(value) => {
            let added = led(cx, spec.label, spec.help, problem, |cx| {
                item_entry(cx, spec, value)
            });
            // Under the name too: the grid has the form's whole width.
            let groups = cx.split().1.cx.target_groups();
            added | held_items(cx, &groups, value)
        }
        field @ (FieldMut::Rows(_) | FieldMut::Keyed(_) | FieldMut::Action(_)) => {
            // Its entries are forms: under a name they have the width.
            if cx.names == FieldNames::IconOnly {
                return led(cx, spec.label, spec.help, problem, |cx| {
                    edit_value(cx, spec, field)
                });
            }
            led(cx, spec.label, spec.help, problem, |_| ());
            let names = match field {
                FieldMut::Action(_) => FieldNames::Own,
                _ => FieldNames::IconOnly,
            };
            cx.sharing(names, |cx| edit_value(cx, spec, field))
        }
        FieldMut::Tags(value) => {
            tags_edit(cx, spec.label, spec.help, problem, tags_of(spec), value)
        }
        FieldMut::TagFilters(value) => tag_filters_edit(cx, spec, problem, value),
        field => form_pair(cx, spec.label, spec.help, problem, |row| {
            edit_value(row, spec, field)
        }),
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
/// then one pill for each, wrapping (`fields.md`).
pub(crate) fn tags_edit(
    cx: &mut ShowCx<'_>,
    label: &str,
    help: &str,
    problem: Option<&ProblemMark>,
    kind: EntityKind,
    value: &mut Vec<TagName>,
) -> bool {
    let parse = |part: &str| Some(TagName::new(part)).filter(|tag| !tag.key().is_empty());
    wrapping_pair(cx, label, help, |row| {
        let theme = row.theme();
        let added = pair(row, label, help, problem, |row| {
            let (ui, rest) = row.split();
            let offers = widgets::Offers::Tags(rest.cx.known_tags(kind));
            widgets::list_entry(ui, label, TAG_HINT, value, offers, parse, TagName::eq)
        });
        widgets::pill::removable_pills(row.ui(), theme, value, TagName::as_str) || added
    })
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
    wrapping_pair(cx, spec.label, spec.help, |row| {
        let theme = row.theme();
        let added = pair(row, spec.label, spec.help, problem, |row| {
            let (ui, rest) = row.split();
            let offers = widgets::Offers::TagFilters(rest.cx.known_tags(items));
            widgets::list_entry(ui, spec.label, TAG_HINT, value, offers, parse, same)
        });
        widgets::pill::filter_pills(row.ui(), theme, value) || added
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
    if cx.names == FieldNames::IconOnly {
        return pair(cx, label, help, problem, edit);
    }
    led(cx, label, help, None, |cx| {
        pair(cx, label, help, problem, edit)
    })
}

/// The pair of [`form_pair`], without the name before it.
fn pair<R>(
    cx: &mut ShowCx<'_>,
    label: &str,
    help: &str,
    problem: Option<&ProblemMark>,
    edit: impl FnOnce(&mut ShowCx<'_>) -> R,
) -> R {
    let path = cx.path().clone();
    let (ui, mut rest) = cx.split();
    let theme = rest.theme;
    widgets::form_pair_frame(ui, theme, problem, |ui| {
        crate::layout::centred_row(ui, |ui| {
            let mut row = rest.at(ui, path);
            if row.names == FieldNames::IconOnly {
                field_mark(&mut row, label, help);
                widgets::row_separator(row.ui(), theme);
            }
            edit(&mut row)
        })
    })
}

/// [`form_pair`] with more after its pair, wrapping under the pair.
fn wrapping_pair<R>(
    cx: &mut ShowCx<'_>,
    label: &str,
    help: &str,
    contents: impl FnOnce(&mut ShowCx<'_>) -> R,
) -> R {
    if cx.names == FieldNames::IconOnly {
        return cx.horizontal_wrapped(contents);
    }
    led(cx, label, help, None, |cx| cx.horizontal_wrapped(contents))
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
    // A reference to a known area carries the grid control
    // (`data-editor-forms.md`): whole-area by default, the Cells
    // toggle opens its cell canvas full-width below the
    // text+picker row (in the row it would squeeze to nothing)
    // over the area's saved example image; the entity itself
    // stays reference-only here — its geometry edits live in
    // the Data Editor.
    let cells_geometry = if let FieldMut::Area(value) = &field {
        cx.area_geometry(value)
            .filter(|_| matches!(&**value, CoordRef::Entity(_)))
    } else {
        None
    };
    let changed = match (field, cells_geometry) {
        (FieldMut::Area(value), Some(geometry)) => {
            let program = area_program(value);
            let mut changed = scoped(cx, Segment::Field(spec.key), |cx| {
                form_pair(cx, spec.label, spec.help, problem.as_ref(), |row| {
                    coord_edit(row, spec, &value.to_wire(), program, |wire| {
                        *value = CoordRef::parse(wire);
                    })
                })
            });
            changed |= scoped(cx, Segment::Field(spec.key), |cx| {
                cells_edit(cx, value, &geometry)
            });
            changed
        }
        (field, None) => generic_edit(cx, spec, problem.as_ref(), field),
        (field, Some(_geometry)) => generic_edit(cx, spec, problem.as_ref(), field),
    };
    if changed {
        cx.intent(Intent::Edited(path));
    }
}

/// Whether cells can be picked on the desktop: not on Android, which
/// sees no touch in another app (`recording-input.md`).
#[cfg(target_os = "android")]
const PICKS_OVER_OTHER_APPS: bool = false;
#[cfg(not(target_os = "android"))]
const PICKS_OVER_OTHER_APPS: bool = true;

/// The cells of the known search area `value` names, whose grid is
/// `geometry`'s (`data-editor-forms.md`): the grid control, and the canvas
/// while some are chosen, with the button over it that picks them on the
/// desktop.
fn cells_edit(
    cx: &mut ShowCx<'_>,
    value: &mut CoordRef<kind::SearchArea>,
    geometry: &AreaGeometry,
) -> bool {
    let CoordRef::Entity(target) = value else {
        return false;
    };
    cx.vertical(|cx| {
        let cells_on = target.cells.is_some();
        let toggled = cx.tab_button(
            ActionIconSpec::Glyph(glyph::SQUARES_FOUR),
            "Cells grid",
            cells_on,
        );
        if toggled {
            let (rows, cols) = geometry.grid;
            let whole = CellSelection::from_range(1, 1, rows as i32, cols as i32);
            target.cells = (!cells_on).then_some(whole);
        }
        let Some(cells) = &mut target.cells else {
            return toggled;
        };
        let mut rect = geometry.rect;
        let pick = cx.child_path(Segment::Field("pick-cells"));
        let canvas = AreaCanvas {
            on: geometry.on,
            grid: geometry.grid,
            cells: Some(cells),
            image: geometry.image.as_deref(),
            pick: PICKS_OVER_OTHER_APPS.then_some(Intent::Edited(pick)),
        };
        toggled | area_preview(cx, &mut rect, canvas, "Cell selection canvas")
    })
}

#[deny(clippy::wildcard_enum_match_arm)]
fn edit_value(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, field: FieldMut<'_>) -> bool {
    match field {
        FieldMut::Text(value) => variable_text(cx, spec, value, 0.0),
        FieldMut::Name(mut value) | FieldMut::Output(mut value, _) => {
            let mut text = value.as_str().to_string();
            let changed =
                widgets::singleline_bounded_frameless(cx.ui(), spec.label, &mut text, 0.0);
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
            let changed = widgets::singleline_bounded_frameless(ui, spec.label, &mut text, reserve);
            let picked = widgets::picker_slot(ui, &mut rest, spec.label, &text, &options, add);
            let picked = picked.or(made);
            let changed = changed || picked.is_some();
            if changed {
                value.set(picked.unwrap_or(text));
            }
            changed
        }
        FieldMut::Bool(value) => widgets::checkbox(cx.ui(), "", value, spec.label),
        FieldMut::OptionalBool(value) => cx.horizontal(|row| {
            let mut on = matches!(value, Some(true));
            let mut changed = widgets::checkbox(row.ui(), "", &mut on, spec.label);
            if changed {
                *value = Some(on);
            }
            let theme = row.theme();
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
        FieldMut::Value(value) | FieldMut::NumberExpr(value) => {
            let mut text = value.as_display();
            let changed = variable_text(cx, spec, &mut text, 0.0);
            if changed {
                *value = ScalarValue::parse_edit(&text);
            }
            changed
        }
        FieldMut::Point(value) => {
            let program = point_program(value);
            coord_edit(cx, spec, &value.to_wire(), program, |wire| {
                *value = CoordRef::parse(wire);
            })
        }
        FieldMut::Area(value) => {
            let program = area_program(value);
            coord_edit(cx, spec, &value.to_wire(), program, |wire| {
                *value = CoordRef::parse(wire);
            })
        }
        FieldMut::Color(value) => {
            let mut text = value.to_wire();
            let reserve = widgets::bare_icon_width(cx.ui()) * 2.0;
            let mut changed = variable_text(cx, spec, &mut text, reserve);
            if changed {
                *value = ColorSource::parse(&text);
            }
            let current = match value {
                ColorSource::Rgb(rgb) => Some(*rgb),
                ColorSource::Unset | ColorSource::Var(_) | ColorSource::Malformed(_) => None,
            };
            if let Some(picked) = widgets::color_slot(cx.ui(), spec.label, current) {
                *value = picked.into();
                changed = true;
            }
            let label = format!("Sample {} on screen", spec.label);
            if cx.icon_button(ActionIconSpec::Glyph(glyph::MAP_PIN), &label) {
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
            match widgets::picker_frameless(ui, &mut rest, spec.label, label, &options, None) {
                Some(wire) => value.set_wire(&wire),
                None => false,
            }
        }
        FieldMut::Key(value) => {
            let wire = recorded_key(cx, spec, value.as_str(), &key_options());
            let key = wire.and_then(|wire| Key::try_parse(&wire));
            if let Some(key) = key {
                *value = key;
            }
            key.is_some()
        }
        FieldMut::OptionalKey(value) => {
            let mut options = vec![RefOption::new("Not set", "")];
            options.extend(key_options());
            let current = value.map_or("", |k| k.as_str());
            let wire = recorded_key(cx, spec, current, &options);
            if let Some(wire) = &wire {
                *value = Key::try_parse(wire);
            }
            wire.is_some()
        }
        FieldMut::Keys(value) => key_list_edit(cx, spec, value),
        FieldMut::FixedColor(value) => fixed_color_edit(cx.ui(), spec, value),
        FieldMut::HexColor(value) => hex_edit(cx.ui(), spec.label, value),
        FieldMut::OneOf(value) => {
            let (alt_spec, alt_field) = value.chosen_mut();
            edit_value(cx, alt_spec, alt_field)
        }
        FieldMut::Rows(value) => rows_edit(cx, spec, value),
        FieldMut::Keyed(value) => keyed_edit(cx, spec, value),
        FieldMut::Nested(value) => {
            // A nested struct is a group: its fields sit in one
            // card under its label, which `generic_edit` titles as
            // the group heading (`layout.md`).
            card(cx, |cx| show_form_dyn(cx, value));
            false
        }
        FieldMut::Toggle(value) => {
            let mut on = value.on().is_some();
            let toggled = widgets::checkbox(cx.ui(), "", &mut on, spec.label);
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
    variable_text_response(cx, spec, text, reserve).changed()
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
        label,
        ask: Box::new(ask),
    })
}

/// A key's picker and its Record button: the wire text picked.
fn recorded_key(
    cx: &mut ShowCx<'_>,
    spec: &FieldSpec,
    current: &str,
    options: &[RefOption],
) -> Option<String> {
    let (ui, mut rest) = cx.split();
    let picked = ui
        .scope(|ui| {
            // In a pair that fills its columns the button stands at
            // the end, so the picker leaves it its room.
            let room = crate::layout::fill_width(ui) - widgets::bare_icon_width(ui);
            if room > 0.0 {
                ui.set_max_width(room);
            }
            widgets::picker_frameless(ui, &mut rest, spec.label, current, options, None)
        })
        .inner;
    if cx.record_button(&format!("Record {}", spec.label), true, "") {
        cx.intent(Intent::Edited(cx.child_path(Segment::Field("record"))));
    }
    picked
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
            let changed =
                widgets::singleline_bounded_frameless(cx.ui(), spec.label, &mut text, 0.0);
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
    changed = editor.changed();
    let label = format!("Pick {} on screen", spec.label);
    let pick = (pick_on_screen(cx), label.clone());
    let add = widgets::AddOption {
        label,
        ask: Box::new(move |_| Ok(pick.clone())),
    };
    {
        let (ui, mut rest) = cx.split();
        // What the box names now, typed or not, is what it pictures.
        if editor.contains_pointer() {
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
    label: &str,
    options: &[RefOption],
    add: Option<widgets::AddOption<'_>>,
    value: &mut Vec<ItemRef>,
) -> bool {
    let (ui, mut rest) = cx.split();
    let item_of = |option: &RefOption| ItemRef::parse(&option.wire);
    let holds = |option: &RefOption| value.contains(&item_of(option));
    let picked = widgets::grid_picker(ui, &mut rest, label, options, add, holds);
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

/// The items of `value` as icons, in the `groups` the app made of them. A
/// click on one of its own drops it (`fields.md`). Returns whether one was.
fn held_items(
    cx: &mut ShowCx<'_>,
    groups: &[crate::TargetGroup],
    value: &mut Vec<ItemRef>,
) -> bool {
    let known = cx.known_variables();
    let (ui, rest) = cx.split();
    let side = Size::GridCell.points();
    let mut changed = false;
    for group in groups {
        let clicked = widgets::icon_grid::target_group(
            ui,
            rest.textures,
            rest.theme,
            group,
            side,
            &known,
            Some(value),
        );
        if let Some(item) = clicked {
            value.retain(|held| *held != item);
            changed = true;
        }
    }
    changed
}

/// What adds to a field that holds items: its picker, and the entry box
/// for what is typed instead.
fn item_entry(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, value: &mut Vec<ItemRef>) -> bool {
    let mut changed = false;
    let names = cx.variable_names();
    let theme = cx.theme();
    cx.horizontal_wrapped(|cx| {
        let options = cx.ref_options(EntityKind::Of(ProgramEntityKind::Item));
        let kind = EntityKind::Of(ProgramEntityKind::Item);
        let held = value.iter().rev().find_map(|held| match held {
            ItemRef::Item(target) => Some(target.item.program.as_str()),
            ItemRef::Var(_) | ItemRef::Malformed(_) => None,
        });
        let add = make_option(cx, kind, held);
        changed = item_picker(cx, spec.label, &options, add, value);
        if let Some(made) = take_made(cx) {
            value.push(ItemRef::parse(&made));
            changed = true;
        }
        let label = format!("{} by name", spec.label);
        let parse = |typed: &str| (!typed.is_empty()).then(|| ItemRef::parse(typed));
        changed |= widgets::pair_frame(cx.ui(), theme, |ui| {
            let variables = widgets::Variables {
                names: &names,
                theme,
            };
            let items: Vec<String> = options.iter().map(|option| option.wire.clone()).collect();
            let offers = widgets::Offers::Items(variables, &items);
            let hint = "Add item or {variable}\u{2026}";
            widgets::list_entry(ui, &label, hint, value, offers, parse, ItemRef::eq)
        })
        .inner;
    });
    changed
}

fn key_list_edit(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, value: &mut Vec<Key>) -> bool {
    let mut changed = false;
    let mut remove_at = None;
    let mut record = false;
    {
        let (ui, mut rest) = cx.split();
        widgets::keys_row(ui, |ui| {
            for (index, key) in value.iter().enumerate() {
                let row_label = format!("{} {}", spec.label, index + 1);
                if widgets::key_pair(ui, rest.theme, &row_label, key.as_str()) {
                    remove_at = Some(index);
                }
            }
            let options = key_options();
            if let Some(wire) = widgets::picker(ui, &mut rest, spec.label, "", &options, None) {
                if let Some(key) = Key::try_parse(&wire) {
                    value.push(key);
                    changed = true;
                }
            }
            record = widgets::record_button(ui, &format!("Record {}", spec.label), true, "");
        });
    }
    if let Some(index) = remove_at {
        value.remove(index);
        changed = true;
    }
    if record {
        cx.intent(Intent::Edited(cx.child_path(Segment::Field("record"))));
    }
    changed
}

/// A colour's text and its picker. Text that is no colour stays as typed.
fn hex_edit(ui: &mut egui::Ui, label: &str, text: &mut String) -> bool {
    let reserve = widgets::bare_icon_width(ui);
    let typed = widgets::singleline_bounded_frameless(ui, label, text, reserve);
    let picked = widgets::color_slot(ui, label, Rgb::parse(text));
    if let Some(picked) = picked {
        *text = picked.to_string();
    }
    typed || picked.is_some()
}

fn fixed_color_edit(ui: &mut egui::Ui, spec: &'static FieldSpec, value: &mut Option<Rgb>) -> bool {
    let before = *value;
    crate::layout::centred_row(ui, |ui| {
        let mut on = value.is_some();
        if widgets::checkbox(ui, "", &mut on, spec.label) {
            *value = on.then_some(Rgb::WHITE);
        }
        if let Some(rgb) = value {
            let mut text = rgb.to_wire();
            if hex_edit(ui, spec.label, &mut text) {
                *rgb = Rgb::parse(&text).unwrap_or(*rgb);
            }
        } else {
            *value = widgets::color_slot(ui, spec.label, None);
        }
    });
    *value != before
}

fn rows_edit(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, value: &mut dyn RowList) -> bool {
    let mut changed = false;
    let mut remove_at = None;
    for index in 0..value.len() {
        scoped(cx, Segment::Index(index), |cx| {
            cx.horizontal(|row| {
                let theme = row.theme();
                if widgets::icon_button_kind(
                    row.ui(),
                    &ActionIconSpec::Glyph(glyph::TRASH),
                    &format!("Remove {} {}", spec.label, index + 1),
                    widgets::ButtonKind::Danger,
                    theme,
                    true,
                    "",
                ) {
                    remove_at = Some(index);
                }
                // The fields wrap beside the button, not under it.
                row.horizontal_wrapped(|cx| show_form_dyn(cx, value.row_mut(index)));
            });
        });
    }
    if let Some(index) = remove_at {
        value.remove(index);
        changed = true;
    }
    changed
}

fn keyed_edit(cx: &mut ShowCx<'_>, _spec: &'static FieldSpec, value: &mut dyn KeyedRows) -> bool {
    for index in 0..value.len() {
        let key = value.key(index);
        cx.text(&key);
        scoped(cx, Segment::Index(index), |cx| {
            show_form_dyn(cx, value.row_mut(index));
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
    let picked = widgets::picker_frameless(ui, &mut rest, spec.label, &current, &options, None);
    let monitor = picked.and_then(|wire| {
        let mut slots = monitors.iter().map(|monitor| monitor.slot);
        slots.find(|slot| slot.get().to_string() == wire)
    });
    match monitor {
        Some(monitor) => std::mem::replace(value, monitor) != monitor,
        None => false,
    }
}

fn key_options() -> Vec<RefOption> {
    Key::ALL
        .iter()
        .map(|key| RefOption::new(key.as_str(), key.as_str()))
        .collect()
}

/// Paint `program`'s saved process icon at the one icon size,
/// when the app derived one and it decodes (`fields.md`).
fn paint_program_icon(
    ui: &mut egui::Ui,
    textures: &mut crate::widgets::texture::TextureStore,
    cx: &dyn crate::ViewCx,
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
