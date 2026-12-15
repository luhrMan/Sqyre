//! The form walk (I15, I21): a saved type's `Visit` table rendered
//! field by field, one exhaustive match over the kind-carrying
//! [`FieldMut`]. Ignored fields are hidden (checked against the
//! type's own `Unused` rule before any() editing); advanced fields
//! gather in one Advanced block; every edit emits `Edited`.

use std::collections::HashSet;
use std::num::NonZeroU32;

use sqyre_next_domain::{
    Action, Bounded, ColorSource, CoordRef, Count, FieldMut, FieldSpec, Key, KeyedRows,
    ProgramEntityKind, Rgb, RowList, ScalarValue, TagFilter, TagName, Visit,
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
        widgets::picker(self.ui(), label, current, &key_options())
    }

    /// A reference choice by kind (the pickers' options `ViewCx`
    /// derived): the chosen option's wire text, when one was picked
    /// this frame.
    pub fn ref_choice(
        &mut self,
        label: &str,
        current: &str,
        kind: sqyre_next_domain::EntityKind,
    ) -> Option<String> {
        let options = self.ref_options(kind);
        widgets::picker(self.ui(), label, current, &options)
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
        cx.horizontal(|row| {
            row.ui().label("Disabled");
            widgets::checkbox(row.ui(), "", &mut action.flags.disabled, "Disabled")
        })
    });
    if action.has_else() {
        changed |= scoped(cx, Segment::Field("elseenabled"), |cx| {
            cx.horizontal(|row| {
                // Enabling the branch reads "Add else" while it is
                // hidden (`action-tree.md`).
                let mut on = action.else_folder_visible();
                let label = if on { "Else" } else { "Add else" };
                row.ui().label(label);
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
        });
    }
    show_form_dyn(cx, &mut action.kind);
    changed
}

fn label_and_mark(
    row: &mut ShowCx<'_>,
    spec: &'static FieldSpec,
    problems: &[crate::Problem],
    group: bool,
) {
    // A nested struct's label titles its group (`layout.md`):
    // bold small above its card, not a plain field label.
    let label = if group {
        let theme = row.theme();
        widgets::heading::group_heading(row.ui(), theme, spec.label)
    } else {
        row.ui().label(spec.label)
    };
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
        let mark = row.ui().colored_label(danger, "⚠");
        surface::Surface::tooltip(&mark).show(row.ui(), |ui| {
            ui.label(&joined);
        });
    }
}

/// The generic field row: label, mark, and the walk's editor.
fn generic_edit(
    cx: &mut ShowCx<'_>,
    spec: &'static FieldSpec,
    problems: &[crate::Problem],
    field: FieldMut<'_>,
) -> bool {
    let group = matches!(field, FieldMut::Nested(_));
    scoped(cx, Segment::Field(spec.key), |cx| {
        cx.horizontal(|row| {
            label_and_mark(row, spec, problems, group);
            edit_value(row, spec, field)
        })
    })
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
            let mut changed = scoped(cx, Segment::Field(spec.key), |cx| {
                cx.horizontal(|row| {
                    label_and_mark(row, spec, &problems, false);
                    coord_edit(row, spec, &value.to_wire(), |wire| {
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
                                target.cells = Some(sqyre_next_domain::CellSelection::from_range(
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
            widgets::singleline_with_var_completion(cx.ui(), spec.label, value, &known)
        }
        FieldMut::Name(mut value) => {
            let mut text = value.as_str().to_string();
            let changed = widgets::singleline(cx.ui(), spec.label, &mut text);
            if changed {
                value.set(text);
            }
            changed
        }
        FieldMut::Ref(mut value, _kind) => {
            // The picker is this field's selected part: it shows
            // in the right panel where its depth puts it
            // (`shell.md`), opened by the row's picker button;
            // the text itself stays editable here.
            let mut text = value.as_str().to_string();
            let reserve = widgets::bare_icon_width(cx.ui());
            let changed = widgets::singleline_bounded(cx.ui(), spec.label, &mut text, reserve);
            if widgets::icon_button(
                cx.ui(),
                &ButtonIcon::Glyph(glyph::MAGNIFYING_GLASS),
                spec.label,
            ) {
                cx.intent(Intent::Open(cx.path().clone()));
            }
            if changed {
                value.set(text);
            }
            changed
        }
        FieldMut::Output(mut value, _) => {
            let mut text = value.as_str().to_string();
            let changed = widgets::singleline(cx.ui(), spec.label, &mut text);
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
            if value.is_some()
                && widgets::icon_button(row.ui(), &ButtonIcon::Glyph(glyph::X), "Clear")
            {
                *value = None;
                changed = true;
            }
            changed
        }),
        FieldMut::Number(number) => match number {
            sqyre_next_domain::NumberMut::Int(value) => {
                widgets::unbounded_i64(cx.ui(), spec.label, value)
            }
            sqyre_next_domain::NumberMut::Float(value) => {
                widgets::unbounded_f64(cx.ui(), spec.label, value)
            }
            sqyre_next_domain::NumberMut::Byte(value) => stepper_u8(cx.ui(), spec.label, value),
            sqyre_next_domain::NumberMut::Positive(value) => {
                stepper_nonzero(cx.ui(), spec.label, value)
            }
            sqyre_next_domain::NumberMut::OptionalPositive(value) => {
                let range = Bounded::new(spec.label, 1.0, 1_000_000.0);
                widgets::bounded_optional_u32(cx.ui(), spec.label, value, &range, spec.unit)
            }
            sqyre_next_domain::NumberMut::OptionalFloat(value) => {
                let range = Bounded::new(spec.label, 0.0, 1_000_000.0);
                widgets::bounded_optional_f64(cx.ui(), spec.label, value, &range, spec.unit)
            }
        },
        FieldMut::Bounded(number, range) => match number {
            sqyre_next_domain::NumberMut::Int(value) => {
                widgets::bounded_i64(cx.ui(), spec.label, value, &range, spec.unit)
            }
            sqyre_next_domain::NumberMut::Float(value) => {
                widgets::bounded_f64(cx.ui(), spec.label, value, &range, spec.unit)
            }
            sqyre_next_domain::NumberMut::Byte(value) => {
                let mut tmp = i32::from(*value);
                let changed =
                    widgets::bounded_i64(cx.ui(), spec.label, &mut tmp, &range, spec.unit);
                if changed {
                    *value = tmp.clamp(0, 255) as u8;
                }
                changed
            }
            sqyre_next_domain::NumberMut::Positive(value) => {
                let mut tmp = value.get() as i32;
                let changed =
                    widgets::bounded_i64(cx.ui(), spec.label, &mut tmp, &range, spec.unit);
                if changed {
                    *value = NonZeroU32::new(tmp.max(1) as u32).expect("clamped positive");
                }
                changed
            }
            sqyre_next_domain::NumberMut::OptionalPositive(value) => {
                widgets::bounded_optional_u32(cx.ui(), spec.label, value, &range, spec.unit)
            }
            sqyre_next_domain::NumberMut::OptionalFloat(value) => {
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
            let changed =
                widgets::singleline_with_var_completion(cx.ui(), spec.label, &mut text, &known);
            if changed {
                *value = ScalarValue::parse_edit(&text);
            }
            changed
        }
        FieldMut::Point(value) => coord_edit(cx, spec, &value.to_wire(), |wire| {
            *value = CoordRef::parse(wire);
        }),
        FieldMut::Area(value) => coord_edit(cx, spec, &value.to_wire(), |wire| {
            *value = CoordRef::parse(wire);
        }),
        FieldMut::Color(value) => {
            let mut text = value.to_wire();
            let known = cx.variable_names();
            let reserve = widgets::bare_icon_width(cx.ui());
            let changed = widgets::singleline_bounded_with_var_completion(
                cx.ui(),
                spec.label,
                &mut text,
                reserve,
                &known,
            );
            if widgets::icon_button(
                cx.ui(),
                &ButtonIcon::Glyph(glyph::MAP_PIN),
                &format!("Sample {} on screen", spec.label),
            ) {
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
            let changed =
                widgets::singleline_with_var_completion(cx.ui(), spec.label, &mut text, &known);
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
            let changed = widgets::singleline(cx.ui(), spec.label, &mut text);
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
            let changed = widgets::singleline(cx.ui(), spec.label, &mut text);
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
            cx.horizontal(|row| {
                if let Some(wire) = widgets::picker(row.ui(), spec.label, value.as_str(), &options)
                {
                    if let Some(key) = Key::try_parse(&wire) {
                        *value = key;
                        changed = true;
                    }
                }
                if widgets::icon_button(
                    row.ui(),
                    &ButtonIcon::Glyph(glyph::RECORD),
                    &format!("Record {}", spec.label),
                ) {
                    row.intent(Intent::Edited(row.child_path(Segment::Field("record"))));
                }
            });
            changed
        }
        FieldMut::OptionalKey(value) => {
            let mut options = vec![RefOption::new("Not set", "")];
            options.extend(key_options());
            let current = value.map_or("", |k| k.as_str());
            let mut changed = false;
            cx.horizontal(|row| {
                if let Some(wire) = widgets::picker(row.ui(), spec.label, current, &options) {
                    *value = if wire.is_empty() {
                        None
                    } else {
                        Key::try_parse(&wire)
                    };
                    changed = true;
                }
                if widgets::icon_button(
                    row.ui(),
                    &ButtonIcon::Glyph(glyph::RECORD),
                    &format!("Record {}", spec.label),
                ) {
                    row.intent(Intent::Edited(row.child_path(Segment::Field("record"))));
                }
            });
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
            let changed = cx.horizontal(|row| {
                let mut on = value.on().is_some();
                let toggled = widgets::checkbox(row.ui(), "", &mut on, spec.label);
                if toggled {
                    value.set_on(on);
                }
                toggled
            });
            if value.on_mut().is_some() {
                cx.vertical(|inner| {
                    if let Some(inner_value) = value.on_mut() {
                        show_form_dyn(inner, inner_value);
                    }
                });
            }
            changed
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
    mut set: impl FnMut(&str),
) -> bool {
    let mut text = current.to_string();
    let reserve = widgets::bare_icon_width(cx.ui()) * 2.0;
    let mut changed = widgets::singleline_bounded(cx.ui(), spec.label, &mut text, reserve);
    let kind = match spec.kind {
        sqyre_next_domain::FieldKind::Coord(kind) => sqyre_next_domain::EntityKind::Of(kind),
        _ => return changed,
    };
    let options = cx.ref_options(kind);
    if let Some(wire) = widgets::picker_slot(cx.ui(), spec.label, &options) {
        set(&wire);
        changed = true;
    } else if changed {
        set(&text);
    }
    if widgets::icon_button(
        cx.ui(),
        &ButtonIcon::Glyph(glyph::MAP_PIN),
        &format!("Pick {} on screen", spec.label),
    ) {
        cx.intent(Intent::Edited(cx.child_path(Segment::Field("pick-screen"))));
    }
    changed
}

fn item_refs_edit(
    cx: &mut ShowCx<'_>,
    spec: &'static FieldSpec,
    value: &mut Vec<sqyre_next_domain::ItemRef>,
) -> bool {
    let mut changed = false;
    let mut remove_at = None;
    let tints = cx.target_tints();
    let include_tint = to_egui_color(cx.theme().palette().run_start);
    let exclude_tint = to_egui_color(cx.theme().palette().run_stop);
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
        cx.ui().horizontal(|ui| {
            let reserve = widgets::bare_icon_width(ui);
            let edited = match tint {
                Some(color) => {
                    widgets::singleline_bounded_tinted(ui, &row_label, &mut text, reserve, color)
                }
                None => widgets::singleline_bounded(ui, &row_label, &mut text, reserve),
            };
            if edited {
                *item = sqyre_next_domain::ItemRef::parse(&text);
                changed = true;
            }
            if widgets::icon_button(
                ui,
                &ButtonIcon::Glyph(glyph::TRASH),
                &format!("Remove {row_label}"),
            ) {
                remove_at = Some(index);
            }
        });
    }
    if let Some(index) = remove_at {
        value.remove(index);
        changed = true;
    }
    let options = cx.ref_options(sqyre_next_domain::EntityKind::Of(ProgramEntityKind::Item));
    let ui = cx.ui();
    if let Some(wire) = widgets::picker(ui, spec.label, "", &options) {
        value.push(sqyre_next_domain::ItemRef::parse(&wire));
        changed = true;
    }
    changed
}

fn key_list_edit(cx: &mut ShowCx<'_>, spec: &'static FieldSpec, value: &mut Vec<Key>) -> bool {
    let mut changed = false;
    let mut remove_at = None;
    for (index, key) in value.iter_mut().enumerate() {
        let row_label = format!("{} {}", spec.label, index + 1);
        let mut text = key.as_str().to_string();
        cx.ui().horizontal(|ui| {
            let reserve = widgets::bare_icon_width(ui);
            if widgets::singleline_bounded(ui, &row_label, &mut text, reserve) {
                if let Some(parsed) = Key::try_parse(&text) {
                    *key = parsed;
                    changed = true;
                }
            }
            if widgets::icon_button(
                ui,
                &ButtonIcon::Glyph(glyph::TRASH),
                &format!("Remove {row_label}"),
            ) {
                remove_at = Some(index);
            }
        });
    }
    if let Some(index) = remove_at {
        value.remove(index);
        changed = true;
    }
    let options = key_options();
    if let Some(wire) = widgets::picker(cx.ui(), spec.label, "", &options) {
        if let Some(key) = Key::try_parse(&wire) {
            value.push(key);
            changed = true;
        }
    }
    if widgets::icon_button(
        cx.ui(),
        &ButtonIcon::Glyph(glyph::RECORD),
        &format!("Record {}", spec.label),
    ) {
        cx.intent(Intent::Edited(cx.child_path(Segment::Field("record"))));
    }
    changed
}

fn fixed_color_edit(ui: &mut egui::Ui, spec: &'static FieldSpec, value: &mut Option<Rgb>) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let mut on = value.is_some();
        if widgets::checkbox(ui, "", &mut on, spec.label) {
            *value = on.then_some(Rgb::WHITE);
            changed = true;
        }
        if let Some(rgb) = value.as_mut() {
            let mut text = rgb.to_wire();
            if widgets::singleline(ui, spec.label, &mut text) {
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
                widgets::icon_button(
                    row.ui(),
                    &ButtonIcon::Glyph(glyph::TRASH),
                    &format!("Remove {} {}", spec.label, index + 1),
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
    ui.horizontal(|ui| {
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
    ui.horizontal(|ui| {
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

#[cfg(test)]
mod tests {
    use sqyre_next_domain::{Action, ActionKind, ImageSearch};

    use super::*;

    #[test]
    fn ignored_keys_follow_the_types_unused_rule() {
        let search = ImageSearch {
            sort_by: sqyre_next_domain::ItemSortBy::Name,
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
