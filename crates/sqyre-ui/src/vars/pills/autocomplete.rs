//! `{var}` reference autocomplete: find the open ref, complete it, and its keys.

use super::*;

/// Incomplete `{prefix` at the caret (no closing `}` yet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct IncompleteVarRef {
    /// Character index of `{`.
    pub(super) start_char: usize,
    /// Text after `{` up to the caret.
    pub(super) prefix: String,
}

/// Identifier-shaped incomplete prefix (empty, or `[A-Za-z_][A-Za-z0-9_]*`).
pub(super) fn is_incomplete_ref_prefix(after: &str) -> bool {
    if after.is_empty() {
        return true;
    }
    let mut chars = after.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Find an open `{…` span ending at `cursor_char` (character index).
///
/// `{{` is a literal-`{` escape. `{` after `$` is not a reference.
pub(super) fn find_incomplete_var_ref(text: &str, cursor_char: usize) -> Option<IncompleteVarRef> {
    let before: String = text.chars().take(cursor_char).collect();
    let start_byte = before.rfind('{')?;
    if start_byte > 0 {
        let prev = before[..start_byte].chars().next_back()?;
        if prev == '$' || prev == '{' {
            return None;
        }
    }
    let after = &before[start_byte + 1..];
    if after.contains('}') || !is_incomplete_ref_prefix(after) {
        return None;
    }
    let start_char = before[..start_byte].chars().count();
    Some(IncompleteVarRef {
        start_char,
        prefix: after.to_string(),
    })
}

/// Filter known names by prefix (case-insensitive); empty prefix → all (up to limit).
pub(super) fn var_completion_options(
    prefix: &str,
    known: &KnownVariableNames,
    limit: usize,
) -> Vec<String> {
    let p = prefix.to_ascii_lowercase();
    let mut names: Vec<String> = known.iter().map(str::to_string).collect();
    names.sort_by_key(|a| a.to_ascii_lowercase());
    names
        .into_iter()
        .filter(|n| p.is_empty() || n.to_ascii_lowercase().starts_with(&p))
        .take(limit)
        .collect()
}

pub(super) fn format_ref_insertion(name: &str) -> String {
    format!("{{{name}}}")
}

pub(super) fn apply_var_completion(
    value: &mut String,
    start_char: usize,
    cursor_char: usize,
    name: &str,
) -> usize {
    let start_byte = sqyre_varref::byte_index_from_char_index(value, start_char);
    let end_byte = sqyre_varref::byte_index_from_char_index(value, cursor_char);
    let insertion = format_ref_insertion(name);
    value.replace_range(start_byte..end_byte, &insertion);
    start_char + insertion.chars().count()
}

#[derive(Clone, Default)]
pub(super) struct VarAutocompleteNav {
    pub(super) selected: usize,
    pub(super) prefix: String,
}

/// Capture nav keys (and consume them) when autocomplete was open last frame.
pub(super) fn take_var_ac_keys(ui: &mut egui::Ui, was_open: bool) -> (bool, bool, bool, bool) {
    if !was_open {
        return (false, false, false, false);
    }
    let down = ui.input(|i| i.key_pressed(Key::ArrowDown));
    let up = ui.input(|i| i.key_pressed(Key::ArrowUp));
    let accept = ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Tab));
    let dismiss = ui.input(|i| i.key_pressed(Key::Escape));
    for key in [
        Key::ArrowDown,
        Key::ArrowUp,
        Key::Enter,
        Key::Tab,
        Key::Escape,
    ] {
        let _ = ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        let _ = ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, key));
    }
    (down, up, accept, dismiss)
}

/// Nav keys for the `{` autocomplete popup owned by TextEdit `id`.
///
/// Call before the editor widget is shown so an open popup's nav keys never
/// reach it; pass the result to [`show_var_ref_autocomplete`].
pub(crate) fn var_ref_autocomplete_keys(ui: &mut egui::Ui, id: egui::Id) -> AutocompleteKeys {
    let ac_id = id.with("var_ac");
    let was_open = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(ac_id.with("open")))
        .unwrap_or(false);
    let (down, up, accept, dismiss) = take_var_ac_keys(ui, was_open);
    AutocompleteKeys {
        down,
        up,
        accept,
        dismiss,
    }
}

/// TextEdit + `{` autocomplete popup (`${` remains literal syntax).
pub(super) fn var_ref_text_edit(
    ui: &mut egui::Ui,
    id: egui::Id,
    value: &mut String,
    known: &KnownVariableNames,
    desired_width: f32,
    multiline: Option<usize>,
) -> egui::Response {
    let keys = var_ref_autocomplete_keys(ui, id);

    let edit = match multiline {
        Some(rows) => crate::widgets::TextEdit::multiline(value).rows(rows),
        // Same S-stroke column as `num_entry`; appears only while the text is
        // a pure integer (`{var}`/expression content gets plain text editing).
        None => crate::widgets::TextEdit::singleline(value).steppers(i32::MIN..=i32::MAX),
    };
    let output = edit
        .id(id)
        .width(crate::widgets::TextWidth::Fixed(desired_width))
        .show(ui);

    let cursor_char = output.cursor_range.map(|r| r.primary.index.0);
    show_var_ref_autocomplete(ui, id, &output.response, value, cursor_char, known, keys);
    output.response.response
}

/// Keys consumed by the autocomplete popup this frame.
///
/// Grouped because four adjacent bools are trivially transposed at the call.
#[derive(Clone, Copy, Default)]
pub(crate) struct AutocompleteKeys {
    down: bool,
    up: bool,
    accept: bool,
    dismiss: bool,
}

/// `{` popup anchored to an already-shown TextEdit (`response`, `id`) —
/// shared by [`var_ref_text_edit`] and overlaid editors like preview coord
/// chips that place the widget manually. `${` does not open variable completion.
pub(crate) fn show_var_ref_autocomplete(
    ui: &mut egui::Ui,
    edit_id: egui::Id,
    response: &egui::Response,
    value: &mut String,
    cursor_char: Option<usize>,
    known: &KnownVariableNames,
    keys: AutocompleteKeys,
) {
    let AutocompleteKeys {
        down,
        up,
        accept,
        dismiss,
    } = keys;
    let ac_id = edit_id.with("var_ac");
    let Some(cursor_char) = cursor_char else {
        ui.ctx()
            .data_mut(|d| d.insert_temp(ac_id.with("open"), false));
        return;
    };
    let Some(incomplete) = find_incomplete_var_ref(value, cursor_char) else {
        ui.ctx()
            .data_mut(|d| d.insert_temp(ac_id.with("open"), false));
        return;
    };
    let suggestions = var_completion_options(&incomplete.prefix, known, VAR_AC_LIMIT);
    if suggestions.is_empty() {
        ui.ctx()
            .data_mut(|d| d.insert_temp(ac_id.with("open"), false));
        return;
    }

    let mut nav = ui
        .ctx()
        .data(|d| d.get_temp::<VarAutocompleteNav>(ac_id))
        .unwrap_or_default();
    if nav.prefix != incomplete.prefix {
        nav.prefix = incomplete.prefix.clone();
        nav.selected = 0;
    }
    if nav.selected >= suggestions.len() {
        nav.selected = suggestions.len().saturating_sub(1);
    }

    if down {
        nav.selected = (nav.selected + 1) % suggestions.len();
    }
    if up {
        nav.selected = if nav.selected == 0 {
            suggestions.len() - 1
        } else {
            nav.selected - 1
        };
    }

    let mut chosen: Option<String> = None;
    if accept {
        chosen = suggestions.get(nav.selected).cloned();
    }
    if dismiss {
        ui.ctx().data_mut(|d| {
            d.insert_temp(ac_id.with("open"), false);
            d.insert_temp(ac_id, VarAutocompleteNav::default());
        });
        return;
    }

    ui.ctx()
        .data_mut(|d| d.insert_temp(ac_id.with("open"), true));

    let popup_width = response.rect.width().max(160.0);
    crate::widgets::suggestion_list_popup(response, ac_id.with("popup"), popup_width, |ui| {
        for (i, name) in suggestions.iter().enumerate() {
            let selected = i == nav.selected;
            let label = format_ref_insertion(name);
            #[expect(
                clippy::disallowed_methods,
                reason = "list row in a dropdown / suggestion popup, not a button (out of widgets::Button scope)"
            )]
            let resp = ui.selectable_label(selected, egui::RichText::new(label).monospace());
            if resp.clicked() {
                chosen = Some(name.clone());
            }
            if selected {
                resp.scroll_to_me(None);
            }
        }
    });

    if let Some(name) = chosen {
        let new_cursor = apply_var_completion(value, incomplete.start_char, cursor_char, &name);
        if let Some(mut state) = TextEditState::load(ui.ctx(), edit_id) {
            state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(new_cursor))));
            state.store(ui.ctx(), edit_id);
        }
        ui.memory_mut(|m| m.request_focus(edit_id));
        ui.ctx().data_mut(|d| {
            d.insert_temp(ac_id.with("open"), false);
            d.insert_temp(ac_id, VarAutocompleteNav::default());
        });
    } else {
        ui.ctx().data_mut(|d| d.insert_temp(ac_id, nav));
    }
}
