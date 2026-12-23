//! The form walk (I15, I21): a saved type's `Visit` table rendered
//! field by field, one exhaustive match over the kind-carrying
//! [`FieldMut`]. Ignored fields are hidden (checked against the
//! type's own `Unused` rule before any() editing); advanced fields
//! gather in one Advanced block; every edit emits `Edited`.

use std::collections::HashSet;
use std::num::NonZeroU32;

use sqyre_domain::{
    kind, Action, Bounded, ColorSource, CoordRef, Count, EntityKind, FieldMut, FieldSpec, ItemRef,
    Key, KeyedRows, NameKey, ProgramEntityKind, Rgb, RowList, ScalarValue, TagFilter, TagName,
    Visit,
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

    /// A key choice by name (the walk's Key picker): the chosen
    /// key's wire name, when one was picked this frame.
    pub fn key_choice(&mut self, label: &str, current: &str) -> Option<String> {
        let options = key_options();
        let (ui, _cx, _intents, _theme, _place, textures) = self.parts();
        widgets::picker(ui, textures, label, current, &options)
    }

    /// A reference choice by kind (the pickers' options `ViewCx`
    /// derived): the chosen option's wire text, when one was picked
    /// this frame.
    pub fn ref_choice(
        &mut self,
        label: &str,
        current: &str,
        kind: sqyre_domain::EntityKind,
    ) -> Option<String> {
        let options = self.ref_options(kind);
        let (ui, _cx, _intents, _theme, _place, textures) = self.parts();
        widgets::picker(ui, textures, label, current, &options)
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

fn show_form_dyn(cx: &mut ShowCx<'_>, value: &mut dyn Visit) {
    let ignored = ignored_keys(value);
    let mut has_advanced = false;
    value.visit(&mut |spec, _| {
        if spec.advanced && !ignored.contains(spec.key) {
            has_advanced = true;
        }
    });
    value.visit_mut(&mut |spec, field| {
        if !ignored.contains(spec.key) && !spec.advanced {
            edit_field(cx, spec, field);
        }
    });
    if has_advanced {
        let path = cx.path().clone();
        let (ui, view_cx, intents, theme, place, textures) = cx.parts();
        ui.collapsing("Advanced", |ui| {
            let mut inner =
                ShowCx::new_for_walk(ui, path, view_cx, intents, theme, place, textures);
            value.visit_mut(&mut |spec, field| {
                if !ignored.contains(spec.key) && spec.advanced {
                    edit_field(&mut inner, spec, field);
                }
            });
        });
    }
}

/// One side of the basic/advanced split (the Settings page): the
/// fields whose `advanced` flag matches, in place, no wrapper.
fn show_form_filtered(cx: &mut ShowCx<'_>, value: &mut dyn Visit, advanced: bool) {
    let ignored = ignored_keys(value);
    value.visit_mut(&mut |spec, field| {
        if !ignored.contains(spec.key) && spec.advanced == advanced {
            edit_field(cx, spec, field);
        }
    });
}

/// One action's form: Disabled, the Else toggle when the kind has an
/// Else branch, then the kind's own fields. Returns whether a flag
/// changed (field edits emit their own `Edited` intents).
fn show_action_form(cx: &mut ShowCx<'_>, action: &mut Action) -> bool {
    let mut changed = false;
    changed |= scoped(cx, Segment::Field("disabled"), |cx| {
        let path = cx.path().clone();
        let (ui, view_cx, intents, theme, place, textures) = cx.parts();
        widgets::form_pair_frame(ui, theme, |ui| {
            crate::layout::centred_row(ui, |ui| {
                let mut row =
                    ShowCx::new_for_walk(ui, path, view_cx, intents, theme, place, textures);
                field_mark(&mut row, "Disabled", "", &[]);
                widgets::checkbox(row.ui(), "", &mut action.flags.disabled, "Disabled")
            })
        })
        .inner
    });
    if action.has_else() {
        changed |= scoped(cx, Segment::Field("elseenabled"), |cx| {
            let path = cx.path().clone();
            let (ui, view_cx, intents, theme, place, textures) = cx.parts();
            widgets::form_pair_frame(ui, theme, |ui| {
                crate::layout::centred_row(ui, |ui| {
                    let mut row =
                        ShowCx::new_for_walk(ui, path, view_cx, intents, theme, place, textures);
                    // Enabling the branch reads "Add else" while it is
                    // hidden (`action-tree.md`).
                    let mut on = action.else_folder_visible();
                    let label = if on { "Else" } else { "Add else" };
                    field_mark(&mut row, label, "", &[]);
                    let toggled = widgets::checkbox(row.ui(), "", &mut on, label);
                    if toggled {
                        if on {
                            action.enable_else_folder();
                        } else {
                            action.disable_else_folder();
                        }
                    }
                    toggled
                })
            })
            .inner
        });
    }
    show_form_dyn(cx, &mut action.kind);
    changed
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
            let changed = form_pair(cx, spec, problems, |row| {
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
        | FieldMut::Action(_)
        | FieldMut::Actions(_)) => cx.horizontal(|row| {
            field_mark(row, spec.label, spec.help, problems);
            edit_value(row, spec, field)
        }),
        field => form_pair(cx, spec, problems, |row| edit_value(row, spec, field)),
    })
}

/// One form field's bordered pair: the field icon, then `edit`.
fn form_pair(
    cx: &mut ShowCx<'_>,
    spec: &'static FieldSpec,
    problems: &[crate::Problem],
    edit: impl FnOnce(&mut ShowCx<'_>) -> bool,
) -> bool {
    let path = cx.path().clone();
    let (ui, view_cx, intents, theme, place, textures) = cx.parts();
    widgets::form_pair_frame(ui, theme, |ui| {
        crate::layout::centred_row(ui, |ui| {
            let mut row = ShowCx::new_for_walk(ui, path, view_cx, intents, theme, place, textures);
            field_mark(&mut row, spec.label, spec.help, problems);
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
                let path = cx.path().clone();
                let (ui, view_cx, intents, theme, place, textures) = cx.parts();
                widgets::form_pair_frame(ui, theme, |ui| {
                    crate::layout::centred_row(ui, |ui| {
                        let mut row = ShowCx::new_for_walk(
                            ui, path, view_cx, intents, theme, place, textures,
                        );
                        field_mark(&mut row, spec.label, spec.help, &problems);
                        coord_edit(&mut row, spec, &value.to_wire(), program, |wire| {
                            *value = CoordRef::parse(wire);
                        })
                    })
                })
                .inner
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
        FieldMut::Number(number) => match number {
            sqyre_domain::NumberMut::Int(value) => {
                widgets::unbounded_i64(cx.ui(), spec.label, value)
            }
            sqyre_domain::NumberMut::Float(value) => {
                widgets::unbounded_f64(cx.ui(), spec.label, value)
            }
            sqyre_domain::NumberMut::Byte(value) => stepper_u8(cx.ui(), spec.label, value),
            sqyre_domain::NumberMut::Positive(value) => stepper_nonzero(cx.ui(), spec.label, value),
            sqyre_domain::NumberMut::OptionalPositive(value) => {
                let range = Bounded::new(spec.label, 1.0, 1_000_000.0);
                widgets::bounded_optional_u32(cx.ui(), spec.label, value, &range, spec.unit)
            }
            sqyre_domain::NumberMut::OptionalFloat(value) => {
                let range = Bounded::new(spec.label, 0.0, 1_000_000.0);
                widgets::bounded_optional_f64(cx.ui(), spec.label, value, &range, spec.unit)
            }
        },
        FieldMut::Bounded(number, range) => match number {
            sqyre_domain::NumberMut::Int(value) => {
                widgets::bounded_i64(cx.ui(), spec.label, value, &range, spec.unit)
            }
            sqyre_domain::NumberMut::Float(value) => {
                widgets::bounded_f64(cx.ui(), spec.label, value, &range, spec.unit)
            }
            sqyre_domain::NumberMut::Byte(value) => {
                let mut tmp = i32::from(*value);
                let changed =
                    widgets::bounded_i64(cx.ui(), spec.label, &mut tmp, &range, spec.unit);
                if changed {
                    *value = tmp.clamp(0, 255) as u8;
                }
                changed
            }
            sqyre_domain::NumberMut::Positive(value) => {
                let mut tmp = value.get() as i32;
                let changed =
                    widgets::bounded_i64(cx.ui(), spec.label, &mut tmp, &range, spec.unit);
                if changed {
                    *value = NonZeroU32::new(tmp.max(1) as u32).expect("clamped positive");
                }
                changed
            }
            sqyre_domain::NumberMut::OptionalPositive(value) => {
                widgets::bounded_optional_u32(cx.ui(), spec.label, value, &range, spec.unit)
            }
            sqyre_domain::NumberMut::OptionalFloat(value) => {
                widgets::bounded_optional_f64(cx.ui(), spec.label, value, &range, spec.unit)
            }
        },
        FieldMut::Positive(value) => stepper_nonzero(cx.ui(), spec.label, value),
        FieldMut::OptionalPositive(value) => {
            let range = Bounded::new(spec.label, 1.0, 1_000_000.0);
            widgets::bounded_optional_u32(cx.ui(), spec.label, value, &range, spec.unit)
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
        FieldMut::Tags(value) => {
            let mut text = value
                .iter()
                .map(|t| t.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let changed =
                widgets::singleline_bounded_frameless(cx.ui(), spec.label, &mut text, 0.0);
            if changed {
                *value = text
                    .split(',')
                    .map(|part| TagName::new(part.trim()))
                    .filter(|t| !t.is_empty())
                    .collect();
            }
            changed
        }
        FieldMut::TagFilters(value) => {
            let mut text = value
                .iter()
                .map(|t| t.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let changed =
                widgets::singleline_bounded_frameless(cx.ui(), spec.label, &mut text, 0.0);
            if changed {
                *value = text
                    .split(',')
                    .map(|part| TagFilter::new(part.trim()))
                    .filter(|t| !t.is_blank())
                    .collect();
            }
            changed
        }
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
                record = widgets::icon_button(
                    ui,
                    &ButtonIcon::Glyph(glyph::RECORD),
                    &format!("Record {}", spec.label),
                );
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
                record = widgets::icon_button(
                    ui,
                    &ButtonIcon::Glyph(glyph::RECORD),
                    &format!("Record {}", spec.label),
                );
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
            let path = cx.path().clone();
            let (ui, view_cx, intents, theme, place, textures) = cx.parts();
            crate::widgets::card::card(ui, theme, |ui| {
                let mut inner =
                    ShowCx::new_for_walk(ui, path, view_cx, intents, theme, place, textures);
                show_form_dyn(&mut inner, value);
            });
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
        FieldMut::Action(value) => show_action_form(cx, value),
        FieldMut::Actions(_) => {
            // The action tree owns subactions (centre panel); a form
            // never duplicates the tree as fields.
            cx.text("(shown in the action tree)");
            false
        }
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
    let picked;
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
        picked = widgets::picker_slot(ui, textures, spec.label, &options);
        pick = widgets::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::MAP_PIN),
            &format!("Pick {} on screen", spec.label),
        );
    }
    if let Some(wire) = picked {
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
    let tints = cx.target_tints();
    let include_tint = to_egui_color(cx.theme().palette().run_start);
    let exclude_tint = to_egui_color(cx.theme().palette().run_stop);
    cx.vertical(|cx| {
        for (index, item) in value.iter_mut().enumerate() {
            let row_label = format!("{} {}", spec.label, index + 1);
            let mut text = item.to_wire();
            // Each picked row tinted by whether a filter includes
            // or excludes its item (`action-tree.md`).
            let tint = match tints.get(index) {
                Some(crate::TargetTint::Include) => Some(include_tint),
                Some(crate::TargetTint::Exclude) => Some(exclude_tint),
                _ => None,
            };
            let program = item_program(item);
            {
                let (ui, view_cx, _intents, theme, _place, textures) = cx.parts();
                widgets::pair_frame(ui, theme, |ui| {
                    crate::layout::centred_row(ui, |ui| {
                        // An item reference leads its editor with
                        // that program's saved icon (`fields.md`).
                        if let Some(program) = &program {
                            paint_program_icon(ui, textures, view_cx, program);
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
            for (index, key) in value.iter_mut().enumerate() {
                let row_label = format!("{} {}", spec.label, index + 1);
                let mut text = key.as_str().to_string();
                let shown = text.clone();
                widgets::pair_frame_for_key(ui, theme, &shown, |ui| {
                    crate::layout::centred_row(ui, |ui| {
                        let reserve = widgets::bare_icon_width(ui);
                        if widgets::singleline_bounded_frameless(ui, &row_label, &mut text, reserve)
                        {
                            if let Some(parsed) = Key::try_parse(&text) {
                                *key = parsed;
                                changed = true;
                            }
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
            let options = key_options();
            if let Some(wire) = widgets::picker(ui, textures, spec.label, "", &options) {
                if let Some(key) = Key::try_parse(&wire) {
                    value.push(key);
                    changed = true;
                }
            }
            record = widgets::icon_button(
                ui,
                &ButtonIcon::Glyph(glyph::RECORD),
                &format!("Record {}", spec.label),
            );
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

fn stepper_u8(ui: &mut egui::Ui, label: &str, value: &mut u8) -> bool {
    let mut changed = false;
    crate::layout::centred_row(ui, |ui| {
        if widgets::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::MINUS),
            &format!("Decrease {label}"),
        ) {
            *value = value.saturating_sub(1);
            changed = true;
        }
        ui.label(value.to_string());
        if widgets::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::PLUS),
            &format!("Increase {label}"),
        ) {
            *value = value.saturating_add(1);
            changed = true;
        }
    });
    changed
}

fn stepper_nonzero(ui: &mut egui::Ui, label: &str, value: &mut NonZeroU32) -> bool {
    let mut changed = false;
    crate::layout::centred_row(ui, |ui| {
        if widgets::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::MINUS),
            &format!("Decrease {label}"),
        ) {
            if let Some(next) = NonZeroU32::new(value.get().saturating_sub(1)) {
                *value = next;
            }
            changed = true;
        }
        ui.label(value.to_string());
        if widgets::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::PLUS),
            &format!("Increase {label}"),
        ) {
            *value = NonZeroU32::new(value.get().saturating_add(1)).expect("positive + 1");
            changed = true;
        }
    });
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
        if let Some(tex) = textures.bytes(ui.ctx(), "program-icon", &bytes) {
            widgets::icon::texture_icon(ui, tex.id());
        }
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

/// The program an item reference reaches into, when it names an
/// item.
fn item_program(value: &ItemRef) -> Option<NameKey> {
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
