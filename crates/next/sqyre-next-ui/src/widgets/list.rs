//! List chrome for the walk's panels: a scrollable column and
//! selectable rows. Rows key by the caller's `push_id` scope (their
//! `Path`), never by position.

/// A vertical scroll area with no shrinking: the panel owns the
/// height, the list owns the overflow.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn scroll_vertical<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, add)
        .inner
}

/// One selectable list row. Returns whether it was clicked.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn list_row(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
    ui.selectable_label(selected, label).clicked()
}
