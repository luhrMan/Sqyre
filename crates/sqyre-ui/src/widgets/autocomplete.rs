//! Shared pieces of the in-editor autocomplete popups: `{var}` references,
//! prompt-builder `@` tokens, and the YAML builder's caret popup.

use egui::text_selection::CCursorRange;
use egui::{text::CCursor, text_edit::TextEditState, Key, Modifiers};

use crate::layout::list_nav::{pressed_step, step_index, Step};

/// Nav keys an open popup took this frame.
///
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct AutocompleteKeys {
    /// ↓ / ↑ this frame; apply with [`AutocompleteKeys::step_selection`].
    pub(crate) step: Option<Step>,
    pub(crate) accept: bool,
    pub(crate) dismiss: bool,
}

impl AutocompleteKeys {
    /// ↑↓, Enter/Tab and Esc when the popup was open last frame, consumed
    /// (plain or with Shift) so the editor underneath never sees them.
    ///
    /// Call before the editor widget is shown.
    pub(crate) fn take(ui: &mut egui::Ui, popup_open: bool) -> Self {
        if !popup_open {
            return Self::default();
        }
        let keys = ui.input(|i| Self {
            step: pressed_step(i),
            accept: i.key_pressed(Key::Enter) || i.key_pressed(Key::Tab),
            dismiss: i.key_pressed(Key::Escape),
        });
        ui.input_mut(|i| {
            for key in [
                Key::ArrowDown,
                Key::ArrowUp,
                Key::Enter,
                Key::Tab,
                Key::Escape,
            ] {
                i.consume_key(Modifiers::NONE, key);
                i.consume_key(Modifiers::SHIFT, key);
            }
        });
        keys
    }

    /// `selected` moved by [`Self::step`] over `len` rows (wrapping), clamped
    /// into range first so a shrunk list never leaves it stale.
    pub(crate) fn step_selection(self, selected: usize, len: usize) -> usize {
        let selected = selected.min(len.saturating_sub(1));
        match self.step {
            Some(step) => step_index(Some(selected), len, step).unwrap_or(0),
            None => selected,
        }
    }
}

/// One monospace suggestion row; `selected` marks the keyboard choice.
pub(crate) fn suggestion_row(
    ui: &mut egui::Ui,
    selected: bool,
    text: impl Into<String>,
) -> egui::Response {
    #[expect(
        clippy::disallowed_methods,
        reason = "list row in a dropdown / suggestion popup, not a button (out of widgets::Button scope)"
    )]
    ui.selectable_label(selected, egui::RichText::new(text).monospace())
}

/// Put the caret of TextEdit `id` at `char_index` and keep focus on it.
pub(crate) fn place_caret(ui: &egui::Ui, id: egui::Id, char_index: usize) {
    if let Some(mut state) = TextEditState::load(ui.ctx(), id) {
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(char_index))));
        state.store(ui.ctx(), id);
    }
    ui.memory_mut(|m| m.request_focus(id));
}

/// Replace characters `start_char..end_char` of `text` with `insert`; returns the
/// character index just after the insertion.
pub(crate) fn replace_char_range(
    text: &mut String,
    start_char: usize,
    end_char: usize,
    insert: &str,
) -> usize {
    let start = sqyre_varref::byte_index_from_char_index(text, start_char);
    let end = sqyre_varref::byte_index_from_char_index(text, end_char);
    text.replace_range(start..end, insert);
    start_char + insert.chars().count()
}

/// The token being typed at the caret (`{co`, `@act`, …).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenToken {
    /// Character index of the trigger (`{`, `@`).
    pub(crate) start_char: usize,
    /// Text after the trigger up to the caret.
    pub(crate) query: String,
}

/// One choice in a token popup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TokenRow {
    /// Row text.
    pub(crate) text: String,
    /// Replaces the open token when the row is chosen.
    pub(crate) insert: String,
}

#[derive(Clone, Default)]
struct TokenNav {
    selected: usize,
    query: String,
}

fn open_id(ac_id: egui::Id) -> egui::Id {
    ac_id.with("open")
}

/// [`AutocompleteKeys::take`] for the token popup stored under `ac_id`.
pub(crate) fn token_autocomplete_keys(ui: &mut egui::Ui, ac_id: egui::Id) -> AutocompleteKeys {
    let open = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(open_id(ac_id)))
        .unwrap_or(false);
    AutocompleteKeys::take(ui, open)
}

/// The already-shown TextEdit `edit_id` and the token popup its caller owns.
pub(crate) struct TokenEditor<'a> {
    pub(crate) edit_id: egui::Id,
    /// Popup state key; pass the same id to [`token_autocomplete_keys`].
    pub(crate) ac_id: egui::Id,
    pub(crate) response: &'a egui::Response,
    pub(crate) min_width: f32,
}

/// Popup of `rows` under `editor` while `token` is open; ↑↓ wrap, Enter/Tab or a
/// click replaces the token with the row's insert, Esc closes.
pub(crate) fn show_token_autocomplete(
    ui: &mut egui::Ui,
    editor: &TokenEditor<'_>,
    value: &mut String,
    cursor_char: Option<usize>,
    token: Option<&OpenToken>,
    rows: &[TokenRow],
    keys: AutocompleteKeys,
) {
    let ac_id = editor.ac_id;
    let close = |ui: &egui::Ui| {
        ui.ctx().data_mut(|d| {
            d.insert_temp(open_id(ac_id), false);
            d.insert_temp(ac_id, TokenNav::default());
        });
    };
    let (Some(cursor_char), Some(token)) = (cursor_char, token) else {
        ui.ctx().data_mut(|d| d.insert_temp(open_id(ac_id), false));
        return;
    };
    if rows.is_empty() {
        ui.ctx().data_mut(|d| d.insert_temp(open_id(ac_id), false));
        return;
    }
    if keys.dismiss {
        close(ui);
        return;
    }

    let mut nav = ui
        .ctx()
        .data(|d| d.get_temp::<TokenNav>(ac_id))
        .unwrap_or_default();
    if nav.query != token.query {
        nav.query = token.query.clone();
        nav.selected = 0;
    }
    nav.selected = keys.step_selection(nav.selected, rows.len());

    let mut chosen = keys.accept.then_some(nav.selected);
    ui.ctx().data_mut(|d| d.insert_temp(open_id(ac_id), true));
    let width = editor.response.rect.width().max(editor.min_width);
    crate::widgets::suggestion_list_popup(editor.response, ac_id.with("popup"), width, |ui| {
        for (i, row) in rows.iter().enumerate() {
            let selected = i == nav.selected;
            let resp = suggestion_row(ui, selected, &row.text);
            if resp.clicked() {
                chosen = Some(i);
            }
            if selected {
                resp.scroll_to_me(None);
            }
        }
    });

    if let Some(row) = chosen.and_then(|i| rows.get(i)) {
        let caret = replace_char_range(value, token.start_char, cursor_char, &row.insert);
        place_caret(ui, editor.edit_id, caret);
        close(ui);
    } else {
        ui.ctx().data_mut(|d| d.insert_temp(ac_id, nav));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_selection_wraps_and_clamps_stale_index() {
        let down = AutocompleteKeys {
            step: Some(Step::Next),
            ..Default::default()
        };
        let up = AutocompleteKeys {
            step: Some(Step::Prev),
            ..Default::default()
        };
        assert_eq!(down.step_selection(2, 3), 0);
        assert_eq!(up.step_selection(0, 3), 2);
        assert_eq!(AutocompleteKeys::default().step_selection(9, 3), 2);
    }

    #[test]
    fn replace_char_range_counts_characters() {
        let mut s = "é {co".to_string();
        let caret = replace_char_range(&mut s, 2, 5, "{Count}");
        assert_eq!(s, "é {Count}");
        assert_eq!(caret, 9);
    }
}
