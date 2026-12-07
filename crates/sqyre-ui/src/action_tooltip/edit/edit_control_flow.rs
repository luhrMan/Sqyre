//! Control-flow action editors (loop, while, if, for-each-row, break/continue).

use super::edit_fields::{condition_editor, list_columns_editor, scalar_field};
use crate::action_tooltip::sections::{tip_section, tip_wrapped_section};
use crate::help as h;
use crate::paint_ctx::VarScope;
use crate::pickers::options;
use crate::widgets::{combo_str_labeled, drag_field, text_field};
use crate::widgets::{FieldLabel, TextWidth};
use egui;
use sqyre_domain::{ConditionBlock, ListColumn, LoopJumpMode, ScalarValue};
use sqyre_persist::MAX_WHILE_MAX_ITERATIONS;

pub(super) fn paint_loop_jump(ui: &mut egui::Ui, mode: &mut LoopJumpMode) {
    tip_wrapped_section(ui, |ui| {
        let mut mode_s = mode.as_str().to_string();
        combo_str_labeled(
            ui,
            FieldLabel::new(
                egui_phosphor::regular::ARROWS_DOWN_UP,
                "Mode",
                h::LOOP_JUMP_MODE,
            ),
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
    vars: VarScope<'_>,
) {
    tip_wrapped_section(ui, |ui| {
        scalar_field(
            ui,
            egui_phosphor::regular::REPEAT,
            "Count",
            h::LOOP_COUNT,
            count,
            vars,
        );
        text_field(
            ui,
            FieldLabel::new(egui_phosphor::regular::TEXT_T, "Name", h::NAME),
            name,
            TextWidth::Standard,
        );
    });
}

pub(super) fn paint_while(
    ui: &mut egui::Ui,
    condition: &mut ConditionBlock,
    max_iterations: &mut i32,
    vars: VarScope<'_>,
) {
    condition_editor(ui, condition, vars, |ui| {
        drag_field(
            ui,
            FieldLabel::new(
                egui_phosphor::regular::REPEAT,
                "Max iterations",
                h::MAX_ITERATIONS,
            ),
            max_iterations,
            |d| d.speed(1).range(0..=MAX_WHILE_MAX_ITERATIONS),
        );
    });
}

pub(super) fn paint_conditional(
    ui: &mut egui::Ui,
    condition: &mut ConditionBlock,
    vars: VarScope<'_>,
) {
    condition_editor(ui, condition, vars, |_| {});
}

/// Borrowed [`ActionKind::ForEachRow`] fields. Same pattern as detection
/// painters: the caller matches the variant; this only bundles `&mut`s.
///
/// [`ActionKind::ForEachRow`]: sqyre_domain::ActionKind::ForEachRow
pub(super) struct ForEachRowFields<'a> {
    pub name: &'a mut String,
    pub sources: &'a mut Vec<ListColumn>,
    pub(crate) start_row: &'a mut ScalarValue,
    pub(crate) end_row: &'a mut ScalarValue,
}

pub(super) fn paint_foreach_row(
    ui: &mut egui::Ui,
    fields: ForEachRowFields<'_>,
    vars: VarScope<'_>,
) {
    let ForEachRowFields {
        name,
        sources,
        start_row,
        end_row,
    } = fields;
    tip_wrapped_section(ui, |ui| {
        text_field(
            ui,
            FieldLabel::new(egui_phosphor::regular::TEXT_T, "Name", h::NAME),
            name,
            TextWidth::Standard,
        );
        scalar_field(
            ui,
            egui_phosphor::regular::ARROW_UP,
            "Start row",
            h::FOREACH_START,
            start_row,
            vars,
        );
        scalar_field(
            ui,
            egui_phosphor::regular::ARROW_DOWN,
            "End row",
            h::FOREACH_END,
            end_row,
            vars,
        );
    });
    tip_section(ui, |ui| {
        list_columns_editor(ui, sources, vars);
    });
}
