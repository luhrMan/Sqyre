//! Android screen-recording consent gate shown when a screen-reading macro is
//! asked to run without MediaProjection consent.

use crate::widgets::{ConfirmCancel, ConfirmChoice, ConfirmKind};

/// Where the consent gate is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectionGate {
    /// The modal is explaining; the system dialog has not been fired yet.
    Ask,
    /// The consent dialog was fired — waiting for Running (grant) or Stopped.
    Waiting,
    /// The dialog was dismissed without consent; offer a retry.
    Denied,
}

/// What the gate asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateIntent {
    /// Fire the system consent dialog (Continue / Try again).
    Request,
    Cancel,
}

/// Paint the gate modal for `macro_name` in `state`.
pub fn show_projection_gate(
    ctx: &egui::Context,
    macro_name: &str,
    state: ProjectionGate,
) -> Option<GateIntent> {
    let id = egui::Id::new("sqyre_projection_run_gate");
    let mut request = false;
    let mut cancel = false;
    crate::layout::show_modal_popup(ctx, id, |ui, _| {
        ui.label(
            egui::RichText::new("Screen recording needed")
                .strong()
                .heading(),
        );
        match state {
            ProjectionGate::Ask => {
                ui.label(
                    egui::RichText::new(format!(
                        "\"{macro_name}\" reads the screen — image search, OCR, and \
                             find pixel can't see it without recording."
                    ))
                    .weak(),
                );
                ui.label(
                    egui::RichText::new(
                        "Android will ask to record the screen. The macro starts right \
                             after it is allowed.",
                    )
                    .weak()
                    .small(),
                );
                match crate::widgets::confirm_cancel_row(ui, "Continue", true) {
                    ConfirmCancel::Confirm => request = true,
                    ConfirmCancel::Cancel => cancel = true,
                    ConfirmCancel::None => {}
                }
            }
            ProjectionGate::Waiting => {
                ui.horizontal(|ui| {
                    crate::widgets::brand_spinner(ui);
                    ui.weak("Waiting for Android's screen recording prompt…");
                });
                cancel = crate::widgets::dismiss_row(ui, true);
            }
            ProjectionGate::Denied => {
                crate::widgets::status_icon(
                    ui,
                    crate::widgets::Severity::Warn,
                    "Screen recording was declined.",
                );
                ui.label(
                    egui::RichText::new(format!("\"{macro_name}\" cannot run without it."))
                        .weak()
                        .small(),
                );
                match crate::widgets::confirm_choice_row(
                    ui,
                    &[("Try again", ConfirmKind::Primary)],
                    Some(0),
                ) {
                    ConfirmChoice::Choice(0) => request = true,
                    ConfirmChoice::Cancel => cancel = true,
                    ConfirmChoice::Choice(_) | ConfirmChoice::None => {}
                }
            }
        }
    });

    if cancel {
        Some(GateIntent::Cancel)
    } else if request {
        Some(GateIntent::Request)
    } else {
        None
    }
}
