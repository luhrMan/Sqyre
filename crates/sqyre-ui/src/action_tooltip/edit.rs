//! Staged field editors and draft apply (preserve `subactions`).

mod edit_control_flow;
mod edit_detect;
mod edit_fields;
mod edit_navigate;
mod edit_pickers;
#[cfg(test)]
mod every_type_test;

use self::edit_fields::{
    assignments_editor, chord_hotkey_field, prompt_questions_editor, scalar_field, var_ref_field,
};
use self::edit_pickers::{
    cells_picker_row, paint_coord_preview, picker_display_row, point_picker_row,
};
use super::sections::tip_advanced;
use crate::icons::cache::IconCache;
use crate::layout::{card, wrapped_card};
use crate::layout::{wrap_unit, wrapped_row};
use crate::paint_ctx::{EditFieldsCtx, RecordBridges};
use crate::pickers::{self, ActivePicker};
use crate::widgets::{bounded_field, combo_enum, text_field, W_TEXT, W_VAR};
use crate::widgets::{FieldLabel, TextWidth};
use crate::{help, help as h};
use egui;
use sqyre_domain::field_spec;
use sqyre_domain::CoordKind;
use sqyre_domain::{Action, ActionKind, ItemSortBy, ItemSortThen};
use sqyre_persist::CatalogView;

/// Why a tooltip-edit draft cannot be applied to live.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ApplyDraftError {
    /// Draft `ActionId` differs from live `ActionId`.
    #[error("draft id {draft} != live id {live}")]
    IdMismatch { draft: String, live: String },
    /// Action kind cannot change in tooltip edit.
    #[error("cannot change action type in tooltip edit")]
    TypeChange,
}

/// Copy draft fields onto `live`, keeping `live`'s then/else children.
pub(crate) fn apply_draft_preserving_children(
    live: &mut Action,
    draft: Action,
) -> Result<(), ApplyDraftError> {
    if live.id != draft.id {
        return Err(ApplyDraftError::IdMismatch {
            draft: draft.id.as_str().to_string(),
            live: live.id.as_str().to_string(),
        });
    }
    if std::mem::discriminant(&live.kind) != std::mem::discriminant(&draft.kind) {
        return Err(ApplyDraftError::TypeChange);
    }
    let preserved_then = live.children().to_vec();
    let preserved_else = live.else_children().map(|c| c.to_vec()).unwrap_or_default();
    live.kind = draft.kind;
    if let Some(kids) = live.children_mut() {
        *kids = preserved_then;
    }
    if let Some(kids) = live.else_children_mut() {
        *kids = preserved_else;
    }
    Ok(())
}

pub(crate) fn paint_edit_fields(
    ui: &mut egui::Ui,
    draft: &mut Action,
    picker: &mut ActivePicker,
    ctx: &mut EditFieldsCtx<'_>,
) {
    let EditFieldsCtx {
        paint,
        bridges,
        vars,
        macros: _macros,
    } = ctx;
    let RecordBridges {
        chord_record,
        macro_hotkeys,
        screen_click,
    } = bridges;
    let vars = *vars;
    let theme = vars.theme;
    match &mut draft.kind {
        ActionKind::LoopJump { mode } => edit_control_flow::paint_loop_jump(ui, mode),
        ActionKind::Wait {
            mode,
            time,
            message,
            continue_key,
            pass_through,
        } => {
            wrapped_card(ui, |ui| {
                combo_enum(
                    ui,
                    FieldLabel::of(
                        egui_phosphor::regular::TIMER,
                        field_spec!(Wait, "waitmode"),
                        h::WAIT_TIMING,
                    ),
                    mode,
                    sqyre_domain::WaitMode::ALL,
                    sqyre_domain::WaitMode::label,
                );
            });
            match *mode {
                sqyre_domain::WaitMode::Timed => {
                    wrapped_card(ui, |ui| {
                        scalar_field(
                            ui,
                            egui_phosphor::regular::TIMER,
                            field_spec!(Wait, "time"),
                            h::WAIT_TIME,
                            time,
                            vars,
                        );
                    });
                }
                sqyre_domain::WaitMode::ContinueKey => {
                    card(ui, |ui| {
                        var_ref_field(
                            ui,
                            egui_phosphor::regular::CHAT_TEXT,
                            field_spec!(Wait, "message"),
                            message,
                            h::WAIT_CONTINUE_MESSAGE,
                            W_TEXT,
                            vars,
                        );
                    });
                    card(ui, |ui| {
                        chord_hotkey_field(
                            ui,
                            egui_phosphor::regular::KEYBOARD,
                            field_spec!(Wait, "continuekey"),
                            h::WAIT_CONTINUE_KEYS,
                            continue_key,
                            !chord_record.is_open(),
                            || {
                                chord_record.open(
                                    macro_hotkeys,
                                    crate::record::target::ChordRecordTarget::Inferred,
                                );
                            },
                        );
                    });
                    wrapped_card(ui, |ui| {
                        ui.add(
                            crate::widgets::Checkbox::new(
                                pass_through,
                                field_spec!(Wait, "passthrough").label,
                            )
                            .tip(h::WAIT_PASS_THROUGH),
                        );
                    });
                }
            }
        }
        ActionKind::Click { button, state } => {
            card(ui, |ui| {
                // `ui.horizontal` starts at interact_size.y and grows to the
                // mouse/slider — not `with_layout(… Align::Center)`, which fills
                // ScrollArea's unbounded height and ratchets the tip to the screen.
                ui.horizontal(|ui| {
                    help::tip(
                        crate::widgets::click_button_picker(ui, button),
                        h::CLICK_BUTTON,
                    );
                    crate::widgets::press_state_column(ui, state, h::CLICK_STATE);
                });
            });
        }
        ActionKind::Key { key, state } => {
            wrapped_card(ui, |ui| {
                combo_enum(
                    ui,
                    FieldLabel::of(egui_phosphor::regular::KEY, field_spec!(Key, "key"), h::KEY),
                    key,
                    sqyre_domain::Key::ALL,
                    sqyre_domain::Key::as_str,
                );
                // Own unit so the button wraps below the field instead of
                // overflowing the tip's clip on narrow panels.
                wrap_unit(ui, |ui| {
                    if ui
                        .add_enabled(
                            !chord_record.is_open(),
                            crate::widgets::Button::record("Record a key"),
                        )
                        .clicked()
                    {
                        chord_record
                            .open(macro_hotkeys, crate::record::target::ChordRecordTarget::Key);
                    }
                });
                wrap_unit(ui, |ui| {
                    crate::widgets::press_state_column(ui, state, h::KEY_STATE);
                });
            });
        }
        ActionKind::Type { text, delay_ms } => {
            wrapped_card(ui, |ui| {
                var_ref_field(
                    ui,
                    egui_phosphor::regular::KEYBOARD,
                    field_spec!(Type, "text"),
                    text,
                    h::TYPE_TEXT,
                    W_VAR,
                    vars,
                );
                bounded_field(
                    ui,
                    egui_phosphor::regular::TIMER,
                    field_spec!(bounded Type, "delayms"),
                    h::TYPE_DELAY,
                    delay_ms,
                    |d| d.speed(1),
                );
            });
        }
        ActionKind::Move {
            point,
            smooth,
            smooth_low,
            smooth_high,
            smooth_delay_ms,
        } => {
            card(ui, |ui| {
                point_picker_row(ui, &mut *paint, point, picker);
                paint_coord_preview(ui, paint.catalog, paint.previews, point, CoordKind::Point);
            });
            wrapped_card(ui, |ui| {
                ui.add(
                    crate::widgets::Checkbox::new(smooth, field_spec!(Move, "smooth").label)
                        .tip(h::MOVE_SMOOTH),
                );
            });
            // The smooth curve is unused (and hidden) while Smooth is off.
            if *smooth {
                tip_advanced(ui, |ui| {
                    wrapped_card(ui, |ui| {
                        bounded_field(
                            ui,
                            egui_phosphor::regular::TIMER,
                            field_spec!(bounded Move, "smoothlow"),
                            h::MOVE_SMOOTH_LOW,
                            smooth_low,
                            |d| d.speed(0.01),
                        );
                        bounded_field(
                            ui,
                            egui_phosphor::regular::TIMER,
                            field_spec!(bounded Move, "smoothhigh"),
                            h::MOVE_SMOOTH_HIGH,
                            smooth_high,
                            |d| d.speed(0.01),
                        );
                        bounded_field(
                            ui,
                            egui_phosphor::regular::TIMER,
                            field_spec!(bounded Move, "smoothdelayms"),
                            h::MOVE_SMOOTH_DELAY,
                            smooth_delay_ms,
                            |d| d.speed(1),
                        );
                    });
                });
            }
        }
        ActionKind::FocusWindow {
            process_path,
            window_title,
            previous,
        } => {
            wrapped_card(ui, |ui| {
                ui.add(
                    crate::widgets::Checkbox::new(
                        previous,
                        field_spec!(FocusWindow, "previous").label,
                    )
                    .tip(h::FOCUS_PREVIOUS),
                );
            });
            // Stack vertically; path wraps so long executables stay inside the tip.
            if !*previous {
                card(ui, |ui| {
                    crate::widgets::text_field(
                        ui,
                        FieldLabel::of(
                            crate::icons::WINDOW,
                            field_spec!(FocusWindow, "windowtitle"),
                            h::FOCUS_TITLE,
                        ),
                        window_title,
                        TextWidth::Fill,
                    );
                    let mut pick = false;
                    crate::layout::pair_leading(
                        ui,
                        |ui| {
                            pick = crate::widgets::entity_pick_button(
                                ui,
                                egui_phosphor::regular::TERMINAL_WINDOW,
                                "Pick process window…",
                            )
                            .clicked();
                        },
                        |ui| {
                            crate::icons::cache::paint_leading_process_icon(
                                ui,
                                paint.icons,
                                process_path,
                                window_title,
                            );
                            // Paths never contain newlines; disable Return so Enter
                            // doesn't insert one. Multiline still wraps soft-breaks.
                            if process_path.contains(['\n', '\r']) {
                                process_path.retain(|c| c != '\n' && c != '\r');
                            }
                            let width = crate::widgets::fields::finite_room(ui).max(24.0);
                            let path_rows = path_wrap_rows(width, process_path);
                            ui.add(
                                crate::widgets::TextEdit::multiline(process_path)
                                    .width(crate::widgets::TextWidth::Fixed(width))
                                    .rows(path_rows)
                                    .return_key(None)
                                    .hint("/path/to/app")
                                    .tip(h::FOCUS_PROCESS),
                            );
                        },
                    );
                    if pick {
                        *picker = pickers::open_window_picker(process_path, window_title);
                    }
                });
            }
        }
        ActionKind::RunMacro { macro_name } => {
            wrapped_card(ui, |ui| {
                if picker_display_row(
                    ui,
                    crate::icons::MACRO,
                    field_spec!(RunMacro, "macroname"),
                    h::RUN_MACRO,
                    macro_name.as_str(),
                ) {
                    *picker = ActivePicker::Macro {
                        search: String::new(),
                        value: macro_name.clone(),
                        scroll_to_selection: true,
                    };
                }
            });
        }
        ActionKind::Prompt { message, questions } => {
            card(ui, |ui| {
                var_ref_field(
                    ui,
                    egui_phosphor::regular::CHAT_TEXT,
                    field_spec!(Prompt, "message"),
                    message,
                    h::PROMPT_MESSAGE,
                    W_TEXT,
                    vars,
                );
            });
            card(ui, |ui| {
                prompt_questions_editor(ui, questions, theme);
            });
        }
        ActionKind::SetVariable { assignments } => {
            card(ui, |ui| {
                assignments_editor(ui, assignments, vars);
            });
        }
        ActionKind::SaveVariable {
            variable_name,
            destination,
            append,
            append_newline,
        } => {
            wrapped_card(ui, |ui| {
                crate::vars::pills::var_name_text_edit(
                    ui,
                    egui_phosphor::regular::BRACKETS_CURLY,
                    field_spec!(SaveVariable, "variablename").label,
                    variable_name,
                    theme,
                    W_VAR,
                    h::SAVE_VAR,
                );
                var_ref_field(
                    ui,
                    egui_phosphor::regular::FOLDER,
                    field_spec!(SaveVariable, "destination"),
                    destination,
                    h::SAVE_DEST,
                    W_VAR,
                    vars,
                );
            });
            wrapped_card(ui, |ui| {
                ui.add(
                    crate::widgets::Checkbox::new(
                        append,
                        field_spec!(SaveVariable, "append").label,
                    )
                    .tip(h::SAVE_APPEND),
                );
                ui.add(
                    crate::widgets::Checkbox::new(
                        append_newline,
                        field_spec!(SaveVariable, "appendnewline").label,
                    )
                    .tip(h::SAVE_NEWLINE),
                );
            });
        }
        ActionKind::Loop { name, count, .. } => {
            edit_control_flow::paint_loop(ui, name, count, vars);
        }
        ActionKind::While {
            condition,
            max_iterations,
            ..
        } => {
            edit_control_flow::paint_while(ui, condition, max_iterations, vars);
        }
        ActionKind::Conditional { condition, .. } => {
            edit_control_flow::paint_conditional(ui, condition, vars);
        }
        ActionKind::ForEachRow {
            name,
            sources,
            start_row,
            end_row,
            ..
        } => {
            edit_control_flow::paint_foreach_row(
                ui,
                edit_control_flow::ForEachRowFields {
                    name,
                    sources,
                    start_row,
                    end_row,
                },
                vars,
            );
        }
        ActionKind::ForEachCell { name, cells, .. } => {
            wrapped_card(ui, |ui| {
                text_field(
                    ui,
                    FieldLabel::of(
                        egui_phosphor::regular::TEXT_T,
                        field_spec!(ForEachCell, "name"),
                        h::NAME,
                    ),
                    name,
                    TextWidth::Standard,
                );
            });
            card(ui, |ui| {
                cells_picker_row(ui, &mut *paint, cells, picker);
                paint_coord_preview(
                    ui,
                    paint.catalog,
                    paint.previews,
                    cells,
                    CoordKind::SearchArea,
                );
            });
        }
        ActionKind::ImageSearch(d) => {
            edit_detect::paint_image_search_fields(ui, &mut *paint, picker, theme, d);
        }
        ActionKind::Ocr(d) => {
            edit_detect::paint_ocr_fields(ui, &mut *paint, picker, vars, d);
        }
        ActionKind::FindPixel(d) => {
            edit_detect::paint_find_pixel_fields(ui, &mut *paint, picker, vars, screen_click, d);
        }
        ActionKind::NavigateSelect(data) => {
            edit_navigate::paint_navigate_select(
                ui,
                &mut *paint,
                theme,
                data,
                chord_record,
                macro_hotkeys,
            );
        }
        ActionKind::NavigateKey {
            name,
            chord,
            exit,
            subactions: _,
        } => {
            wrapped_card(ui, |ui| {
                text_field(
                    ui,
                    FieldLabel::of(
                        egui_phosphor::regular::TEXT_T,
                        field_spec!(NavigateKey, "name"),
                        h::NAME,
                    ),
                    name,
                    TextWidth::Standard,
                );
                ui.add(
                    crate::widgets::Checkbox::new(exit, field_spec!(NavigateKey, "exit").label)
                        .tip(h::NAV_KEY_EXIT),
                );
            });
            card(ui, |ui| {
                let record_enabled = !chord_record.is_open();
                chord_hotkey_field(
                    ui,
                    egui_phosphor::regular::KEYBOARD,
                    field_spec!(NavigateKey, "chord"),
                    h::NAV_KEY_CHORD,
                    chord,
                    record_enabled,
                    || {
                        chord_record.open(
                            macro_hotkeys,
                            crate::record::target::ChordRecordTarget::Inferred,
                        );
                    },
                );
            });
        }
    }
}

fn targets_editor(
    ui: &mut egui::Ui,
    catalog: CatalogView<'_>,
    icons: &mut IconCache,
    edit: TargetsSortEdit<'_>,
    picker: &mut ActivePicker,
) {
    let TargetsSortEdit {
        targets,
        target_tags,
        sort_by,
        sort_then,
        tag_priority,
    } = edit;
    wrapped_row(ui, |ui| {
        help::tip(ui.strong("Items"), h::IS_ITEMS);
        if crate::widgets::entity_pick_button(ui, crate::icons::ITEM, h::IS_ITEMS).clicked() {
            *picker = ActivePicker::Items {
                search: String::new(),
                staged: targets.clone(),
                staged_tags: Some(target_tags.clone()),
                inclusion_sort: Some(pickers::ItemsPickSort {
                    sort_by: *sort_by,
                    sort_then: *sort_then,
                    tag_priority: tag_priority.clone(),
                }),
            };
        }
        combo_enum(
            ui,
            FieldLabel::of(
                egui_phosphor::regular::SORT_ASCENDING,
                field_spec!(ImageSearch, "sortby"),
                h::IS_SEARCH_SORTING,
            ),
            sort_by,
            ItemSortBy::ALL,
            ItemSortBy::label,
        );
        if *sort_by != ItemSortBy::Manual {
            combo_enum(
                ui,
                FieldLabel::of(
                    egui_phosphor::regular::ARROWS_DOWN_UP,
                    field_spec!(ImageSearch, "sortthen"),
                    h::IS_SORT_THEN,
                ),
                sort_then,
                ItemSortThen::ALL,
                ItemSortThen::label,
            );
        }
    });
    if *sort_by == ItemSortBy::Tags {
        let suggestions = item_tag_suggestions(ui.ctx(), catalog, targets, target_tags);
        let draft_id = ui.id().with("image_search_tag_priority_draft");
        let mut draft = ui
            .ctx()
            .data(|d| d.get_temp::<String>(draft_id))
            .unwrap_or_default();
        crate::layout::Section::sub(field_spec!(ImageSearch, "tagpriority").label)
            .tip(h::IS_TAG_PRIORITY)
            .header(ui);
        let program_icons = icons.program_name_icons(ui.ctx(), catalog);
        let edit = crate::widgets::tag_chip_editor(
            ui,
            tag_priority,
            &mut draft,
            &suggestions,
            crate::widgets::TagChipOptions {
                enabled: true,
                show_add_button: true,
                label_name: None,
                draft_hover: Some(h::IS_TAG_PRIORITY),
                draft_hint: None,
                reorderable: true,
                signed_filters: false,
                single_row: false,
                locked: &[],
                locked_hover: None,
                program_icons: Some(&program_icons),
                draft_width: None,
                draft_id: None,
            },
        );
        let _ = edit;
        ui.ctx().data_mut(|d| d.insert_temp(draft_id, draft));
    }
    let mut remove: Option<usize> = None;
    let mut reorder: Option<(usize, usize)> = None;
    let mut on_remove = |i| {
        remove = Some(i);
    };
    let mut on_reorder = |from: usize, to: usize| {
        reorder = Some((from, to));
    };
    // Drag-reorder only when the grid is exactly the explicit target list
    // (tag expansion would make display indices disagree with stored order).
    let allow_reorder = target_tags.is_empty();
    // Tag-filter matches are not stored in `targets`; Remove would be a no-op.
    let is_removable = |t: &str| targets.iter().any(|explicit| explicit == t);
    crate::tree::chrome::paint_image_search_inclusion(
        ui,
        catalog,
        icons,
        crate::tree::chrome::ImageSearchInclusion {
            targets,
            target_tags,
            sort_by: *sort_by,
            sort_then: *sort_then,
            tag_priority,
            items_kind: pickers::IconGridKind::Targets { removable: true },
        },
        pickers::IconGridOps {
            on_remove: Some(&mut on_remove),
            on_reorder: allow_reorder.then_some(&mut on_reorder),
            is_removable: Some(&is_removable),
            ..Default::default()
        },
    );
    if remove.is_some() || reorder.is_some() {
        // Snapshot before either mutation so a remove index still names the painted row.
        let display = crate::tree::chrome::cached_sorted_image_search_targets(
            ui.ctx(),
            catalog,
            targets,
            target_tags,
            *sort_by,
            *sort_then,
            tag_priority,
        );
        if let Some((from, to)) = reorder {
            let infos = target_sort_infos(catalog, &display);
            let _ = sqyre_domain::apply_display_reorder(
                targets,
                sort_by,
                *sort_then,
                tag_priority,
                &infos,
                from,
                to,
            );
        }
        if let Some(i) = remove {
            if let Some(target) = display.get(i) {
                targets.retain(|t| t != target);
            }
        }
    }
}

struct TargetsSortEdit<'a> {
    targets: &'a mut Vec<String>,
    target_tags: &'a mut Vec<String>,
    sort_by: &'a mut ItemSortBy,
    sort_then: &'a mut ItemSortThen,
    tag_priority: &'a mut Vec<String>,
}

fn target_sort_infos(
    catalog: CatalogView<'_>,
    targets: &[String],
) -> Vec<sqyre_domain::ItemSortInfo> {
    targets
        .iter()
        .map(|target| {
            let (name, tags) = pickers::item_tooltip_parts(catalog, target);
            let (rows, cols) = catalog
                .item_meta(target)
                .map(|m| (m.rows, m.cols))
                .unwrap_or((1, 1));
            sqyre_domain::ItemSortInfo::from_parts(target.clone(), name, rows, cols, tags)
        })
        .collect()
}

fn item_tag_suggestions(
    ctx: &egui::Context,
    catalog: CatalogView<'_>,
    targets: &[String],
    target_tags: &[String],
) -> Vec<String> {
    let mut tags = Vec::new();
    for target in crate::tree::chrome::cached_sorted_image_search_targets(
        ctx,
        catalog,
        targets,
        target_tags,
        ItemSortBy::Manual,
        ItemSortThen::ListOrder,
        &[],
    ) {
        let (_, item_tags) = pickers::item_tooltip_parts(catalog, &target);
        for tag in item_tags {
            if !tags.iter().any(|t| t == &tag) {
                tags.push(tag);
            }
        }
    }
    for tag in target_tags {
        if let Some(name) = sqyre_domain::tag_filter_name(tag) {
            if !tags.iter().any(|t| t == &name) {
                tags.push(name);
            }
        }
    }
    tags.sort_by_key(|t| t.to_ascii_lowercase());
    tags
}

/// Soft-wrap row count for a process path in the Focus Window tip.
fn path_wrap_rows(available_width: f32, path: &str) -> usize {
    // ~7px per monospace-ish char at default tip font size; clamp so the tip
    // stays compact for short paths and readable for Steam/Proton-length ones.
    let chars_per_line = (available_width / 7.0).floor().max(24.0) as usize;
    let len = path.chars().count().max(1);
    len.div_ceil(chars_per_line).clamp(1, 4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{PressState, ScalarValue};

    #[test]
    fn apply_rejects_type_change() {
        let mut live = Action::new(ActionKind::timed_wait(ScalarValue::Int(1)));
        let draft = Action {
            id: live.id,
            disabled: false,
            else_enabled: None,
            kind: ActionKind::Click {
                button: sqyre_domain::ClickButton::Left,
                state: PressState::Down,
            },
        };
        assert!(apply_draft_preserving_children(&mut live, draft).is_err());
    }

    #[test]
    fn edit_tip_paints_include_and_exclude_summary() {
        use sqyre_persist::CatalogView;

        let cat = crate::tree::chrome::inclusion_demo_catalog();
        let ctx = egui::Context::default();
        let mut icons = crate::icons::cache::IconCache::new();
        let mut targets = Vec::new();
        let mut target_tags = vec!["+consumable".into(), "-junk".into()];
        let mut sort_by = ItemSortBy::Name;
        let mut sort_then = ItemSortThen::NameAsc;
        let mut tag_priority = Vec::new();
        let mut picker = ActivePicker::None;
        let out = crate::widgets::test_util::paint(
            &ctx,
            crate::tree::chrome::inclusion_test_input(),
            |ui| {
                ui.set_width(480.0);
                targets_editor(
                    ui,
                    CatalogView::from(&cat),
                    &mut icons,
                    TargetsSortEdit {
                        targets: &mut targets,
                        target_tags: &mut target_tags,
                        sort_by: &mut sort_by,
                        sort_then: &mut sort_then,
                        tag_priority: &mut tag_priority,
                    },
                    &mut picker,
                );
            },
        );
        crate::tree::chrome::assert_painted_inclusion(&out);
    }
}
