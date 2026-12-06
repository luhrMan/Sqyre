//! Control-flow action editors (loop, while, if, for-each-row, break/continue).

use super::edit_fields::{condition_editor, list_columns_editor, scalar_field};
use crate::action_tooltip::sections::{tip_section, tip_wrapped_section};
use crate::paint_ctx::VarTheme;
use crate::pickers::options;
use eframe::egui;
use sqyre_domain::{
    ConditionBlock, KnownVariableNames, ListColumn, LoopJumpMode, Macro, ScalarValue,
};
use sqyre_persist::MAX_WHILE_MAX_ITERATIONS;
use sqyre_ui::help as h;
use sqyre_ui::widgets::{combo_str_labeled, drag_field, text_field};

pub(super) fn paint_loop_jump(ui: &mut egui::Ui, mode: &mut LoopJumpMode) {
    tip_wrapped_section(ui, |ui| {
        let mut mode_s = mode.as_str().to_string();
        combo_str_labeled(
            ui,
            egui_phosphor::regular::ARROWS_DOWN_UP,
            "Mode",
            h::LOOP_JUMP_MODE,
            &mut mode_s,
            options::LOOP_JUMP_MODES,
            "break",
        );
        *mode = LoopJumpMode::parse(&mode_s);
    });
}

pub(super) fn paint_loop(
    ui: &mut egui::Ui,
    name: &mut String,
    count: &mut ScalarValue,
    known_vars: &KnownVariableNames,
    is_dark: bool,
    active_macro: Option<&Macro>,
) {
    tip_wrapped_section(ui, |ui| {
        scalar_field(
            ui,
            egui_phosphor::regular::REPEAT,
            "Count",
            h::LOOP_COUNT,
            count,
            known_vars,
            is_dark,
            active_macro,
        );
        text_field(ui, egui_phosphor::regular::TEXT_T, "Name", h::NAME, name);
    });
}

pub(super) fn paint_while(
    ui: &mut egui::Ui,
    condition: &mut ConditionBlock,
    max_iterations: &mut i32,
    known_vars: &KnownVariableNames,
    is_dark: bool,
    active_macro: Option<&Macro>,
) {
    condition_editor(ui, condition, known_vars, is_dark, active_macro, |ui| {
        drag_field(
            ui,
            egui_phosphor::regular::REPEAT,
            "Max iterations",
            h::MAX_ITERATIONS,
            max_iterations,
            |d| d.speed(1).range(0..=MAX_WHILE_MAX_ITERATIONS),
        );
    });
}

pub(super) fn paint_conditional(
    ui: &mut egui::Ui,
    condition: &mut ConditionBlock,
    known_vars: &KnownVariableNames,
    is_dark: bool,
    active_macro: Option<&Macro>,
) {
    condition_editor(ui, condition, known_vars, is_dark, active_macro, |_| {});
}

/// Borrowed [`ActionKind::ForEachRow`] fields. Same pattern as detection
/// painters: the caller matches the variant; this only bundles `&mut`s.
///
/// [`ActionKind::ForEachRow`]: sqyre_domain::ActionKind::ForEachRow
pub(super) struct ForEachRowFields<'a> {
    pub name: &'a mut String,
    pub sources: &'a mut Vec<ListColumn>,
    pub start_row: &'a mut ScalarValue,
    pub end_row: &'a mut ScalarValue,
}

pub(super) fn paint_foreach_row(
    ui: &mut egui::Ui,
    fields: ForEachRowFields<'_>,
    theme: VarTheme<'_>,
    active_macro: Option<&Macro>,
) {
    let ForEachRowFields {
        name,
        sources,
        start_row,
        end_row,
    } = fields;
    tip_wrapped_section(ui, |ui| {
        text_field(ui, egui_phosphor::regular::TEXT_T, "Name", h::NAME, name);
        scalar_field(
            ui,
            egui_phosphor::regular::ARROW_UP,
            "Start row",
            h::FOREACH_START,
            start_row,
            theme.known_vars,
            theme.is_dark,
            active_macro,
        );
        scalar_field(
            ui,
            egui_phosphor::regular::ARROW_DOWN,
            "End row",
            h::FOREACH_END,
            end_row,
            theme.known_vars,
            theme.is_dark,
            active_macro,
        );
    });
    tip_section(ui, |ui| {
        list_columns_editor(ui, sources, theme.known_vars, theme.is_dark, active_macro);
    });
}
