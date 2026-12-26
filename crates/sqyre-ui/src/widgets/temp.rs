//! Widget state in egui's memory, typed and kept by the widget's
//! `Id`: a drag in flight, the row last scrolled to, the text of an
//! unfinished entry. Never app state.

/// The state kept under `id`, or its default when there is none.
#[expect(
    clippy::disallowed_methods,
    reason = "widget state by path lives in egui memory (widgets/ is a permitted site)"
)]
pub(crate) fn temp_state<S: Clone + Default + Send + Sync + 'static>(
    ctx: &egui::Context,
    id: egui::Id,
) -> S {
    ctx.data_mut(|d| d.get_temp::<S>(id)).unwrap_or_default()
}

/// Keep `state` under `id`.
#[expect(
    clippy::disallowed_methods,
    reason = "widget state by path lives in egui memory (widgets/ is a permitted site)"
)]
pub(crate) fn set_temp_state<S: Clone + Send + Sync + 'static>(
    ctx: &egui::Context,
    id: egui::Id,
    state: S,
) {
    ctx.data_mut(|d| d.insert_temp(id, state));
}
