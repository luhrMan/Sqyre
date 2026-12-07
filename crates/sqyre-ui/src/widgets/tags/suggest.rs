//! Draft suggestion selection and the keys that drive it.

use super::*;

/// Result of one [`tag_chip_editor`] frame.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct TagChipEdit {
    /// `tags` was mutated (add or remove).
    pub changed: bool,
    /// A tag was committed (Enter, Add, or suggestion). Caller should persist/update.
    pub(crate) submitted: bool,
}

/// `None` = draft field; `Some(i)` = suggestion index.
/// Down/Right move onto and along suggestions; Up/Left return toward the field.
pub(super) fn step_tag_suggest_selection(
    selected: Option<usize>,
    len: usize,
    next: bool,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    if next {
        Some(selected.map(|i| (i + 1).min(len - 1)).unwrap_or(0))
    } else {
        match selected {
            None | Some(0) => None,
            Some(i) => Some(i - 1),
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct TagSuggestNav {
    /// `None` keeps keyboard focus on the draft field.
    pub(super) selected: Option<usize>,
    /// User-typed filter. Arrow-key highlight fills the draft from a suggestion
    /// but leaves this alone so the dropdown does not collapse while browsing.
    pub(super) query: String,
}

/// Put the highlighted suggestion into `draft`, or restore the typed query when
/// selection returns to the field.
pub(super) fn apply_suggest_draft(
    draft: &mut String,
    nav: &TagSuggestNav,
    suggestions: &[String],
    signed_filters: bool,
) {
    match nav.selected {
        Some(i) => {
            let Some(name) = suggestions.get(i) else {
                return;
            };
            let fill = if signed_filters {
                signed_suggestion_raw(&nav.query, name)
            } else {
                name.clone()
            };
            if *draft != fill {
                *draft = fill;
            }
        }
        None if *draft != nav.query => {
            *draft = nav.query.clone();
        }
        None => {}
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct TagSuggestKeys {
    pub(super) next: bool,
    pub(super) prev: bool,
    pub(super) accept: bool,
}

/// Capture nav / commit keys for the draft field.
///
/// Enter commits when the draft has text, or when a suggestion is highlighted —
/// so free-typed tags and dropdown picks both work, and parent Enter handlers
/// (e.g. edit-tip Save) do not steal the key.
pub(super) fn take_tag_suggest_keys(
    ui: &mut egui::Ui,
    was_open: bool,
    selected: Option<usize>,
    draft_has_text: bool,
    draft_focused: bool,
) -> TagSuggestKeys {
    let on_suggest = was_open && selected.is_some();
    let can_accept = draft_has_text || on_suggest;
    let accept =
        can_accept && (draft_focused || was_open) && ui.input(|i| i.key_pressed(Key::Enter));
    if !was_open {
        if accept {
            ui.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Enter);
            });
            return TagSuggestKeys {
                accept: true,
                ..TagSuggestKeys::default()
            };
        }
        return TagSuggestKeys::default();
    }
    let keys = TagSuggestKeys {
        next: ui.input(|i| {
            i.key_pressed(Key::ArrowDown) || (on_suggest && i.key_pressed(Key::ArrowRight))
        }),
        prev: ui.input(|i| {
            i.key_pressed(Key::ArrowUp) || (on_suggest && i.key_pressed(Key::ArrowLeft))
        }),
        accept,
    };
    ui.input_mut(|i| {
        i.consume_key(Modifiers::NONE, Key::ArrowDown);
        i.consume_key(Modifiers::NONE, Key::ArrowUp);
        if on_suggest {
            i.consume_key(Modifiers::NONE, Key::ArrowLeft);
            i.consume_key(Modifiers::NONE, Key::ArrowRight);
        }
        if keys.accept {
            i.consume_key(Modifiers::NONE, Key::Enter);
        }
    });
    keys
}

/// Apply draft polarity (`+`/`-`) to a bare suggestion name for signed filters.
pub(super) fn signed_suggestion_raw(draft: &str, name: &str) -> String {
    let t = draft.trim();
    if t.starts_with('-') {
        format!("-{name}")
    } else if t.starts_with('+') {
        format!("+{name}")
    } else {
        name.to_string()
    }
}
