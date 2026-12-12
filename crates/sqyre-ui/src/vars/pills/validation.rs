//! Entry validation: level, icon, stroke, and tooltip.

use super::*;

/// Severity of a validated entry. Error beats warning beats none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ValidationLevel {
    None,
    Warning,
    Error,
}

/// Severity and message carried by a validated entry.
pub(crate) fn validation_level(v: &EntryCheck) -> ValidationLevel {
    match v {
        EntryCheck::Ok => ValidationLevel::None,
        EntryCheck::Warn(_) => ValidationLevel::Warning,
        EntryCheck::Error(_) => ValidationLevel::Error,
    }
}

/// Trailing error/warning icon.
pub(crate) fn paint_entry_validation_icon(ui: &mut egui::Ui, v: &EntryCheck) {
    match v {
        EntryCheck::Ok => {}
        EntryCheck::Warn(message) => {
            crate::widgets::status_icon(ui, crate::widgets::Severity::Warn, message);
        }
        EntryCheck::Error(error) => {
            let message = error.to_string();
            crate::widgets::status_icon(ui, crate::widgets::Severity::Error, &message);
        }
    }
}

/// Stroke color for compact validated chips (error > warning > none).
pub(crate) fn entry_validation_stroke(v: &EntryCheck) -> Option<Stroke> {
    match validation_level(v) {
        ValidationLevel::Error => Some(Stroke::new(
            crate::theme::STROKE_MARK,
            crate::theme::tokens().danger,
        )),
        ValidationLevel::Warning => Some(Stroke::new(
            crate::theme::STROKE_MARK,
            crate::theme::tokens().warning,
        )),
        ValidationLevel::None => None,
    }
}

/// Hover tip for a validated entry.
pub(crate) fn entry_validation_tip(v: &EntryCheck) -> Option<String> {
    match v {
        EntryCheck::Ok => None,
        EntryCheck::Warn(message) => Some(message.clone()),
        EntryCheck::Error(error) => Some(error.to_string()),
    }
}
