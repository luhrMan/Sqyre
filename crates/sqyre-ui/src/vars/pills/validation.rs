//! Entry validation: level, icon, stroke, and tooltip.

use super::*;

/// Severity of a validated entry. Error beats warning beats none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ValidationLevel {
    None,
    Warning,
    Error,
}

/// Single predicate for a validated entry: error iff `error` non-empty;
/// warning iff `warning` non-empty and no error; error > warning > none.
pub(crate) fn validation_level(v: &EntryValidation) -> ValidationLevel {
    if !v.error.is_empty() {
        ValidationLevel::Error
    } else if !v.warning.is_empty() {
        ValidationLevel::Warning
    } else {
        ValidationLevel::None
    }
}

/// Trailing error/warning icon. Errors take priority.
pub(crate) fn paint_entry_validation_icon(ui: &mut egui::Ui, v: &EntryValidation) {
    match validation_level(v) {
        ValidationLevel::Error => {
            crate::widgets::status_icon(ui, crate::widgets::Severity::Error, v.error.as_str());
        }
        ValidationLevel::Warning => {
            crate::widgets::status_icon(ui, crate::widgets::Severity::Warn, v.warning.as_str());
        }
        ValidationLevel::None => {}
    }
}

/// Stroke color for compact validated chips (error > warning > none).
pub(crate) fn entry_validation_stroke(v: &EntryValidation) -> Option<Stroke> {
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

/// Hover tip for a validated entry (error preferred).
pub(crate) fn entry_validation_tip(v: &EntryValidation) -> Option<&str> {
    match validation_level(v) {
        ValidationLevel::Error => Some(v.error.as_str()),
        ValidationLevel::Warning => Some(v.warning.as_str()),
        ValidationLevel::None => None,
    }
}
