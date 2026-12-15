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
            egui::Panel::top(ui.make_persistent_id("sqyre-next-toolbar")).show(ui, contents);
        }
        Place::Status => {
            // The status line is part of the toolbar (`shell.md`): a
            // second top strip, shown after the toolbar panel, so it
            // stacks directly under it rather than at the window foot.
            egui::Panel::top(ui.make_persistent_id("sqyre-next-status"))
                .resizable(false)
                .show(ui, contents);
        }
        Place::Left => side_panel(
            ui,
            egui::Panel::left(ui.make_persistent_id("sqyre-next-left")),
            contents,
        ),
        Place::Right => side_panel(
            ui,
            egui::Panel::right(ui.make_persistent_id("sqyre-next-right")),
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

#[expect(
    clippy::disallowed_methods,
    reason = "renderer-owned panel placement (layout is a permitted site)"
)]
fn side_panel(ui: &mut egui::Ui, panel: egui::Panel, contents: impl FnOnce(&mut egui::Ui)) {
    // Sizing is egui's: its default width and persisted panel state
    // decide, with no range of our own to fight them.
    panel.show(ui, |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, contents);
    });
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
