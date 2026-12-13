//! Surfaces over egui's own containers (I18 subset for the slice):
//! each is the plain egui container used as egui ships it — opening,
//! closing, keys, layer order and size are egui's. This module is the
//! only one that names raw egui containers; behaviour egui already
//! gives needs no rule or test of ours. The `SurfaceKind` enum and
//! the Prompt kind arrive complete with commit 3 of the milestone.

/// A hover tip on `response` when `text` is non-empty.
pub(crate) fn tooltip(response: &egui::Response, text: &str) {
    if !text.is_empty() {
        response.clone().on_hover_text(text);
    }
}

/// A menu popup hanging from `anchor`, keyed by `id` (callers pass
/// `ui.make_persistent_id(path)`, so the path is the egui `Id`).
/// Returns whether it showed.
#[expect(
    clippy::disallowed_methods,
    reason = "raw egui containers belong to surface/ (a permitted site)"
)]
pub(crate) fn popup_menu<F>(
    _ui: &mut egui::Ui,
    id: egui::Id,
    anchor: &egui::Response,
    contents: F,
) -> bool
where
    F: FnOnce(&mut egui::Ui),
{
    egui::Popup::menu(anchor)
        .id(id)
        .show(|ui| contents(ui))
        .is_some()
}

/// A titled window keyed by `id`. Returns whether it showed.
#[expect(
    clippy::disallowed_methods,
    reason = "raw egui containers belong to surface/ (a permitted site)"
)]
pub(crate) fn window<F>(ui: &mut egui::Ui, id: egui::Id, title: &str, contents: F) -> bool
where
    F: FnOnce(&mut egui::Ui),
{
    egui::Window::new(title)
        .id(id)
        .show(ui.ctx(), |ui| contents(ui))
        .is_some()
}
