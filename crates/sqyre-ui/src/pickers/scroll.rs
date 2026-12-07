use egui::{self, Key, Modifiers};

/// Default search hint for popup pickers.
pub(crate) const HINT_LIST: &str = "Search…";
/// Default search hint for fixed left panes (data editor).
pub(crate) const HINT_PANE: &str = "Search programs or names…";

/// Local list/dialog keys (consumed so they do not leak under the surface).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListNavAction {
    None,
    Up,
    Down,
    Activate,
    Cancel,
}

/// ↑↓ / Enter / Esc for an open list or picker. Prefer over ad-hoc `key_pressed`.
pub(crate) fn poll_list_nav(ui: &mut egui::Ui) -> ListNavAction {
    if crate::widgets::consume_escape(ui) {
        ListNavAction::Cancel
    } else if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown)) {
        ListNavAction::Down
    } else if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp)) {
        ListNavAction::Up
    } else if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
        ListNavAction::Activate
    } else {
        ListNavAction::None
    }
}

/// Move `selected` within `0..len` for ↑↓. Returns whether Enter should activate.
pub(crate) fn apply_list_nav(selected: &mut usize, len: usize, action: ListNavAction) -> bool {
    if len == 0 {
        *selected = 0;
        return false;
    }
    *selected = (*selected).min(len - 1);
    match action {
        ListNavAction::Down => {
            *selected = (*selected + 1).min(len - 1);
            false
        }
        ListNavAction::Up => {
            *selected = selected.saturating_sub(1);
            false
        }
        ListNavAction::Activate => true,
        ListNavAction::None | ListNavAction::Cancel => false,
    }
}

pub(crate) fn maybe_scroll_to(ui: &mut egui::Ui, resp: &egui::Response, scroll: &mut bool) {
    if *scroll {
        ui.scroll_to_rect(resp.rect, Some(egui::Align::Center));
        *scroll = false;
    }
}

/// Options for [`picker_searchable_scroll`].
pub(crate) struct PickerScrollOpts<'a> {
    /// Space still laid out below the scroll (Save/Cancel). Use `0` when the list fills the pane.
    pub(crate) footer_reserve: f32,
    /// Extra widgets after the search field (e.g. Refresh).
    pub(crate) trailing: Option<&'a mut dyn FnMut(&mut egui::Ui)>,
    /// Widgets between the search row and the scroll (outside drag-scroll).
    pub(crate) below_search: Option<&'a mut dyn FnMut(&mut egui::Ui)>,
    pub id_salt: Option<&'static str>,
    /// Placeholder text inside the search field.
    pub(crate) hint_text: Option<&'a str>,
    /// Red eraser that clears the query.
    pub(crate) clearable: bool,
    /// Stable edit id so a sibling eraser does not drop keyboard focus.
    pub(crate) stable_id: Option<egui::Id>,
    /// One-shot search focus target.
    pub(crate) focus_id: Option<egui::Id>,
    /// Viewport height. `None` uses the footer/pane rule.
    pub(crate) max_height: Option<f32>,
    /// Use [`popup_scroll_max_height`] even when [`Self::footer_reserve`] is 0
    /// (dialogs that cap to the visible window, not the leftover ui height).
    pub(crate) use_visible_cap: bool,
}

impl PickerScrollOpts<'_> {
    /// Fixed pane that ends at the list (e.g. data editor left column).
    pub fn pane() -> Self {
        Self {
            footer_reserve: 0.0,
            trailing: None,
            below_search: None,
            id_salt: None,
            hint_text: Some(HINT_PANE),
            clearable: false,
            stable_id: None,
            focus_id: None,
            max_height: None,
            use_visible_cap: false,
        }
    }

    /// Override search placeholder (or `None` to hide).
    pub(crate) fn with_hint(mut self, hint: Option<&'static str>) -> Self {
        self.hint_text = hint;
        self
    }
}

/// Search row → optional below-search → capped vertical scroll.
///
/// This is the shared **search-then-list** shell (UI standardization Track B).
/// Prefer it over hand-rolled `search_field` + `show_dialog_scroll` pairs.
///
/// No separator under the search bar — pickers stay flush (point / items / macros
/// share this chrome). `body` receives the lowercase trimmed query.
///
/// Scroll height is measured after the search row so the pane fits remaining space.
pub(crate) fn picker_searchable_scroll(
    ui: &mut egui::Ui,
    search: &mut String,
    mut opts: PickerScrollOpts<'_>,
    mut body: impl FnMut(&mut egui::Ui, &str),
) {
    // Run trailing / below-search in a scope so their borrows end before `body`
    // (body often needs the same locals, e.g. data-editor tag priority).
    {
        let trailing = opts.trailing.take();
        let mut below_search = opts.below_search.take();
        let clearable = opts.clearable;
        let stable_id = opts.stable_id;
        // `hint_text: None` hides the search field (query still filters); the
        // row then exists only for the trailing buttons.
        let has_search = opts.hint_text.is_some();
        if has_search || trailing.is_some() {
            picker_search_row(
                ui,
                search,
                opts.hint_text,
                opts.focus_id,
                clearable,
                stable_id,
                trailing,
            );
        }
        if let Some(below) = below_search.as_mut() {
            crate::layout::show_overflow(ui, "picker_below_search", 0.45, |ui| {
                below(ui);
            });
        }
    }
    let q = search.trim().to_ascii_lowercase();
    // Fixed panes use remaining height. Dialogs that pass `use_visible_cap`
    // (or a real footer) cap to the visible window instead.
    let max_h = if let Some(h) = opts.max_height {
        h
    } else if opts.use_visible_cap || opts.footer_reserve > 0.0 {
        popup_scroll_max_height(ui, opts.footer_reserve)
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
        |s| match opts.id_salt {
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
            body(&mut body_ui, &q);
            ui.advance_cursor_after_rect(body_ui.min_rect());
        },
    );
}

/// The picker search row: `trailing` widgets (refresh, expand-all) beside a
/// search field filling the rest. `hint: None` hides the field. Returns
/// whether the query changed.
pub(crate) fn picker_search_row(
    ui: &mut egui::Ui,
    search: &mut String,
    hint: Option<&str>,
    focus_id: Option<egui::Id>,
    clearable: bool,
    stable_id: Option<egui::Id>,
    mut trailing: Option<&mut (dyn FnMut(&mut egui::Ui) + '_)>,
) -> bool {
    let mut changed = false;
    crate::layout::show_overflow(ui, "picker_search_row", 1.0, |ui| {
        crate::widgets::fill_row(
            ui,
            |ui| {
                if let Some(trailing) = trailing.as_mut() {
                    trailing(ui);
                }
            },
            |ui| {
                let Some(hint) = hint else {
                    return;
                };
                // Fill leftover width without a fixed TextEdit min (default ~200)
                // that would floor a narrow pane above its split clamp.
                changed = crate::widgets::search_field(
                    ui,
                    search,
                    crate::widgets::SearchFieldOpts {
                        hint,
                        focus_id,
                        clearable,
                        stable_id,
                        trailing: None,
                    },
                )
                .changed;
            },
        );
    });
    changed
}

/// Finite height for scroll panes inside popup / dialog windows.
///
/// Uses [`crate::layout::visible_height`] so resizable dialogs fill with the
/// window without treating leftover room toward Window `max_size` as a minimum
/// (that ratchets the window open — see `fill_resize_body`).
///
/// `footer_reserve` is space still to be laid out below the scroll (buttons, status).
pub(crate) fn popup_scroll_max_height(ui: &egui::Ui, footer_reserve: f32) -> f32 {
    (crate::layout::visible_height(ui) - footer_reserve)
        .max(crate::layout::metrics::MIN_SCROLL_BODY_H)
}
