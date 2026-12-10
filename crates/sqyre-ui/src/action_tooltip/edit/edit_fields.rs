//! Reusable field widgets and list editors.

use super::edit_pickers::{paint_coord_preview, search_area_picker_row};
use crate::layout::{card, wrapped_card};
use crate::layout::{pair_labeled, Disclosure};
use crate::paint_ctx::{CatalogPaint, VarScope};
use crate::pickers::{options, ActivePicker};
use crate::vars::num_or_var::{num_or_var_field, NumOrVarOpts};
use crate::vars::pills::VarFieldOpts;
use crate::vars::VarTheme;
use crate::widgets::{bounded_field, combo_enum, combo_str, text_field, W_TEXT, W_VAR};
use crate::widgets::{FieldLabel, TextWidth};
use crate::{help, help as h};
use egui;
use sqyre_domain::CoordKind;
use sqyre_domain::{field_spec, FieldSpec};
use sqyre_domain::{
    ConditionBlock, ConditionClause, CoordinateOutputs, CoordinateRef, DetectionBranch, ListColumn,
    MatchGrouping, MatchMode, MatchOrder, RepeatMode, ScalarValue, VariableAssignment,
    WaitTilFoundConfig,
};
use sqyre_validate::{
    preview_calculate, validate_numeric_expression, validate_set_variable_value,
    validate_variable_references,
};

pub(super) fn scalar_field(
    ui: &mut egui::Ui,
    icon: &str,
    field: &FieldSpec,
    help_text: &str,
    value: &mut ScalarValue,
    vars: VarScope<'_>,
) {
    let mut text = value.as_display();
    let before = text.clone();
    let validation = validate_numeric_expression(&text, vars.active_macro);
    num_or_var_field(
        ui,
        icon,
        field.label,
        &mut text,
        NumOrVarOpts {
            width: W_VAR,
            range: None,
            theme: vars.theme,
            validation: &validation,
            help: help_text,
        },
    );
    if text != before {
        *value = ScalarValue::parse_edit(&text);
    }
}

/// Condition L/R operands: plain text (including spaces) is allowed; only
/// arithmetic-looking values are expression-checked — same rules as Set value.
pub(super) fn condition_operand_field(
    ui: &mut egui::Ui,
    icon: &str,
    field: &FieldSpec,
    help_text: &str,
    value: &mut ScalarValue,
    vars: VarScope<'_>,
) {
    let mut text = value.as_display();
    let before = text.clone();
    let validation = validate_set_variable_value(&text, vars.active_macro);
    crate::vars::pills::validated_var_ref_edit(
        ui,
        field.label,
        &mut text,
        vars.theme,
        VarFieldOpts {
            desired_width: W_VAR,
            validation: &validation,
            icon,
            help: help_text,
        },
    );
    if text != before {
        *value = ScalarValue::String(text);
    }
}

pub(super) fn var_ref_field(
    ui: &mut egui::Ui,
    icon: &str,
    field: &FieldSpec,
    value: &mut String,
    help_text: &str,
    desired_width: f32,
    vars: VarScope<'_>,
) {
    let validation = validate_variable_references(value, vars.active_macro);
    crate::vars::pills::validated_var_ref_edit(
        ui,
        field.label,
        value,
        vars.theme,
        VarFieldOpts {
            desired_width,
            validation: &validation,
            icon,
            help: help_text,
        },
    );
}

/// Compact hotkey row: display + record (+ clear when set). No multiline editor.
pub(super) fn chord_hotkey_field(
    ui: &mut egui::Ui,
    icon: &str,
    field: &FieldSpec,
    help_text: &str,
    chord: &mut Vec<sqyre_domain::Key>,
    record_enabled: bool,
    mut on_record: impl FnMut(),
) {
    use sqyre_hotkeys::format_hotkey;

    let display = if chord.is_empty() {
        sqyre_domain::EMPTY_NOT_SET.to_string()
    } else {
        format_hotkey(chord)
    };
    let mut record_clicked = false;
    let mut clear_clicked = false;
    let can_clear = !chord.is_empty();
    let mut record_slot = |ui: &mut egui::Ui| {
        if ui
            .add_enabled(
                record_enabled,
                crate::widgets::Button::record("Record hotkey"),
            )
            .clicked()
        {
            record_clicked = true;
        }
    };
    let mut clear_slot = |ui: &mut egui::Ui| {
        if ui
            .add_enabled(
                can_clear,
                crate::widgets::Button::icon(egui_phosphor::regular::ERASER, "Clear hotkey")
                    .tone(crate::widgets::ButtonTone::Danger),
            )
            .clicked()
        {
            clear_clicked = true;
        }
    };
    crate::layout::pair_slots(
        ui,
        Some(&mut |ui: &mut egui::Ui| {
            help::label(ui, icon, field.label);
        }),
        |ui| {
            help::tip(
                ui.add(
                    egui::Label::new(egui::RichText::new(&display).monospace())
                        .sense(egui::Sense::hover()),
                ),
                help_text,
            );
        },
        &mut [&mut record_slot, &mut clear_slot],
    );
    if record_clicked {
        on_record();
    }
    if clear_clicked {
        chord.clear();
    }
}

/// Plain text for the Set value editor.
pub(super) fn set_value_edit_text(value: &ScalarValue) -> String {
    value.as_display()
}

pub(super) fn yaml_value_field(
    ui: &mut egui::Ui,
    icon: &str,
    field: &FieldSpec,
    value: &mut ScalarValue,
    vars: VarScope<'_>,
) {
    let mut text = set_value_edit_text(value);
    let before = text.clone();

    // Expression builder toolbar.
    let mut insert: Option<String> = None;
    ui.horizontal(|ui| {
        ui.menu_button("f(x)", |ui| {
            for f in EXPRESSION_FUNCTIONS {
                if crate::widgets::menu_item(ui, &format!("{f}( )"), true) {
                    insert = Some(format!("{f}()"));
                    ui.close();
                }
            }
            crate::layout::section_separator(ui);
            for c in EXPRESSION_CONSTANTS {
                if crate::widgets::menu_item(ui, c, true) {
                    insert = Some((*c).to_string());
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text(h::SET_FX);
        for op in EXPRESSION_OPERATORS {
            if ui
                .add(crate::widgets::Button::text(op).tip(h::SET_FX))
                .clicked()
            {
                insert = Some((*op).to_string());
            }
        }
    });

    if let Some(token) = insert {
        text.push_str(&token);
    }

    let validation = validate_set_variable_value(&text, vars.active_macro);
    crate::vars::pills::validated_var_ref_multiline_edit(
        ui,
        field.label,
        &mut text,
        vars.theme,
        2,
        VarFieldOpts {
            desired_width: f32::INFINITY,
            validation: &validation,
            icon,
            help: h::SET_VALUE,
        },
    );

    // Live preview.
    if let Some(m) = vars.active_macro {
        if let Ok(preview) = preview_calculate(&text, m) {
            if !preview.is_empty() {
                ui.weak(format!("Preview: {preview}"));
            }
        }
    }

    if text != before {
        // Store as plain string. Runtime resolve parses numbers/expressions.
        *value = ScalarValue::String(text);
    }
}

const EXPRESSION_OPERATORS: &[&str] = &["+", "-", "*", "/", "^", "(", ")"];
const EXPRESSION_FUNCTIONS: &[&str] = &[
    "sqrt", "abs", "round", "floor", "ceil", "trunc", "sin", "cos", "tan", "ln",
];
const EXPRESSION_CONSTANTS: &[&str] = &["~pi", "~e"];

pub(super) fn condition_editor(
    ui: &mut egui::Ui,
    condition: &mut ConditionBlock,
    vars: VarScope<'_>,
    extra: impl FnOnce(&mut egui::Ui),
) {
    wrapped_card(ui, |ui| {
        text_field(
            ui,
            FieldLabel::of(
                egui_phosphor::regular::TEXT_T,
                field_spec!(in ConditionBlock, "name"),
                h::NAME,
            ),
            &mut condition.name,
            TextWidth::Standard,
        );
        combo_enum(
            ui,
            FieldLabel::of(
                egui_phosphor::regular::CHECKS,
                field_spec!(in ConditionBlock, "match"),
                h::MATCH_ALL,
            ),
            &mut condition.match_mode,
            MatchMode::ALL,
            MatchMode::label,
        );
        extra(ui);
    });
    card(ui, |ui| {
        clauses_editor(ui, &mut condition.clauses, vars);
    });
}

pub(super) fn search_area_section(
    ui: &mut egui::Ui,
    field: &'static FieldSpec,
    paint: &mut CatalogPaint<'_>,
    search_area: &mut CoordinateRef,
    picker: &mut ActivePicker,
) {
    card(ui, |ui| {
        search_area_picker_row(ui, field, paint, search_area, picker);
        paint_coord_preview(
            ui,
            paint.catalog,
            paint.previews,
            search_area,
            CoordKind::SearchArea,
        );
    });
}

pub(super) fn detection_branch_editor(ui: &mut egui::Ui, detection: &mut DetectionBranch) {
    wrapped_card(ui, |ui| wait_editor_primary(ui, &mut detection.wait));
    // Named disclosure must sit outside `wrapped_card` — collapsing
    // headers inside wrap rows clip their title at narrow tip widths.
    wait_editor_repeat_loop(ui, &mut detection.wait);
    wrapped_card(ui, |ui| order_editor(ui, &mut detection.order));
}

/// Author-facing wait mode label (primary + advanced).
pub(super) fn repeat_mode_plain(mode: RepeatMode) -> &'static str {
    match mode {
        RepeatMode::Once => "Once",
        RepeatMode::WaitUntilFound => "Until appears",
        RepeatMode::WaitWhileFound => "Until disappears",
        RepeatMode::RepeatUntilFound => "Repeat until found",
        RepeatMode::RepeatWhileFound => "Repeat while found",
    }
}

const PRIMARY_WAIT_MODES: [RepeatMode; 3] = [
    RepeatMode::Once,
    RepeatMode::WaitUntilFound,
    RepeatMode::WaitWhileFound,
];

const REPEAT_LOOP_MODES: [RepeatMode; 2] =
    [RepeatMode::RepeatUntilFound, RepeatMode::RepeatWhileFound];

pub(super) fn wait_editor_primary(ui: &mut egui::Ui, wait: &mut WaitTilFoundConfig) {
    let is_repeat = wait.uses_max_iterations();
    let mode_field = field_spec!(in WaitTilFoundConfig, "repeatmode");
    pair_labeled(ui, egui_phosphor::regular::TIMER, mode_field.label, |ui| {
        let selected_plain = repeat_mode_plain(wait.repeat_mode);
        let response = crate::widgets::show_combo_ui(
            ui,
            mode_field.label,
            selected_plain,
            crate::widgets::ComboUiOpts {
                truncate: true,
                ..Default::default()
            },
            |ui| {
                for mode in PRIMARY_WAIT_MODES {
                    if ui
                        .add(crate::widgets::Button::chip(
                            repeat_mode_plain(mode),
                            wait.repeat_mode == mode,
                        ))
                        .clicked()
                    {
                        wait.repeat_mode = mode;
                    }
                }
                // Keep the active repeat mode selectable in the primary combo so
                // existing macros don't look "unset" when the loop disclosure is collapsed.
                if is_repeat {
                    crate::layout::stroke_separator(ui);
                    for mode in REPEAT_LOOP_MODES {
                        if ui
                            .add(crate::widgets::Button::chip(
                                repeat_mode_plain(mode),
                                wait.repeat_mode == mode,
                            ))
                            .clicked()
                        {
                            wait.repeat_mode = mode;
                        }
                    }
                }
            },
        )
        .response;
        if crate::text::elide::combo_text_elided(ui, &response, selected_plain) {
            response.on_hover_text(format!("{selected_plain}\n\n{}", h::WAIT_MODE));
        } else {
            help::tip(response, h::WAIT_MODE);
        }
    });
    // Once → timing off; wait/repeat modes → timing.
    let timing_enabled = wait.uses_timing();
    ui.add_enabled_ui(timing_enabled, |ui| {
        bounded_field(
            ui,
            egui_phosphor::regular::CLOCK,
            field_spec!(bounded in WaitTilFoundConfig, "waittilfoundseconds"),
            h::WAIT_SECONDS,
            &mut wait.wait_til_found_seconds,
            |d| d.speed(0.1).max_decimals(3),
        )
    });
    ui.add_enabled_ui(timing_enabled, |ui| {
        bounded_field(
            ui,
            egui_phosphor::regular::TIMER,
            field_spec!(bounded in WaitTilFoundConfig, "waittilfoundintervalms"),
            h::WAIT_INTERVAL,
            &mut wait.wait_til_found_interval_ms,
            |d| d.speed(1),
        )
    });
}

/// Repeat-as-loop disclosure (same shell, fewer common-path cards).
pub(super) fn wait_editor_repeat_loop(ui: &mut egui::Ui, wait: &mut WaitTilFoundConfig) {
    let is_repeat = wait.uses_max_iterations();
    let response = Disclosure::new("Repeat as loop", "wait_repeat_loop")
        .force_open(is_repeat)
        .show(ui, |ui| {
            wrapped_card(ui, |ui| {
                pair_labeled(ui, egui_phosphor::regular::REPEAT, "Loop mode", |ui| {
                    let selected_plain = if is_repeat {
                        repeat_mode_plain(wait.repeat_mode)
                    } else {
                        "Off (use Wait mode)"
                    };
                    let response = crate::widgets::show_combo_ui(
                        ui,
                        "Loop mode",
                        selected_plain,
                        crate::widgets::ComboUiOpts {
                            truncate: true,
                            ..Default::default()
                        },
                        |ui| {
                            if ui
                                .add(crate::widgets::Button::chip(
                                    "Off (use Wait mode)",
                                    !is_repeat,
                                ))
                                .clicked()
                                && is_repeat
                            {
                                wait.repeat_mode = RepeatMode::WaitUntilFound;
                            }
                            for mode in REPEAT_LOOP_MODES {
                                if ui
                                    .add(crate::widgets::Button::chip(
                                        repeat_mode_plain(mode),
                                        wait.repeat_mode == mode,
                                    ))
                                    .clicked()
                                {
                                    wait.repeat_mode = mode;
                                }
                            }
                        },
                    )
                    .response;
                    help::tip(response, h::WAIT_LOOP_MODE);
                });
                ui.add_enabled_ui(is_repeat, |ui| {
                    bounded_field(
                        ui,
                        egui_phosphor::regular::REPEAT,
                        field_spec!(bounded in WaitTilFoundConfig, "maxiterations"),
                        h::WAIT_MAX_ITER,
                        &mut wait.max_iterations,
                        |d| d.speed(1),
                    )
                });
            });
        });
    // Collapsed headers need a section gap before the next sibling (open bodies
    // already end with tip_* framing).
    if response.body_returned.is_none() {}
}

pub(super) fn coords_editor(
    ui: &mut egui::Ui,
    coords: &mut CoordinateOutputs,
    theme: VarTheme<'_>,
) {
    crate::vars::pills::var_name_text_edit(
        ui,
        egui_phosphor::regular::ARROWS_HORIZONTAL,
        field_spec!(in CoordinateOutputs, "outputxvariable").label,
        &mut coords.output_x_variable,
        theme,
        W_VAR,
        h::OUT_X,
    );
    crate::vars::pills::var_name_text_edit(
        ui,
        egui_phosphor::regular::ARROWS_VERTICAL,
        field_spec!(in CoordinateOutputs, "outputyvariable").label,
        &mut coords.output_y_variable,
        theme,
        W_VAR,
        h::OUT_Y,
    );
}

pub(super) fn order_editor(ui: &mut egui::Ui, order: &mut MatchOrder) {
    combo_enum(
        ui,
        FieldLabel::of(
            egui_phosphor::regular::SQUARES_FOUR,
            field_spec!(in MatchOrder, "grouping"),
            h::ORDER_GROUPING,
        ),
        &mut order.grouping,
        MatchGrouping::ALL,
        MatchGrouping::label,
    );
    combo_str(
        ui,
        FieldLabel::of(
            egui_phosphor::regular::ARROWS_LEFT_RIGHT,
            field_spec!(in MatchOrder, "horizontal"),
            h::ORDER_HORIZONTAL,
        ),
        &mut order.horizontal,
        options::ORDER_HORIZONTAL,
        "left_to_right",
    );
    combo_str(
        ui,
        FieldLabel::of(
            egui_phosphor::regular::ARROWS_DOWN_UP,
            field_spec!(in MatchOrder, "vertical"),
            h::ORDER_VERTICAL,
        ),
        &mut order.vertical,
        options::ORDER_VERTICAL,
        "top_to_bottom",
    );
}

/// Header row for repeatable list editors. Returns true when `+` was clicked.
pub(super) fn list_header(ui: &mut egui::Ui, title: &str, count: usize, add_help: &str) -> bool {
    let mut add = false;
    // Content-sized row (no `set_min_width(available)`) so the edit tip can
    // shrink horizontally — see egui-layout-gotchas.
    ui.horizontal(|ui| {
        ui.label(title);
        crate::layout::count_suffix(ui, count);
        let btn = ui
            .add(crate::widgets::Button::add(&format!(
                "Add {}",
                title.to_lowercase()
            )))
            .on_hover_text(add_help);
        if btn.clicked() {
            add = true;
        }
    });
    add
}

/// Right-click Remove menu for one repeatable list row; true when picked.
pub(super) fn remove_row_menu(ui: &egui::Ui, resp: &egui::Response) -> bool {
    crate::widgets::rect_danger_menu(
        ui,
        ui.id().with("remove_row_menu"),
        resp.rect,
        Some(resp),
        "Remove",
        true,
    )
}

pub(super) fn clauses_editor(
    ui: &mut egui::Ui,
    clauses: &mut Vec<ConditionClause>,
    vars: VarScope<'_>,
) {
    let rows = field_spec!(in ConditionBlock, "clauses");
    if list_header(ui, rows.label, clauses.len(), h::CLAUSE_ADD) {
        clauses.push(ConditionClause::default());
    }
    let mut remove: Option<usize> = None;
    let row_ids = crate::layout::stable_row_ids(ui, "clauses", clauses.len());
    for (i, clause) in clauses.iter_mut().enumerate() {
        // Unique id so each clause's "op" ComboBox is distinct (same label salt).
        ui.push_id(row_ids[i], |ui| {
            let row = ui.horizontal(|ui| {
                condition_operand_field(
                    ui,
                    egui_phosphor::regular::FUNCTION,
                    field_spec!(in ConditionClause, "left"),
                    h::CLAUSE_LEFT,
                    &mut clause.left,
                    vars,
                );
                combo_enum(
                    ui,
                    FieldLabel::of(
                        egui_phosphor::regular::EQUALS,
                        field_spec!(in ConditionClause, "operator"),
                        h::CLAUSE_OP,
                    ),
                    &mut clause.operator,
                    sqyre_domain::ConditionOperator::ALL,
                    sqyre_domain::ConditionOperator::as_str,
                );
                condition_operand_field(
                    ui,
                    egui_phosphor::regular::FUNCTION,
                    field_spec!(in ConditionClause, "right"),
                    h::CLAUSE_RIGHT,
                    &mut clause.right,
                    vars,
                );
            });
            if remove_row_menu(ui, &row.response) {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        clauses.remove(i);
        crate::layout::remove_row_id(ui, "clauses", i);
    }
}

pub(super) fn list_columns_editor(
    ui: &mut egui::Ui,
    sources: &mut Vec<ListColumn>,
    vars: VarScope<'_>,
) {
    let rows = field_spec!(ForEachRow, "sources");
    if list_header(ui, rows.label, sources.len(), h::FOREACH_ADD_SOURCE) {
        sources.push(ListColumn::default());
    }
    let mut remove: Option<usize> = None;
    let row_ids = crate::layout::stable_row_ids(ui, "foreach_sources", sources.len());
    for (i, col) in sources.iter_mut().enumerate() {
        ui.push_id(row_ids[i], |ui| {
            let frame = crate::layout::card_frame(ui).show(ui, |ui| {
                var_ref_field(
                    ui,
                    egui_phosphor::regular::LIST_BULLETS,
                    field_spec!(in ListColumn, "source"),
                    &mut col.source,
                    h::FOREACH_SOURCE,
                    W_TEXT,
                    vars,
                );
                crate::vars::pills::var_name_text_edit(
                    ui,
                    egui_phosphor::regular::BRACKETS_CURLY,
                    field_spec!(in ListColumn, "outputvar").label,
                    &mut col.output_var,
                    vars.theme,
                    W_VAR,
                    h::FOREACH_OUTPUT,
                );
                ui.add(
                    crate::widgets::Checkbox::new(
                        &mut col.is_file,
                        field_spec!(in ListColumn, "isfile").label,
                    )
                    .tip(h::FOREACH_IS_FILE),
                );
                ui.add(
                    crate::widgets::Checkbox::new(
                        &mut col.skip_blank_lines,
                        field_spec!(in ListColumn, "skipblanklines").label,
                    )
                    .tip(h::FOREACH_SKIP_BLANK),
                );
            });
            if remove_row_menu(ui, &frame.response) {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        sources.remove(i);
        crate::layout::remove_row_id(ui, "foreach_sources", i);
    }
}

pub(super) fn prompt_questions_editor(
    ui: &mut egui::Ui,
    questions: &mut Vec<sqyre_domain::PromptQuestion>,
    theme: VarTheme<'_>,
) {
    let rows = field_spec!(Prompt, "questions");
    if list_header(ui, rows.label, questions.len(), h::PROMPT_ADD_QUESTION) {
        questions.push(sqyre_domain::PromptQuestion::default());
    }
    let mut remove: Option<usize> = None;
    let can_remove = questions.len() > 1;
    let row_ids = crate::layout::stable_row_ids(ui, "prompt_questions", questions.len());
    for (i, q) in questions.iter_mut().enumerate() {
        ui.push_id(row_ids[i], |ui| {
            let frame = crate::layout::card_frame(ui).show(ui, |ui| {
                crate::widgets::text_field(
                    ui,
                    FieldLabel::of(
                        egui_phosphor::regular::CHAT_TEXT,
                        field_spec!(in sqyre_domain::PromptQuestion, "label"),
                        h::PROMPT_LABEL,
                    ),
                    &mut q.label,
                    TextWidth::Standard,
                );
                crate::vars::pills::var_name_text_edit(
                    ui,
                    egui_phosphor::regular::BRACKETS_CURLY,
                    field_spec!(in sqyre_domain::PromptQuestion, "variablename").label,
                    &mut q.variable_name,
                    theme,
                    W_VAR,
                    h::PROMPT_VAR,
                );
                combo_enum(
                    ui,
                    FieldLabel::of(
                        egui_phosphor::regular::CUBE,
                        field_spec!(in sqyre_domain::PromptQuestion, "kind"),
                        h::PROMPT_KIND,
                    ),
                    &mut q.kind,
                    sqyre_domain::PromptQuestionKind::ALL,
                    sqyre_domain::PromptQuestionKind::label,
                );
            });
            if can_remove && remove_row_menu(ui, &frame.response) {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        questions.remove(i);
        crate::layout::remove_row_id(ui, "prompt_questions", i);
    }
    if questions.is_empty() {
        questions.push(sqyre_domain::PromptQuestion::default());
    }
}

pub(super) fn assignments_editor(
    ui: &mut egui::Ui,
    assignments: &mut Vec<VariableAssignment>,
    vars: VarScope<'_>,
) {
    let rows = field_spec!(SetVariable, "assignments");
    if list_header(ui, rows.label, assignments.len(), h::SET_ADD_ASSIGNMENT) {
        assignments.push(VariableAssignment::default());
    }
    let mut remove: Option<usize> = None;
    let can_remove = assignments.len() > 1;
    let row_ids = crate::layout::stable_row_ids(ui, "assignments", assignments.len());
    for (i, a) in assignments.iter_mut().enumerate() {
        ui.push_id(row_ids[i], |ui| {
            let frame = crate::layout::card_frame(ui).show(ui, |ui| {
                crate::vars::pills::var_name_text_edit(
                    ui,
                    egui_phosphor::regular::BRACKETS_CURLY,
                    field_spec!(in VariableAssignment, "variablename").label,
                    &mut a.variable_name,
                    vars.theme,
                    W_VAR,
                    h::SET_VAR,
                );
                yaml_value_field(
                    ui,
                    egui_phosphor::regular::FUNCTION,
                    field_spec!(in VariableAssignment, "value"),
                    &mut a.value,
                    vars,
                );
            });
            if can_remove && remove_row_menu(ui, &frame.response) {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        assignments.remove(i);
        crate::layout::remove_row_id(ui, "assignments", i);
    }
    if assignments.is_empty() {
        assignments.push(VariableAssignment::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chord_hotkey_field_displays_and_clears() {
        use egui_kittest::kittest::Queryable;

        struct State {
            chord: Vec<sqyre_domain::Key>,
            recorded: bool,
        }
        let mut h = crate::widgets::test_util::harness_ui(
            [400.0, 80.0],
            |ui, s: &mut State| {
                chord_hotkey_field(
                    ui,
                    egui_phosphor::regular::KEYBOARD,
                    field_spec!(NavigateKey, "chord"),
                    "help",
                    &mut s.chord,
                    true,
                    || s.recorded = true,
                );
            },
            State {
                chord: vec![sqyre_domain::Key::Ctrl, sqyre_domain::Key::A],
                recorded: false,
            },
        );
        h.run_steps(2);
        // Compact row: display is a Label, not a TextEdit.
        assert!(
            h.query_all_by_role(egui::accesskit::Role::MultilineTextInput)
                .next()
                .is_none(),
            "must not expose a multiline text input"
        );
        assert!(
            h.query_all_by_role(egui::accesskit::Role::TextInput)
                .next()
                .is_none(),
            "must not expose a text input"
        );

        h.get_by_label("Clear hotkey").click();
        h.run_steps(2);
        assert!(h.state().chord.is_empty(), "clear empties the chord");

        h.get_by_label("Record hotkey").click();
        h.run_steps(2);
        assert!(h.state().recorded, "record button fires callback");
    }

    #[test]
    fn parse_scalar_int_and_string() {
        assert_eq!(ScalarValue::parse_edit("42"), ScalarValue::Int(42));
        assert_eq!(
            ScalarValue::parse_edit("{x}"),
            ScalarValue::String("{x}".into())
        );
        assert_eq!(ScalarValue::parse_edit(""), ScalarValue::Null);
        assert_eq!(ScalarValue::parse_edit("true"), ScalarValue::Bool(true));
    }

    #[test]
    fn set_value_edit_text_has_no_yaml_quotes() {
        assert_eq!(set_value_edit_text(&ScalarValue::Null), "");
        assert_eq!(set_value_edit_text(&ScalarValue::String(String::new())), "");
        assert_eq!(
            set_value_edit_text(&ScalarValue::String("true".into())),
            "true"
        );
        assert_eq!(set_value_edit_text(&ScalarValue::String("42".into())), "42");
        assert_eq!(
            set_value_edit_text(&ScalarValue::String("'hello'".into())),
            "'hello'"
        );
        assert_eq!(set_value_edit_text(&ScalarValue::Bool(true)), "true");
        assert_eq!(set_value_edit_text(&ScalarValue::Int(42)), "42");
    }

    #[test]
    fn set_value_edit_survives_deleting_quotes() {
        let mut value = ScalarValue::String(String::new());
        let mut text = set_value_edit_text(&value);
        assert_eq!(text, "");
        text.push('\'');
        value = ScalarValue::String(text.clone());
        assert_eq!(set_value_edit_text(&value), "'");
        text.pop();
        value = ScalarValue::String(text);
        assert_eq!(set_value_edit_text(&value), "");

        value = ScalarValue::String("true".into());
        text = set_value_edit_text(&value);
        assert_eq!(text, "true");
        // User wraps in quotes then deletes them — display must stay identity.
        text = format!("'{text}'");
        value = ScalarValue::String(text.clone());
        assert_eq!(set_value_edit_text(&value), "'true'");
        text.pop();
        value = ScalarValue::String(text.clone());
        assert_eq!(set_value_edit_text(&value), "'true");
        text.remove(0);
        value = ScalarValue::String(text);
        assert_eq!(set_value_edit_text(&value), "true");
    }
}
