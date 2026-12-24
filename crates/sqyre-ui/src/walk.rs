//! The form walk (I15, I21): a saved type's `Visit` table rendered
//! field by field, one exhaustive match over the kind-carrying
//! [`FieldMut`]. Ignored fields are hidden (checked against the
//! type's own `Unused` rule before any() editing); advanced fields
//! gather in one Advanced block; every edit emits `Edited`.

use std::collections::HashSet;
use std::num::NonZeroU32;

use sqyre_domain::{
    kind, Action, Bounded, ColorSource, CoordRef, Count, EntityKind, FieldKind, FieldMut,
    FieldSpec, Key, KeyedRows, NameKey, NumberMut, ProgramEntityKind, Rgb, RowList, ScalarValue,
    TagFilter, TagName, Visit,
};

use crate::intent::Intent;
use crate::path::Segment;
use crate::shell::to_egui_color;
use crate::surface;
use crate::view::{RefOption, ShowCx};
use crate::widgets::icon::{glyph, ButtonIcon};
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
        form_pair(self, label, help, &[], edit)
    }

    /// A key choice by name (the walk's Key picker), shown inside a
    /// [`Self::field_pair`]: the chosen key's wire name, when one was
    /// picked this frame.
    pub fn key_choice(&mut self, label: &str, current: &str) -> Option<String> {
        let options = key_options();
        let (ui, _cx, _intents, _theme, _place, textures) = self.parts();
        widgets::picker_frameless(ui, textures, label, current, &options)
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
            let (ui, _cx, _intents, _theme, _place, textures) = cx.parts();
            widgets::picker_frameless(ui, textures, label, current, options)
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
    let (ui, view_cx, intents, theme, place, textures) = cx.parts();
    ui.push_id(path.clone(), |ui| {
        let mut inner = ShowCx::new_for_walk(ui, path, view_cx, intents, theme, place, textures);
        f(&mut inner)
    })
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
        let (ui, view_cx, intents, theme, place, textures) = cx.parts();
        ui.collapsing("Advanced", |ui| {
            let mut inner =
                ShowCx::new_for_walk(ui, path, view_cx, intents, theme, place, textures);
            show_form_filtered(&mut inner, value, true);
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

/// One section's fields in a card under its title, or bare when they
/// are in none.
fn show_section(
    cx: &mut ShowCx<'_>,
    value: &mut dyn Visit,
    ignored: &HashSet<&'static str>,
    section: &str,
    advanced: bool,
) {
    let mut fields = |cx: &mut ShowCx<'_>| {
        value.visit_mut(&mut |spec, field| {
            if spec.section == section && is_shown(spec, ignored, advanced) {
                edit_field(cx, spec, field);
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
    let (ui, view_cx, intents, theme, place, textures) = cx.parts();
    widgets::card::card(ui, theme, |ui| {
        f(&mut ShowCx::new_for_walk(
            ui, path, view_cx, intents, theme, place, textures,
        ));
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
        form_pair(cx, label, "", &[], |row| {
            widgets::checkbox(row.ui(), "", on, label)
        })
    });
    if toggled {
        cx.intent(Intent::Edited(cx.child_path(Segment::Field(key))));
    }
    toggled
}

/// The field's icon (`layout.md`): the field name is its
/// accessible name and tooltip, with help and problems on the
/// same tip. A problem mark paints on the icon.
fn field_mark(
    row: &mut ShowCx<'_>,
    text: &str,
    help: &str,
    problems: &[crate::Problem],
) -> egui::Response {
    let response = widgets::icon::field_icon(row.ui(), text);
    if !problems.is_empty() {
        let danger = to_egui_color(row.theme().palette().danger);
        let rect = response.rect;
        let ui = row.ui();
        let font = egui::TextStyle::Small.resolve(ui.style());
        let pen = widgets::drawn::Pen::new(ui.painter());
        let mark = pen.layout_no_wrap("\u{26a0}".to_string(), font, danger);
        pen.galley(
            egui::pos2(rect.max.x - mark.size().x, rect.min.y),
            mark,
            danger,
        );
    }
    let joined = problems
        .iter()
        .map(|p| p.message.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let mut tip = text.to_string();
    if !help.is_empty() {
        tip.push_str("\n\n");
        tip.push_str(help);
    }
    if !joined.is_empty() {
        tip.push_str("\n\n");
        tip.push_str(&joined);
    }
    surface::Surface::tooltip(&response).show(row.ui(), |ui| {
        ui.label(tip);
    });
    response
}

fn label_and_mark(
    row: &mut ShowCx<'_>,
    spec: &'static FieldSpec,
    problems: &[crate::Problem],
    group: bool,
) {
    if group {
        // A nested struct's label titles its group (`layout.md`):
        // bold small above its card, not a plain field label.
        let theme = row.theme();
        let label = widgets::heading::group_heading(row.ui(), theme, spec.label);
        if !spec.help.is_empty() {
            let help = spec.help;
            surface::Surface::tooltip(&label).show(row.ui(), |ui| {
                ui.label(help);
            });
        }
        if !problems.is_empty() {
            let danger = to_egui_color(row.theme().palette().danger);
            let joined = problems
                .iter()
                .map(|p| p.message.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let mark = row.ui().colored_label(danger, "\u{26a0}");
            surface::Surface::tooltip(&mark).show(row.ui(), |ui| {
                ui.label(&joined);
            });
        }
        return;
    }
    field_mark(row, spec.label, spec.help, problems);
}

/// The generic field row: the field icon inside its pair, then
/// the walk's editor. A nested group keeps its text heading.
fn generic_edit(
    cx: &mut ShowCx<'_>,
    spec: &'static FieldSpec,
    problems: &[crate::Problem],
    field: FieldMut<'_>,
) -> bool {
    scoped(cx, Segment::Field(spec.key), |cx| match field {
        FieldMut::Nested(value) => {
            label_and_mark(cx, spec, problems, true);
            edit_value(cx, spec, FieldMut::Nested(value))
        }
        FieldMut::Toggle(value) => {
            let changed = form_pair(cx, spec.label, spec.help, problems, |row| {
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
            // The field's icon stands beside its first pair.
            let path = row.path().clone();
            let (ui, view_cx, intents, theme, place, textures) = row.parts();
            let height = widgets::pair_height(ui, theme);
            ui.allocate_ui(egui::vec2(0.0, height), |ui| {
                let mut lead =
                    ShowCx::new_for_walk(ui, path, view_cx, intents, theme, place, textures);
                field_mark(&mut lead, spec.label, spec.help, problems);
            });
            edit_value(row, spec, field)
        }),
        FieldMut::Tags(value) => tags_edit(cx, spec.label, spec.help, problems, value),
        FieldMut::TagFilters(value) => tag_filters_edit(cx, spec, problems, value),
        field => form_pair(cx, spec.label, spec.help, problems, |row| {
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
    problems: &[crate::Problem],
    value: &mut Vec<T>,
    parse: impl Fn(&str) -> Option<T>,
    spell: impl Fn(&T) -> &str,
) -> bool {
    cx.horizontal_wrapped(|row| {
        let theme = row.theme();
        let added = form_pair(row, label, help, problems, |row| {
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
    problems: &[crate::Problem],
    value: &mut Vec<TagName>,
) -> bool {
    let parse = |part: &str| Some(TagName::new(part)).filter(|tag| !tag.key().is_empty());
    pill_list_edit(cx, label, help, problems, value, parse, TagName::as_str)
}

/// A field that holds `+tag` / `-tag` filters.
fn tag_filters_edit(
    cx: &mut ShowCx<'_>,
    spec: &'static FieldSpec,
    problems: &[crate::Problem],
    value: &mut Vec<TagFilter>,
) -> bool {
    let parse = |part: &str| Some(TagFilter::new(part)).filter(|filter| !filter.is_blank());
    let spell = TagFilter::as_str;
    pill_list_edit(cx, spec.label, spec.help, problems, value, parse, spell)
}

/// One form field's bordered pair: the field icon, the pair's
/// separator, then `edit`.
fn form_pair<R>(
    cx: &mut ShowCx<'_>,
    label: &str,
    help: &str,
    problems: &[crate::Problem],
    edit: impl FnOnce(&mut ShowCx<'_>) -> R,
) -> R {
    let path = cx.path().clone();
    let (ui, view_cx, intents, theme, place, textures) = cx.parts();
    widgets::form_pair_frame(ui, theme, |ui| {
        crate::layout::centred_row(ui, |ui| {
            let mut row = ShowCx::new_for_walk(ui, path, view_cx, intents, theme, place, textures);
            field_mark(&mut row, label, help, problems);
            widgets::pair_separator(row.ui(), theme);
            edit(&mut row)
        })
    })
    .inner
}

/// Label, problem mark, and the one editor for a field. Emits
/// `Edited(path)` when the value changed.
#[deny(clippy::wildcard_enum_match_arm)]
fn edit_field(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, field: FieldMut<'_>) {
    let path = cx.child_path(Segment::Field(spec.key));
    let problems = cx.problems_at(&path);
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
                form_pair(cx, spec.label, spec.help, &problems, |row| {
                    coord_edit(row, spec, &value.to_wire(), program, |wire| {
                        *value = CoordRef::parse(wire);
                    })
                })
            });
            if let CoordRef::Entity(target) = &mut *value {
                changed |= scoped(cx, Segment::Field(spec.key), |cx| {
                    cx.vertical(|cx| {
                        let cells_on = target.cells.is_some();
                        let mut toggled = false;
                        if cx.tab_button(
                            ButtonIcon::Glyph(glyph::SQUARES_FOUR),
                            "Cells grid",
                            cells_on,
                        ) {
                            if cells_on {
                                target.cells = None;
                            } else {
                                target.cells = Some(sqyre_domain::CellSelection::from_range(
                                    1,
                                    1,
                                    geometry.grid.0 as i32,
                                    geometry.grid.1 as i32,
                                ));
                            }
                            toggled = true;
                        }
                        let mut canvas_changed = false;
                        if let Some(cells) = &mut target.cells {
                            let mut rect = geometry.rect;
                            let (ui, _view_cx, _intents, theme, _place, textures) = cx.parts();
                            canvas_changed = crate::widgets::coord::area_canvas(
                                ui,
                                textures,
                                theme,
                                &mut rect,
                                crate::widgets::coord::AreaCanvas {
                                    monitor_size: geometry.monitor_size,
                                    grid: geometry.grid,
                                    cells: Some(cells),
                                    image: geometry.image.as_ref().map(|v| v.as_slice()),
                                },
                                "Cell selection canvas",
                            );
                        }
                        toggled || canvas_changed
                    })
                });
            }
            changed
        }
        (field, None) => generic_edit(cx, spec, &problems, field),
        (field, Some(_geometry)) => generic_edit(cx, spec, &problems, field),
    };
    if changed {
        cx.intent(Intent::Edited(path));
    }
}

#[deny(clippy::wildcard_enum_match_arm)]
fn edit_value(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, field: FieldMut<'_>) -> bool {
    match field {
        FieldMut::Text(value) => {
            let known = cx.variable_names();
            widgets::singleline_bounded_frameless_with_var_completion(
                cx.ui(),
                spec.label,
                value,
                0.0,
                &known,
            )
        }
        FieldMut::Name(mut value) => {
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
                let (ui, view_cx, _intents, _theme, _place, textures) = cx.parts();
                if let Some(program) = &program {
                    paint_program_icon(ui, textures, view_cx, program);
                }
                let reserve = widgets::bare_icon_width(ui);
                changed = widgets::singleline_bounded_frameless(ui, spec.label, &mut text, reserve);
                open = widgets::icon_button(
                    ui,
                    &ButtonIcon::Glyph(glyph::MAGNIFYING_GLASS),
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
        FieldMut::Output(mut value, _) => {
            let mut text = value.as_str().to_string();
            let changed =
                widgets::singleline_bounded_frameless(cx.ui(), spec.label, &mut text, 0.0);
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
                    &ButtonIcon::Glyph(glyph::X),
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
        FieldMut::Value(value) | FieldMut::NumberExpr(value) => {
            let mut text = value.as_display();
            let known = cx.variable_names();
            let changed = widgets::singleline_bounded_frameless_with_var_completion(
                cx.ui(),
                spec.label,
                &mut text,
                0.0,
                &known,
            );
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
            let known = cx.variable_names();
            let changed;
            let pick;
            {
                let ui = cx.ui();
                let reserve = widgets::bare_icon_width(ui);
                changed = widgets::singleline_bounded_frameless_with_var_completion(
                    ui, spec.label, &mut text, reserve, &known,
                );
                pick = widgets::icon_button(
                    ui,
                    &ButtonIcon::Glyph(glyph::MAP_PIN),
                    &format!("Sample {} on screen", spec.label),
                );
            }
            if pick {
                cx.intent(Intent::Edited(cx.child_path(Segment::Field("pick-screen"))));
            }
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
            let known = cx.variable_names();
            let changed = widgets::singleline_bounded_frameless_with_var_completion(
                cx.ui(),
                spec.label,
                &mut text,
                0.0,
                &known,
            );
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
        FieldMut::Tags(value) => tags_edit(cx, spec.label, spec.help, &[], value),
        FieldMut::TagFilters(value) => tag_filters_edit(cx, spec, &[], value),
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
            let options = key_options();
            let mut changed = false;
            let record;
            {
                let (ui, _cx, _intents, _theme, _place, textures) = cx.parts();
                if let Some(wire) =
                    widgets::picker_frameless(ui, textures, spec.label, value.as_str(), &options)
                {
                    if let Some(key) = Key::try_parse(&wire) {
                        *value = key;
                        changed = true;
                    }
                }
                record = widgets::record_button(ui, &format!("Record {}", spec.label), true, "");
            }
            if record {
                cx.intent(Intent::Edited(cx.child_path(Segment::Field("record"))));
            }
            changed
        }
        FieldMut::OptionalKey(value) => {
            let mut options = vec![RefOption::new("Not set", "")];
            options.extend(key_options());
            let current = value.map_or("", |k| k.as_str());
            let mut changed = false;
            let record;
            {
                let (ui, _cx, _intents, _theme, _place, textures) = cx.parts();
                if let Some(wire) =
                    widgets::picker_frameless(ui, textures, spec.label, current, &options)
                {
                    *value = if wire.is_empty() {
                        None
                    } else {
                        Key::try_parse(&wire)
                    };
                    changed = true;
                }
                record = widgets::record_button(ui, &format!("Record {}", spec.label), true, "");
            }
            if record {
                cx.intent(Intent::Edited(cx.child_path(Segment::Field("record"))));
            }
            changed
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
    let pick;
    {
        let (ui, view_cx, _intents, _theme, _place, textures) = cx.parts();
        // A reference into a program leads its editor
        // with that program's saved icon (`fields.md`).
        if let Some(program) = &program {
            paint_program_icon(ui, textures, view_cx, program);
        }
        let reserve = widgets::bare_icon_width(ui) * 2.0;
        changed = widgets::singleline_bounded_frameless(ui, spec.label, &mut text, reserve);
        slot = widgets::picker_slot(ui, textures, spec.label, &options);
        pick = widgets::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::MAP_PIN),
            &format!("Pick {} on screen", spec.label),
        );
    }
    if let Some(wire) = slot.hovered {
        cx.intent(Intent::Preview(kind, wire));
    }
    if let Some(wire) = slot.picked {
        set(&wire);
        changed = true;
    } else if changed {
        set(&text);
    }
    if pick {
        cx.intent(Intent::Edited(cx.child_path(Segment::Field("pick-screen"))));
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
                let (ui, _cx, _intents, theme, _place, textures) = cx.parts();
                widgets::pair_frame(ui, theme, |ui| {
                    crate::layout::centred_row(ui, |ui| {
                        // An item reference leads its editor with
                        // the item's saved icon (`fields.md`).
                        if let Some(bytes) = &look.saved_icon {
                            paint_saved_icon(ui, textures, bytes);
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
                            &ButtonIcon::Glyph(glyph::TRASH),
                            &format!("Remove {row_label}"),
                            widgets::ButtonKind::Danger,
                            theme,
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
        let (ui, _cx, _intents, _theme, _place, textures) = cx.parts();
        if let Some(wire) = widgets::picker(ui, textures, spec.label, "", &options) {
            value.push(sqyre_domain::ItemRef::parse(&wire));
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
        let (ui, _cx, _intents, theme, _place, textures) = cx.parts();
        widgets::keys_row(ui, |ui| {
            for (index, key) in value.iter().enumerate() {
                let row_label = format!("{} {}", spec.label, index + 1);
                if widgets::key_pair(ui, theme, &row_label, key.as_str()) {
                    remove_at = Some(index);
                }
            }
            let options = key_options();
            if let Some(wire) = widgets::picker(ui, textures, spec.label, "", &options) {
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
                    &ButtonIcon::Glyph(glyph::TRASH),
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
    if let Some(tex) = textures.bytes(ui.ctx(), "saved-icon", bytes) {
        widgets::icon::texture_icon(ui, tex.id());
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
