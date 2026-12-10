//! Control-flow action editors (loop, while, if, for-each-row, break/continue).

use super::edit_fields::{condition_editor, list_columns_editor, scalar_field};
use crate::help as h;
use crate::layout::{card, wrapped_card};
use crate::paint_ctx::VarScope;
use crate::pickers::options;
use crate::widgets::{bounded_field, combo_str, text_field};
use crate::widgets::{FieldLabel, TextWidth};
use egui;
use sqyre_domain::field_spec;
use sqyre_domain::{ConditionBlock, ListColumn, LoopJumpMode, ScalarValue};

pub(super) fn paint_loop_jump(ui: &mut egui::Ui, mode: &mut LoopJumpMode) {
    wrapped_card(ui, |ui| {
        let mut mode_s = mode.as_str().to_string();
        combo_str(
            ui,
            FieldLabel::of(
                egui_phosphor::regular::ARROWS_DOWN_UP,
                field_spec!(LoopJump, "mode"),
                h::LOOP_JUMP_MODE,
            ),
            &mut mode_s,
            options::LOOP_JUMP_MODES,
            "break",
        );
        if let Some(parsed) = LoopJumpMode::try_parse(&mode_s) {
            *mode = parsed;
        }
    });
}

pub(super) fn paint_loop(
    ui: &mut egui::Ui,
    name: &mut String,
    count: &mut ScalarValue,
    vars: VarScope<'_>,
) {
    wrapped_card(ui, |ui| {
        scalar_field(
            ui,
            egui_phosphor::regular::REPEAT,
            field_spec!(Loop, "count"),
            h::LOOP_COUNT,
            count,
            vars,
        );
        text_field(
            ui,
            FieldLabel::of(
                egui_phosphor::regular::TEXT_T,
                field_spec!(Loop, "name"),
                h::NAME,
            ),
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
        bounded_field(
            ui,
            egui_phosphor::regular::REPEAT,
            field_spec!(bounded While, "maxiterations"),
            h::MAX_ITERATIONS,
            max_iterations,
            |d| d.speed(1),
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
    wrapped_card(ui, |ui| {
        text_field(
            ui,
            FieldLabel::of(
                egui_phosphor::regular::TEXT_T,
                field_spec!(ForEachRow, "name"),
                h::NAME,
            ),
            name,
            TextWidth::Standard,
        );
        scalar_field(
            ui,
            egui_phosphor::regular::ARROW_UP,
            field_spec!(ForEachRow, "startrow"),
            h::FOREACH_START,
            start_row,
            vars,
        );
        scalar_field(
            ui,
            egui_phosphor::regular::ARROW_DOWN,
            field_spec!(ForEachRow, "endrow"),
            h::FOREACH_END,
            end_row,
            vars,
        );
    });
    card(ui, |ui| {
        list_columns_editor(ui, sources, vars);
    });
}
