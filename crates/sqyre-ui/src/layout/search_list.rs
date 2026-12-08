//! The search-then-list shell: one [`crate::widgets::search_row`] over a
//! capped scroll body that receives the [`Query`].

use crate::text::Query;
use crate::widgets::SearchFieldOpts;
use egui;

/// Options for [`search_list`].
#[derive(Default)]
pub(crate) struct SearchListOpts<'a> {
    /// The search field; `None` hides it (the query still filters) and the
    /// row then holds only [`Self::beside`].
    pub(crate) search: Option<SearchFieldOpts<'a>>,
    /// Widgets trailing the field (expand-all, refresh).
    pub(crate) beside: Option<&'a mut dyn FnMut(&mut egui::Ui)>,
    /// Height still laid out below the list (a Save row). `0` lets the list
    /// fill the pane.
    pub(crate) footer_reserve: f32,
    pub(crate) id_salt: Option<&'static str>,
}

/// Search row, then a capped vertical scroll whose `body` receives the
/// [`Query`]. Every type-to-filter list uses this: surfaces differ only by
/// [`SearchListOpts`]. Returns whether the query changed this frame.
///
/// The body sits flush under the row (no separator). The scroll height is
/// measured after the row so the pane fits the remaining space.
pub(crate) fn search_list(
    ui: &mut egui::Ui,
    search: &mut String,
    opts: SearchListOpts<'_>,
    mut body: impl FnMut(&mut egui::Ui, Query<'_>),
) -> bool {
    let SearchListOpts {
        search: field,
        beside,
        footer_reserve,
        id_salt,
    } = opts;
    // The row's borrows (beside often captures locals) end before `body`.
    let changed = match field {
        Some(field) => crate::widgets::search_row(ui, search, field, beside).changed,
        None => {
            if let Some(beside) = beside {
                crate::layout::show_overflow(ui, "search_row", 1.0, |ui| {
                    crate::widgets::fill_row(ui, beside, |_| {});
                });
            }
            false
        }
    };
    let q = Query::new(search);
    // Fixed panes use the remaining height; a footer caps to the visible window.
    let max_h = if footer_reserve > 0.0 {
        crate::layout::popup_scroll_max_height(ui, footer_reserve)
    } else {
        ui.available_height()
            .max(crate::layout::metrics::MIN_SCROLL_BODY_H)
    };
    // Bidirectional: vertical-only + auto_shrink(false) expands to content width
    // and can push dialog edges off-screen when the pane is narrow.
    // Viewport uses the full lane so the bar sits on the pane/separator edge;
    // body content stays left of the floating overlay.
    let max_w = ui.available_width().max(1.0);
    crate::layout::show_dialog_scroll_mod(
        ui,
        max_w,
        max_h,
        |s| match id_salt {
            Some(salt) => s.id_salt(salt),
            None => s,
        },
        |ui| {
            // A fractional panel edge can leave the scroll body's cursor just
            // outside its painted clip. Start inside the clip and remove the
            // same inset from the content budget so access nodes and paint agree.
            let left_inset = (ui.clip_rect().left() - ui.cursor().min.x).max(0.0);
            let content_w =
                (crate::layout::visible_content_width(ui).min(max_w) - left_inset).max(1.0);
            let body_rect = egui::Rect::from_min_size(
                ui.cursor().min + egui::vec2(left_inset, 0.0),
                egui::vec2(content_w, ui.available_height().max(1.0)),
            );
            let mut body_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(body_rect)
                    .layout(*ui.layout()),
            );
            body_ui.set_clip_rect(ui.clip_rect());
            body(&mut body_ui, q);
            ui.advance_cursor_after_rect(body_ui.min_rect());
        },
    );
    changed
}
