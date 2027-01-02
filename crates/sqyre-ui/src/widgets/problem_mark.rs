//! The problem mark (`layout.md`): one warning triangle beside the
//! control or row that has a problem, never inside it. Red for an
//! error, orange for a warning; its tooltip says why. A click goes
//! to the problem it stands for.

use sqyre_theme::{Size, Theme};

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
    go_on_click(&response, mark, intents);
    response
}

/// A click on `mark`, shown as `response`, asks to go to its problem.
fn go_on_click(response: &egui::Response, mark: &ProblemMark, intents: &mut Vec<Intent>) {
    if response.clicked() {
        intents.push(Intent::GoTo(mark.target().clone()));
    }
}

/// A list row with its mark after it. The row keeps its own width and
/// gives the mark its room, so a long label is cut short before it.
/// The nesting is the same with and without a mark: a row that gains
/// one keeps its keyboard focus. A row that shows only its icon, in a
/// panel too narrow for more, has the mark small beside it, at the
/// panel's edge (`layout.md`).
pub(crate) fn marked_row<R>(
    ui: &mut egui::Ui,
    theme: &Theme,
    mark: Option<&ProblemMark>,
    intents: &mut Vec<Intent>,
    row: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    crate::layout::centred_row(ui, |ui| {
        let narrow = crate::layout::narrow(ui);
        let beside = mark.filter(|_| !narrow);
        let room = (ui.available_width() - problem_mark_width(ui, beside)).max(0.0);
        let shown = ui.scope(|ui| {
            ui.set_max_width(room);
            row(ui)
        });
        match mark {
            Some(mark) if narrow => edge_mark(ui, theme, mark, shown.response.rect, intents),
            Some(mark) => {
                problem_mark(ui, theme, mark, intents);
            }
            None => {}
        }
        shown.inner
    })
}

/// [`problem_mark`], small, at the panel's edge beside the icon of `row`, or
/// over its corner where there is no room beside it.
fn edge_mark(
    ui: &mut egui::Ui,
    theme: &Theme,
    mark: &ProblemMark,
    row: egui::Rect,
    intents: &mut Vec<Intent>,
) {
    let size = egui::Vec2::splat(Size::IconMark.points());
    let corner = egui::pos2(ui.clip_rect().right(), row.bottom());
    let at = egui::Rect::from_min_size(corner - size, size);
    let id = ui.make_persistent_id("edge-mark");
    let response = ui.interact(at, id, egui::Sense::click());
    super::labeled(&response, egui::Role::Button, true, mark.text());
    crate::surface::tip(ui, &response, mark.text());
    // Opaque, so that it reads over the icon.
    let pen = super::drawn::Pen::new(ui.painter());
    let radius = super::drawn::Points::from(sqyre_theme::Radius::Xs);
    pen.rect_filled(at, radius, ui.visuals().panel_fill);
    let color = mark_kind(mark).color(ui, theme);
    super::icon::paint(ui.painter(), at, &MARK_ICON, color);
    go_on_click(&response, mark, intents);
}
