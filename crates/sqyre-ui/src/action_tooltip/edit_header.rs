//! Shared header chrome for tree action edit and Add Action defaults edit.

use crate::widgets::{save_row, ConfirmCancel};
use egui::{self, Color32};

/// Pill + optional subtitle + right-aligned Save, then separator. `error` becomes a
/// hover-disclosed icon beside the header text instead of its own line.
///
/// When `show_close` is set, a Close button sits at the right edge of the row.
pub(crate) fn paint_action_edit_header(
    ui: &mut egui::Ui,
    label: &str,
    pastel: Color32,
    subtitle: Option<&str>,
    error: Option<&str>,
    save_enabled: bool,
    show_close: bool,
) -> ConfirmCancel {
    let outcome = crate::layout::show_overflow(ui, "action_edit_header", 1.0, |ui| {
        let mut outcome = ConfirmCancel::None;
        ui.horizontal(|ui| {
            crate::tree::chrome::paint_pill(ui, label, pastel, true);
            if let Some(text) = subtitle {
                ui.label(text);
            }
            if let Some(err) = error {
                crate::widgets::status_icon(ui, crate::widgets::Severity::Error, err);
            }
            if show_close {
                // Close is the rightmost control; Save sits just to its left.
                crate::widgets::right_button_row(ui, |ui| {
                    if ui
                        .add(crate::widgets::Button::cancel(
                            crate::help::chrome::EDIT_TIP_CLOSE,
                        ))
                        .clicked()
                    {
                        outcome = ConfirmCancel::Cancel;
                    }
                    let row = save_row(ui, "Save", save_enabled);
                    if outcome == ConfirmCancel::None {
                        outcome = row;
                    }
                });
            } else {
                outcome = save_row(ui, "Save", save_enabled);
            }
        });
        outcome
    });
    crate::layout::section_separator(ui);
    outcome
}
