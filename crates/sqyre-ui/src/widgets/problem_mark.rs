//! The problem mark (`layout.md`): one warning triangle beside the
//! control or row that has a problem, never inside it. Red for an
//! error, orange for a warning; its tooltip says why. A click goes
//! to the problem it stands for.

use sqyre_theme::Theme;

use super::button::{icon_button_tipped, ButtonKind};
use super::icon::{glyph, ActionIconSpec};
use crate::intent::Intent;
use crate::problem::{ProblemMark, Severity};

/// The room a mark takes beside what it marks; none for no mark.
pub(crate) fn problem_mark_width(ui: &egui::Ui, mark: Option<&ProblemMark>) -> f32 {
    mark.map_or(0.0, |_| super::bare_icon_width(ui))
}

/// The icon of a problem mark.
pub(crate) const MARK_ICON: ActionIconSpec = ActionIconSpec::Glyph(glyph::WARNING);

/// How `mark` is tinted: red for an error, orange for a warning.
pub(crate) fn mark_kind(mark: &ProblemMark) -> ButtonKind {
    match mark.severity() {
        Severity::Error => ButtonKind::Danger,
        Severity::Warning => ButtonKind::Warning,
    }
}

/// Paint `mark` with its tooltip. A click asks to go to its problem.
pub(crate) fn problem_mark(
    ui: &mut egui::Ui,
    theme: &Theme,
    mark: &ProblemMark,
    intents: &mut Vec<Intent>,
) -> egui::Response {
    let response = icon_button_tipped(
        ui,
        &MARK_ICON,
        mark.text(),
        mark_kind(mark),
        theme,
        true,
        mark.text(),
    );
    if response.clicked() {
        intents.push(Intent::GoTo(mark.target().clone()));
    }
    response
}

/// A list row with its mark after it. The row keeps its own width and
/// gives the mark its room, so a long label is cut short before it.
/// The nesting is the same with and without a mark: a row that gains
/// one keeps its keyboard focus.
pub(crate) fn marked_row<R>(
    ui: &mut egui::Ui,
    theme: &Theme,
    mark: Option<&ProblemMark>,
    intents: &mut Vec<Intent>,
    row: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    crate::layout::centred_row(ui, |ui| {
        let room = (ui.available_width() - problem_mark_width(ui, mark)).max(0.0);
        let shown = ui
            .scope(|ui| {
                ui.set_max_width(room);
                row(ui)
            })
            .inner;
        if let Some(mark) = mark {
            problem_mark(ui, theme, mark, intents);
        }
        shown
    })
}
