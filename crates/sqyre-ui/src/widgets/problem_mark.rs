//! The problem mark (`layout.md`): one warning triangle beside the
//! control or row that has a problem, never inside it. Red for an
//! error, orange for a warning; its tooltip says why.

use sqyre_theme::{Size, Theme};

use super::drawn::Points;
use super::icon::{action_icon, glyph, ActionIconSpec};
use crate::problem::{ProblemMark, Severity};

/// The room a mark takes beside what it marks; none for no mark.
pub(crate) fn problem_mark_width(ui: &egui::Ui, mark: Option<&ProblemMark>) -> f32 {
    mark.map_or(0.0, |_| mark_room(ui))
}

/// The room any mark takes.
pub(crate) fn mark_room(ui: &egui::Ui) -> f32 {
    Size::Icon.points() + ui.spacing().item_spacing.x
}

/// Paint `mark` with its tooltip.
pub(crate) fn problem_mark(ui: &mut egui::Ui, theme: &Theme, mark: &ProblemMark) -> egui::Response {
    let palette = theme.palette();
    let color = match mark.severity() {
        Severity::Error => palette.danger,
        Severity::Warning => palette.warning,
    };
    let response = action_icon(
        ui,
        &ActionIconSpec::Glyph(glyph::WARNING),
        Points::from(Size::Icon),
        crate::shell::to_egui_color(color),
    );
    super::labeled(&response, egui::Role::Label, true, mark.text());
    crate::surface::tip(ui, &response, mark.text());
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
            problem_mark(ui, theme, mark);
        }
        shown
    })
}
