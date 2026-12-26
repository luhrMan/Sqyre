//! The form walk (I15, I21): a saved type's `Visit` table rendered
//! field by field, one exhaustive match over the kind-carrying
//! [`FieldMut`]. Ignored fields are hidden (checked against the
//! type's own `Unused` rule before any() editing); advanced fields
//! gather in one Advanced block; every edit emits `Edited`.

use std::collections::HashSet;
use std::num::NonZeroU32;

use sqyre_domain::{
    kind, Action, Bounded, CellSelection, ColorSource, CoordRef, Count, EntityKind, FieldKind,
    FieldMut, FieldSpec, Key, KeyedRows, MonitorSlot, NameKey, NumberMut, ProgramEntityKind, Rgb,
    RowList, ScalarValue, TagFilter, TagName, Visit,
};
use sqyre_ports::Monitor;
use sqyre_theme::Size;

use crate::intent::Intent;
use crate::layout::{FieldColumns, FieldSpan};
use crate::path::Segment;
use crate::problem::ProblemMark;
use crate::shell::to_egui_color;
use crate::view::{RefOption, ShowCx};
use crate::widgets::coord::{area_preview, AreaCanvas, AreaGeometry, RecordedOn};
use crate::widgets::icon::{glyph, ActionIconSpec};
use crate::widgets::{self, Choice};

impl ShowCx<'_> {
    /// Render a saved value's fields as a form, editing it in place.
    pub fn form(&mut self, value: &mut dyn Visit) {
        show_form_dyn(self, value);
    }

    /// Render only the non-advanced fields (the Settings page's
    /// basic panel; advanced fields gather on the right).
    pub fn form_basic(&mut self, value: &mut dyn Visit) {
        show_form_filtered(self, value, false);
    }

    /// Render only the advanced fields (the Settings page's right
    /// panel), without the collapsing wrapper `form` gives them.
    pub fn form_advanced(&mut self, value: &mut dyn Visit) {
        show_form_filtered(self, value, true);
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
        form_pair(self, label, help, None, edit)
    }

    /// The cells of the search area `value` names (the walk's cell
    /// grid), under its own path `segment`; nothing for one that is not
    /// known. Returns whether they changed.
    pub fn cells_field(
        &mut self,
        segment: Segment,
        value: &mut CoordRef<kind::SearchArea>,
    ) -> bool {
        let Some(geometry) = self.area_geometry(value) else {
            return false;
        };
        scoped(self, segment, |cx| cells_edit(cx, value, &geometry))
    }

    /// A key choice by name (the walk's Key picker), shown inside a
    /// [`Self::field_pair`]: the chosen key's wire name, when one was
    /// picked this frame.
    pub fn key_choice(&mut self, label: &str, current: &str) -> Option<String> {
        let options = key_options();
        let (ui, rest) = self.split();
        widgets::picker_frameless(ui, rest.textures, rest.theme, label, current, &options)
    }

    /// A field's pair choosing among `options`, showing `current`: the
    /// chosen one's wire text, when one was picked this frame.
    pub fn choice(
        &mut self,
        label: &str,
        current: &str,
        options: &[crate::RefOption],
    ) -> Option<String> {
        self.field_pair(label, "", |cx| {
            let (ui, rest) = cx.split();
            widgets::picker_frameless(ui, rest.textures, rest.theme, label, current, options)
        })
    }

    /// [`Self::choice`] among the references of `kind` (the pickers'
    /// options `ViewCx` derived).
    pub fn ref_choice(
        &mut self,
        label: &str,
        current: &str,
        kind: sqyre_domain::EntityKind,
    ) -> Option<String> {
        let options = self.ref_options(kind);
        self.choice(label, current, &options)
    }

    /// Render only `section` of a saved value's form (a button's
    /// popup holds one section, `shell.md`).
    pub fn form_section(&mut self, value: &mut dyn Visit, section: &str) {
        let ignored = ignored_keys(value);
        show_section(self, value, &ignored, section, false);
    }

    /// Render one macro action: its flags, then its kind's fields.
    pub fn action_form(&mut self, action: &mut Action) {
        show_action_form(self, action);
    }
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
    show_form_filtered(cx, value, false);
    let ignored = ignored_keys(value);
    let mut has_advanced = false;
    value.visit(&mut |spec, _| has_advanced |= is_shown(spec, &ignored, true));
    if has_advanced {
        let path = cx.path().clone();
        let (ui, mut rest) = cx.split();
        ui.collapsing("Advanced", |ui| {
            show_form_filtered(&mut rest.at(ui, path), value, true);
        });
    }
}

/// One side of the basic/advanced split: its fields, each section
/// (`layout.md`) in one card under its title, in the order the
/// sections first appear.
fn show_form_filtered(cx: &mut ShowCx<'_>, value: &mut dyn Visit, advanced: bool) {
    let ignored = ignored_keys(value);
    let mut sections: Vec<&'static str> = Vec::new();
    value.visit(&mut |spec, _| {
        if is_shown(spec, &ignored, advanced) && !sections.contains(&spec.section) {
            sections.push(spec.section);
        }
    });
    for section in sections {
        show_section(cx, value, &ignored, section, advanced);
    }
}

/// The longest text a monitor's field shows (see [`monitor_edit`]).
const WIDEST_MONITOR: &str = "Monitor 10 (not connected)";

/// How much of a form's width `field` takes (`layout.md`): one with a
/// short value as many columns as hold the widest it gets, and the
/// problem mark it has; one whose value may be long, or which shows
/// more below itself, the whole row.
#[deny(clippy::wildcard_enum_match_arm)]
fn field_span(
    ui: &egui::Ui,
    spec: &FieldSpec,
    field: &FieldMut<'_>,
    problem: Option<&ProblemMark>,
) -> FieldSpan {
    use widgets::{choice_width, number_width, pair_width};

    let mark = widgets::problem_mark::problem_mark_width(ui, problem);
    let text = Size::EditorMin.points();
    let toggle = widgets::toggle_width(ui);
    // An optional number's checkbox, and the gap after it.
    let set_toggle = toggle + ui.spacing().item_spacing.x;
    let number = |ui, value: &NumberMut<'_>, range| {
        let number = number_width(ui, spec, value.get(), range);
        let before = match value {
            NumberMut::Int(_)
            | NumberMut::Float(_)
            | NumberMut::Byte(_)
            | NumberMut::Positive(_) => 0.0,
            NumberMut::OptionalPositive(_) | NumberMut::OptionalFloat(_) => set_toggle,
        };
        pair_width(ui, before + number, 0) + mark
    };
    let width = match field {
        // No check is about a yes or no.
        FieldMut::Bool(_) => pair_width(ui, toggle, 0),
        FieldMut::OptionalBool(_) => pair_width(ui, toggle, 1),
        FieldMut::Number(value) => number(ui, value, None),
        FieldMut::Bounded(value, range) => number(ui, value, Some(range)),
        FieldMut::Positive(value) => {
            let value = Some(f64::from(value.get()));
            pair_width(ui, number_width(ui, spec, value, None), 0) + mark
        }
        FieldMut::OptionalPositive(value) => {
            let value = value.map(|value| f64::from(value.get()));
            pair_width(ui, set_toggle + number_width(ui, spec, value, None), 0) + mark
        }
        // Text gives way to the mark, and scrolls.
        FieldMut::NumberExpr(_) | FieldMut::Count(_) => pair_width(ui, text, 0),
        FieldMut::Color(_) | FieldMut::FixedColor(_) => pair_width(ui, text, 1),
        FieldMut::Key(_) | FieldMut::OptionalKey(_) => {
            let names = Key::ALL.iter().map(|key| key.as_str());
            pair_width(ui, choice_width(ui, names), 1) + mark
        }
        FieldMut::Monitor(_) => {
            pair_width(ui, choice_width(ui, [WIDEST_MONITOR].into_iter()), 0) + mark
        }
        FieldMut::Enum(value) => {
            let labels = value.choices().iter().map(|choice| choice.label);
            pair_width(ui, choice_width(ui, labels), 0) + mark
        }
        FieldMut::Text(_)
        | FieldMut::Name(_)
        | FieldMut::Output(..)
        | FieldMut::Value(_)
        | FieldMut::Ref(..)
        | FieldMut::Point(_)
        | FieldMut::Area(_)
        | FieldMut::ItemRefs(_)
        | FieldMut::Keys(_)
        | FieldMut::Tags(_)
        | FieldMut::TagFilters(_)
        | FieldMut::Rows(_)
        | FieldMut::Keyed(_)
        | FieldMut::Nested(_)
        | FieldMut::OneOf(_)
        | FieldMut::Toggle(_)
        | FieldMut::Action(_)
        | FieldMut::Actions(_) => return FieldSpan::Row,
    };
    FieldSpan::holding(ui, width)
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
        value.visit_mut(&mut |spec, field| {
            if spec.section == section && is_shown(spec, ignored, advanced) {
                let path = cx.path().clone();
                let (ui, mut rest) = cx.split();
                let at = path.child(Segment::Field(spec.key));
                let problem = ProblemMark::of(&rest.cx.problems_at(&at));
                let span = field_span(ui, spec, &field, problem.as_ref());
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

/// One action's form: Disabled, the Else toggle when the kind has an
/// Else branch, then the kind's own fields.
fn show_action_form(cx: &mut ShowCx<'_>, action: &mut Action) {
    flag_edit(cx, "disabled", "Disabled", &mut action.flags.disabled);
    if action.has_else() {
        // Enabling the branch reads "Add else" while it is
        // hidden (`action-tree.md`).
        let mut on = action.else_folder_visible();
        let label = if on { "Else" } else { "Add else" };
        if flag_edit(cx, "elseenabled", label, &mut on) {
            if on {
                action.enable_else_folder();
            } else {
                action.disable_else_folder();
            }
        }
    }
    show_form_dyn(cx, &mut action.kind);
}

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
fn field_mark(row: &mut ShowCx<'_>, text: &str, help: &str) {
    let response = widgets::icon::field_icon(row.ui(), text);
    let mut tip = text.to_string();
    if !help.is_empty() {
        tip.push_str("\n\n");
        tip.push_str(help);
    }
    crate::surface::tip(row.ui(), &response, tip);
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
        field @ (FieldMut::Keys(_)
        | FieldMut::ItemRefs(_)
        | FieldMut::Rows(_)
        | FieldMut::Keyed(_)
        | FieldMut::Action(_)) => cx.horizontal(|row| {
            // The field's icon stands beside its first pair, its
            // problem mark between them.
            let path = row.path().clone();
            let (ui, mut rest) = row.split();
            let theme = rest.theme;
            let height = widgets::pair_height(ui, theme);
            ui.allocate_ui(egui::vec2(0.0, height), |ui| {
                let mut lead = rest.at(ui, path);
                field_mark(&mut lead, spec.label, spec.help);
                if let Some(problem) = problem {
                    widgets::problem_mark::problem_mark(lead.ui(), theme, problem);
                }
            });
            edit_value(row, spec, field)
        }),
        FieldMut::Tags(value) => tags_edit(cx, spec.label, spec.help, problem, value),
        FieldMut::TagFilters(value) => tag_filters_edit(cx, spec, problem, value),
        field => form_pair(cx, spec.label, spec.help, problem, |row| {
            edit_value(row, spec, field)
        }),
    })
}

/// A list shown as pills (`fields.md`): its entry box in the
/// field's pair, then its pills, wrapping.
fn pill_list_edit<T: PartialEq>(
    cx: &mut ShowCx<'_>,
    label: &str,
    help: &str,
    problem: Option<&ProblemMark>,
    value: &mut Vec<T>,
    parse: impl Fn(&str) -> Option<T>,
    spell: impl Fn(&T) -> &str,
) -> bool {
    cx.horizontal_wrapped(|row| {
        let theme = row.theme();
        let added = form_pair(row, label, help, problem, |row| {
            widgets::list_entry(row.ui(), label, value, parse)
        });
        widgets::pill::removable_pills(row.ui(), theme, value, spell) || added
    })
}

/// A field that holds tags.
pub(crate) fn tags_edit(
    cx: &mut ShowCx<'_>,
    label: &str,
    help: &str,
    problem: Option<&ProblemMark>,
    value: &mut Vec<TagName>,
) -> bool {
    let parse = |part: &str| Some(TagName::new(part)).filter(|tag| !tag.key().is_empty());
    pill_list_edit(cx, label, help, problem, value, parse, TagName::as_str)
}

/// A field that holds `+tag` / `-tag` filters.
fn tag_filters_edit(
    cx: &mut ShowCx<'_>,
    spec: &'static FieldSpec,
    problem: Option<&ProblemMark>,
    value: &mut Vec<TagFilter>,
) -> bool {
    let parse = |part: &str| Some(TagFilter::new(part)).filter(|filter| !filter.is_blank());
    let spell = TagFilter::as_str;
    pill_list_edit(cx, spec.label, spec.help, problem, value, parse, spell)
}

/// One form field's bordered pair: the field icon, the pair's
/// separator, then `edit`; its problem mark stands after it.
fn form_pair<R>(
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
            field_mark(&mut row, label, help);
            widgets::pair_separator(row.ui(), theme);
            edit(&mut row)
        })
    })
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
/// `geometry`'s (`data-editor-forms.md`): the grid control, the button
/// that picks them on the desktop, and the canvas while some are chosen.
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
        let toggled = cx.horizontal(|cx| {
            let toggled = cx.tab_button(
                ActionIconSpec::Glyph(glyph::SQUARES_FOUR),
                "Cells grid",
                cells_on,
            );
            if PICKS_OVER_OTHER_APPS
                && cx.icon_button(
                    ActionIconSpec::Glyph(glyph::MAP_PIN),
                    "Pick cells on screen",
                )
            {
                cx.intent(Intent::Edited(cx.child_path(Segment::Field("pick-cells"))));
            }
            toggled
        });
        if toggled {
            let (rows, cols) = geometry.grid;
            let whole = CellSelection::from_range(1, 1, rows as i32, cols as i32);
            target.cells = (!cells_on).then_some(whole);
        }
        let Some(cells) = &mut target.cells else {
            return toggled;
        };
        let mut rect = geometry.rect;
        let canvas = AreaCanvas {
            on: RecordedOn {
                monitor: geometry.monitor,
                monitor_size: geometry.monitor_size,
                scale: geometry.scale,
            },
            grid: geometry.grid,
            cells: Some(cells),
            image: geometry.image.as_deref(),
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
            // The picker is this field's selected part: it shows
            // in the right panel where its depth puts it
            // (`shell.md`), opened by the row's picker button;
            // the text itself stays editable here. Editor and
            // picker are one bordered pair (`layout.md`).
            let mut text = value.as_str().to_string();
            // A program reference leads its editor with that
            // program's saved icon when it has one (`fields.md`).
            let program = (kind == EntityKind::Program)
                .then(|| NameKey::of(text.trim()))
                .filter(|key| !key.is_empty());
            let changed;
            let open;
            {
                let (ui, rest) = cx.split();
                if let Some(program) = &program {
                    paint_program_icon(ui, rest.textures, rest.cx, program);
                }
                let reserve = widgets::bare_icon_width(ui);
                changed = widgets::singleline_bounded_frameless(ui, spec.label, &mut text, reserve);
                open = widgets::icon_button(
                    ui,
                    &ActionIconSpec::Glyph(glyph::MAGNIFYING_GLASS),
                    spec.label,
                );
            }
            if open {
                cx.intent(Intent::Open(cx.path().clone()));
            }
            if changed {
                value.set(text);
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
            let reserve = widgets::bare_icon_width(cx.ui());
            let changed = variable_text(cx, spec, &mut text, reserve);
            pick_button(cx, "Sample", spec);
            if changed {
                *value = ColorSource::parse(&text);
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
        FieldMut::ItemRefs(value) => item_refs_edit(cx, spec, value),
        FieldMut::Tags(value) => tags_edit(cx, spec.label, spec.help, None, value),
        FieldMut::TagFilters(value) => tag_filters_edit(cx, spec, None, value),
        FieldMut::Enum(value) => {
            let choices: Vec<Choice> = value
                .choices()
                .iter()
                .map(|choice| Choice {
                    wire: choice.wire,
                    label: choice.label,
                })
                .collect();
            match widgets::combo(cx.ui(), spec.label, value.label(), &choices) {
                Some(wire) => value.set_wire(wire),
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
    let known = cx.variable_names();
    widgets::singleline_bounded_frameless_with_var_completion(
        cx.ui(),
        spec.label,
        text,
        reserve,
        &known,
    )
}

/// The button that takes a field's value from the screen.
fn pick_button(cx: &mut ShowCx<'_>, verb: &str, spec: &FieldSpec) {
    let label = format!("{verb} {} on screen", spec.label);
    if cx.icon_button(ActionIconSpec::Glyph(glyph::MAP_PIN), &label) {
        cx.intent(Intent::Edited(cx.child_path(Segment::Field("pick-screen"))));
    }
}

/// A key's picker and its Record button: the wire text picked.
fn recorded_key(
    cx: &mut ShowCx<'_>,
    spec: &FieldSpec,
    current: &str,
    options: &[RefOption],
) -> Option<String> {
    let (ui, rest) = cx.split();
    let picked = ui
        .scope(|ui| {
            // In a pair that fills its columns the button stands at
            // the end, so the picker leaves it its room.
            let room = crate::layout::fill_width(ui) - widgets::bare_icon_width(ui);
            if room > 0.0 {
                ui.set_max_width(room);
            }
            widgets::picker_frameless(ui, rest.textures, rest.theme, spec.label, current, options)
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
    let kind = match spec.kind {
        sqyre_domain::FieldKind::Coord(kind) => sqyre_domain::EntityKind::Of(kind),
        _ => {
            let changed =
                widgets::singleline_bounded_frameless(cx.ui(), spec.label, &mut text, 0.0);
            if changed {
                set(&text);
            }
            return changed;
        }
    };
    let options = cx.ref_options(kind);
    let mut changed;
    let slot;
    {
        let (ui, rest) = cx.split();
        // A reference into a program leads its editor
        // with that program's saved icon (`fields.md`).
        if let Some(program) = &program {
            paint_program_icon(ui, rest.textures, rest.cx, program);
        }
        let reserve = widgets::bare_icon_width(ui) * 2.0;
        changed = widgets::singleline_bounded_frameless(ui, spec.label, &mut text, reserve);
        slot = widgets::picker_slot(ui, rest.textures, rest.theme, spec.label, &options);
    }
    pick_button(cx, "Pick", spec);
    if let Some(wire) = slot.hovered {
        cx.intent(Intent::Preview(kind, wire));
    }
    if let Some(wire) = slot.picked {
        set(&wire);
        changed = true;
    } else if changed {
        set(&text);
    }
    changed
}

fn item_refs_edit(
    cx: &mut ShowCx<'_>,
    spec: &'static FieldSpec,
    value: &mut Vec<sqyre_domain::ItemRef>,
) -> bool {
    let mut changed = false;
    let mut remove_at = None;
    let looks = cx.target_looks();
    let include_tint = to_egui_color(cx.theme().palette().run_start);
    let exclude_tint = to_egui_color(cx.theme().palette().run_stop);
    cx.vertical(|cx| {
        for (index, item) in value.iter_mut().enumerate() {
            let row_label = format!("{} {}", spec.label, index + 1);
            let mut text = item.to_wire();
            // Each picked row tinted by whether a filter includes
            // or excludes its item (`action-tree.md`).
            let look = looks.get(index).cloned().unwrap_or_default();
            let tint = match look.tint {
                crate::TargetTint::Include => Some(include_tint),
                crate::TargetTint::Exclude => Some(exclude_tint),
                crate::TargetTint::None => None,
            };
            {
                let (ui, rest) = cx.split();
                widgets::pair_frame(ui, rest.theme, |ui| {
                    crate::layout::centred_row(ui, |ui| {
                        // An item reference leads its editor with
                        // the item's saved icon (`fields.md`).
                        if let Some(bytes) = &look.saved_icon {
                            paint_saved_icon(ui, rest.textures, bytes);
                        }
                        let reserve = widgets::bare_icon_width(ui);
                        let edited = match tint {
                            Some(color) => widgets::singleline_bounded_frameless_tinted(
                                ui, &row_label, &mut text, reserve, color,
                            ),
                            None => widgets::singleline_bounded_frameless(
                                ui, &row_label, &mut text, reserve,
                            ),
                        };
                        if edited {
                            *item = sqyre_domain::ItemRef::parse(&text);
                            changed = true;
                        }
                        if widgets::icon_button_kind(
                            ui,
                            &ActionIconSpec::Glyph(glyph::TRASH),
                            &format!("Remove {row_label}"),
                            widgets::ButtonKind::Danger,
                            rest.theme,
                            true,
                            "",
                        ) {
                            remove_at = Some(index);
                        }
                    });
                });
            }
        }
        if let Some(index) = remove_at {
            value.remove(index);
            changed = true;
        }
        let options = cx.ref_options(sqyre_domain::EntityKind::Of(ProgramEntityKind::Item));
        let (ui, rest) = cx.split();
        let item_of = |option: &RefOption| sqyre_domain::ItemRef::parse(&option.wire);
        let picked = widgets::grid_picker(
            ui,
            rest.textures,
            rest.theme,
            spec.label,
            &options,
            |option| value.contains(&item_of(option)),
        );
        if let Some(item) = picked.map(item_of) {
            if value.contains(&item) {
                value.retain(|held| *held != item);
            } else {
                value.push(item);
            }
            changed = true;
        }
    });
    changed
}

fn key_list_edit(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, value: &mut Vec<Key>) -> bool {
    let mut changed = false;
    let mut remove_at = None;
    let mut record = false;
    {
        let (ui, rest) = cx.split();
        widgets::keys_row(ui, |ui| {
            for (index, key) in value.iter().enumerate() {
                let row_label = format!("{} {}", spec.label, index + 1);
                if widgets::key_pair(ui, rest.theme, &row_label, key.as_str()) {
                    remove_at = Some(index);
                }
            }
            let options = key_options();
            if let Some(wire) =
                widgets::picker(ui, rest.textures, rest.theme, spec.label, "", &options)
            {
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

fn fixed_color_edit(ui: &mut egui::Ui, spec: &'static FieldSpec, value: &mut Option<Rgb>) -> bool {
    let mut changed = false;
    crate::layout::centred_row(ui, |ui| {
        let mut on = value.is_some();
        if widgets::checkbox(ui, "", &mut on, spec.label) {
            *value = on.then_some(Rgb::WHITE);
            changed = true;
        }
        if let Some(rgb) = value.as_mut() {
            let mut text = rgb.to_wire();
            if widgets::singleline_bounded_frameless(ui, spec.label, &mut text, 0.0) {
                if let Some(parsed) = Rgb::parse(&text) {
                    *rgb = parsed;
                    changed = true;
                }
            }
        }
    });
    changed
}

fn rows_edit(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, value: &mut dyn RowList) -> bool {
    let mut changed = false;
    let mut remove_at = None;
    for index in 0..value.len() {
        scoped(cx, Segment::Index(index), |cx| {
            if cx.horizontal(|row| {
                let theme = row.theme();
                widgets::icon_button_kind(
                    row.ui(),
                    &ActionIconSpec::Glyph(glyph::TRASH),
                    &format!("Remove {} {}", spec.label, index + 1),
                    widgets::ButtonKind::Danger,
                    theme,
                    true,
                    "",
                )
            }) {
                remove_at = Some(index);
            }
            show_form_dyn(cx, value.row_mut(index));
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
    let (ui, rest) = cx.split();
    let picked = widgets::picker_frameless(
        ui,
        rest.textures,
        rest.theme,
        spec.label,
        &current,
        &options,
    );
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
