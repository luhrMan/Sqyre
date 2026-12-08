//! `{var}` reference autocomplete: find the open ref, complete it, and its keys.

use super::*;
use crate::widgets::autocomplete::{
    show_token_autocomplete, token_autocomplete_keys, AutocompleteKeys, OpenToken, TokenEditor,
    TokenRow,
};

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
pub(super) fn find_incomplete_var_ref(text: &str, cursor_char: usize) -> Option<OpenToken> {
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
    Some(OpenToken {
        start_char,
        query: after.to_string(),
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

/// Nav keys for the `{` autocomplete popup owned by TextEdit `id`.
///
/// Call before the editor widget is shown so an open popup's nav keys never
/// reach it; pass the result to [`show_var_ref_autocomplete`].
pub(crate) fn var_ref_autocomplete_keys(ui: &mut egui::Ui, id: egui::Id) -> AutocompleteKeys {
    token_autocomplete_keys(ui, var_ac_id(id))
}

fn var_ac_id(edit_id: egui::Id) -> egui::Id {
    edit_id.with("var_ac")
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
    let token = cursor_char.and_then(|c| find_incomplete_var_ref(value, c));
    let rows: Vec<TokenRow> = token
        .as_ref()
        .map(|t| var_completion_options(&t.query, known, VAR_AC_LIMIT))
        .unwrap_or_default()
        .into_iter()
        .map(|name| {
            let insert = format_ref_insertion(&name);
            TokenRow {
                text: insert.clone(),
                insert,
            }
        })
        .collect();
    let editor = TokenEditor {
        edit_id,
        ac_id: var_ac_id(edit_id),
        response,
        min_width: 160.0,
    };
    show_token_autocomplete(ui, &editor, value, cursor_char, token.as_ref(), &rows, keys);
}
