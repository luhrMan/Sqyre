#![deny(clippy::wildcard_enum_match_arm)]

//! Panel placement (I15 depth → place): the only module that names
//! egui panels. Order is egui's: top first, then sides, centre last.

use sqyre_next_theme::{Size, Theme};

use crate::intent::Place;
use crate::path::{Path, Segment};
use crate::surface;

/// Show `contents` in the container `place` picks.
#[expect(
    clippy::disallowed_methods,
    reason = "renderer-owned panel placement (layout is a permitted site)"
)]
pub(crate) fn show_place<R>(
    ui: &mut egui::Ui,
    place: Place,
    _theme: &Theme,
    path: &Path,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    match place {
        Place::Toolbar => {
            egui::Panel::top(ui.make_persistent_id("sqyre-next-toolbar"))
                .show(ui, contents)
                .inner
        }
        Place::Status => {
            egui::Panel::bottom(ui.make_persistent_id("sqyre-next-status"))
                .resizable(false)
                .show(ui, contents)
                .inner
        }
        Place::Pages | Place::Center => egui::CentralPanel::default().show(ui, contents).inner,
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
        Place::Window => {
            let title = place_title(path);
            let id = ui.make_persistent_id(path);
            let mut result = None;
            surface::window(ui, id, &title, |ui| {
                result = Some(contents(ui));
            });
            result.expect("window contents ran")
        }
    }
}

fn side_panel<R>(
    ui: &mut egui::Ui,
    panel: egui::Panel,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let total = ui.available_width();
    panel
        .default_size(Size::SidePanel.points())
        .resizable(true)
        .min_size((total * 0.15).max(Size::SidePanelMin.points().min(total)))
        .max_size(total * 0.35)
        .show(ui, contents)
        .inner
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
