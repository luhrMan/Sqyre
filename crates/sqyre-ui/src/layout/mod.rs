#![deny(clippy::wildcard_enum_match_arm)]

//! Panel placement (I15 depth → place): the only module that names
//! egui panels. This is a thin match over egui's native panels —
//! top (the toolbar, with the status strip under it), left, right,
//! then the centre panel last — with no machinery of our own around
//! them. The `View` derive emits a view's placed fields in that
//! order, so panels show from the root `Ui` panel-safely whatever
//! the declaration order; egui's own panel state does the rest.

use crate::intent::Place;
use crate::path::{Path, Segment};
use crate::surface;

/// A left-to-right row whose children share one top edge inside a
/// fixed-height tree or list band (`lists.md`, `egui_ltreeview`).
pub(crate) fn row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), add)
        .inner
}

/// A left-to-right row whose children share one vertical centre
/// (`layout.md`). Form rows, search rows, pairs and their helpers
/// go through here. The row takes its children's height, so a
/// centred row cannot eat the panel below it.
pub(crate) fn centred_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    allocate_centred_row(ui, false, add)
}

/// [`centred_row`] that wraps whole children onto the next line when
/// the row is full (`layout.md`).
pub(crate) fn centred_wrapped_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    allocate_centred_row(ui, true, add)
}

/// Allocate a centred row at the control height so children share
/// one centre on the frame they are measured (`layout.md`). A row
/// that starts at height 0 grows as children arrive, and egui
/// centres each child in the height so far, which steps them down.
/// The seed stays the control height every frame: feeding last
/// frame's used height back in lets a tall row keep its slack.
fn allocate_centred_row<R>(
    ui: &mut egui::Ui,
    wrap: bool,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let height = ui.spacing().interact_size.y;
    let width = ui.available_width();
    let mut layout = egui::Layout::left_to_right(egui::Align::Center);
    if wrap {
        layout = layout.with_main_wrap(true);
    }
    ui.allocate_ui_with_layout(egui::vec2(width, height), layout, add)
        .inner
}

/// Like [`centred_wrapped_row`] for match-check controls that wrap
/// in a toolbar band.
pub(crate) fn wrapped_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    centred_wrapped_row(ui, add)
}

/// Show `contents` in the container `place` picks.
#[expect(
    clippy::disallowed_methods,
    reason = "renderer-owned panel placement (layout is a permitted site)"
)]
pub(crate) fn show_place(
    ui: &mut egui::Ui,
    place: Place,
    path: &Path,
    contents: impl FnOnce(&mut egui::Ui),
) {
    match place {
        Place::Toolbar => {
            egui::Panel::top(ui.make_persistent_id("sqyre-toolbar")).show(ui, contents);
        }
        Place::Status => {
            // The status line is part of the toolbar (`shell.md`): a
            // second top strip, shown after the toolbar panel, so it
            // stacks directly under it rather than at the window foot.
            egui::Panel::top(ui.make_persistent_id("sqyre-status"))
                .resizable(false)
                .show(ui, contents);
        }
        Place::Left => side_panel(
            ui,
            egui::Panel::left(ui.make_persistent_id("sqyre-left")),
            contents,
        ),
        Place::Right => side_panel(
            ui,
            egui::Panel::right(ui.make_persistent_id("sqyre-right")),
            contents,
        ),
        Place::Center => {
            egui::CentralPanel::default().show(ui, contents);
        }
        Place::Window => {
            let title = place_title(path);
            let id = ui.make_persistent_id(path);
            surface::Surface::window(id, &title).show(ui, contents);
        }
    }
}

fn side_panel(ui: &mut egui::Ui, panel: egui::Panel, contents: impl FnOnce(&mut egui::Ui)) {
    // Sizing is egui's: its default width and persisted panel state
    // decide, with no range of our own to fight them. Neither side
    // panel scrolls as a whole: each view owns its scrolling (a
    // list's virtual rows, a form's scroll area) above its pinned
    // foot via [`foot`], so navigation and form actions stay
    // visible (`layout.md`).
    panel.show(ui, contents);
}

/// A pinned foot strip at the bottom of the panel `ui` sits in
/// (`layout.md`): egui's bottom panel reserves its height first,
/// so shown before the panel's scrolling content it stays
/// visible while that content scrolls above it.
#[expect(
    clippy::disallowed_methods,
    reason = "renderer-owned panel placement (layout is a permitted site)"
)]
pub(crate) fn foot(ui: &mut egui::Ui, id: &egui::Id, contents: impl FnOnce(&mut egui::Ui)) {
    egui::Panel::bottom(*id).show(ui, contents);
}

/// A window's title from its path's last named segment.
fn place_title(path: &Path) -> String {
    match path.segments().last() {
        Some(Segment::Named(name) | Segment::Field(name)) => (*name).to_string(),
        _ => "Details".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_title_uses_last_named_segment() {
        let p = Path::named("macros").child(Segment::Field("blur"));
        assert_eq!(place_title(&p), "blur");
        assert_eq!(place_title(&Path::root()), "Details");
    }
}
