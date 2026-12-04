//! Nested variable-reference chips and unfocused entry overlays.

use eframe::egui::{
    self, text::CCursor, text_edit::TextEditState, Color32, Key, Modifiers, PopupCloseBehavior,
    RectAlign, Sense, Stroke, Vec2,
};
use egui::text_selection::CCursorRange;
use sqyre_domain::{is_known_variable, KnownVariableNames};
use sqyre_ui_model::{action_pastel_color, nested_var_ref_color, SummaryPill};
use sqyre_validate::EntryValidation;

use crate::paint_ctx::VarTheme;
use crate::paint_metrics::{PILL_NESTED_PAD_X, PILL_NESTED_PAD_Y};
use crate::theme::{
    chip_inner_margin, contrast_fg, paint_galley_centered, rgba, CHIP_PAD_X, CHIP_PAD_Y, SPACE_2,
};
use crate::widgets::elide::{single_line_galley, text_hover_if};

const VAR_AC_LIMIT: usize = 12;

const NESTED_MARGIN_X: i8 = PILL_NESTED_PAD_X as i8;
const NESTED_MARGIN_Y: i8 = PILL_NESTED_PAD_Y as i8;
const NESTED_RADIUS: f32 = crate::paint_metrics::PILL_NESTED_RADIUS;
const OUTER_RADIUS: f32 = crate::paint_metrics::PILL_OUTER_RADIUS;

fn nested_fill(unknown: bool, is_dark: bool) -> Color32 {
    if unknown {
        rgba(action_pastel_color("warning", is_dark))
    } else {
        rgba(nested_var_ref_color(is_dark))
    }
}

fn paint_text_chip(
    ui: &mut egui::Ui,
    text: &str,
    fill: Color32,
    radius: f32,
    margin_x: i8,
    margin_y: i8,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
) -> egui::Response {
    // allocate_exact_size (not Frame::show / Label) so text can be centered in the chrome.
    let fg = contrast_fg(fill);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let pad = Vec2::new(margin_x as f32 * 2.0, margin_y as f32 * 2.0);
    let size = galley.size() + pad;
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect(rect, radius, fill, Stroke::NONE, egui::StrokeKind::Inside);
    paint_galley_centered(ui, rect, galley, fg);
    ui.interact(rect, ui.id().with(id_salt), Sense::hover())
}

/// Plain text segment (no chrome): same content-band height as a nested var chip
/// so `Variable:` / ` -10` share tops and bottoms with adjacent chips.
fn paint_plain_segment(ui: &mut egui::Ui, text: &str, color: Color32) {
    let font = egui::TextStyle::Small.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let size = Vec2::new(
        galley.size().x,
        galley.size().y + NESTED_MARGIN_Y as f32 * 2.0,
    );
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    paint_galley_centered(ui, rect, galley, color);
}

/// Compact nested chip for a variable name.
pub fn paint_nested_var_chip(
    ui: &mut egui::Ui,
    name: &str,
    known: &KnownVariableNames,
    is_dark: bool,
) -> egui::Response {
    let unknown = !is_known_variable(known, name);
    let fill = nested_fill(unknown, is_dark);
    paint_text_chip(
        ui,
        name.trim(),
        fill,
        NESTED_RADIUS,
        NESTED_MARGIN_X,
        NESTED_MARGIN_Y,
        ("nested_var_chip", name),
    )
}

/// Plain + nested-chip segments for a value that may contain `${}` / `{}`.
///
/// `plain_fg` colors non-ref text at full opacity (same as surrounding labels); variable
/// refs are distinguished only by their nested pill background.
pub fn paint_var_ref_content(
    ui: &mut egui::Ui,
    text: &str,
    known: &KnownVariableNames,
    is_dark: bool,
    plain_fg: Color32,
) {
    ui.horizontal(|ui| {
        crate::widgets::with_item_spacing(ui, Vec2::new(SPACE_2, 0.0), |ui| {
            for seg in sqyre_varref::segments(text) {
                if seg.is_ref {
                    paint_nested_var_chip(ui, &seg.name, known, is_dark);
                } else if !seg.text.is_empty() {
                    paint_plain_segment(ui, &seg.text, plain_fg);
                }
            }
        });
    });
}

fn measure_content_size(ui: &mut egui::Ui, mut add_contents: impl FnMut(&mut egui::Ui)) -> Vec2 {
    let mut measure = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("var_pill_measure")
            .sizing_pass()
            .invisible()
            .max_rect(egui::Rect::from_min_size(
                ui.next_widget_position(),
                Vec2::new(ui.available_width().max(64.0), 1000.0),
            ))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    add_contents(&mut measure);
    measure.min_size()
}

fn outer_frame(
    ui: &mut egui::Ui,
    fill: Color32,
    mut add_contents: impl FnMut(&mut egui::Ui),
) -> egui::Response {
    // Measure content, then allocate chrome via allocate_exact_size (Frame::show
    // top-aligns and ignores parent Align::Center).
    let content_size = measure_content_size(ui, &mut add_contents);
    let margin = Vec2::new(CHIP_PAD_X, CHIP_PAD_Y);
    let size = content_size + margin * 2.0;
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if fill.a() > 0 {
        ui.painter().rect(
            rect,
            OUTER_RADIUS,
            fill,
            Stroke::NONE,
            egui::StrokeKind::Inside,
        );
    }
    // Center the content band in the chrome (symmetric padding).
    let inner = egui::Rect::from_center_size(rect.center(), content_size);
    let mut content = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("var_pill_content")
            .max_rect(inner)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    add_contents(&mut content);
    ui.interact(rect, ui.id().with("outer_var_pill"), Sense::hover())
}

/// Outer action pastel pill wrapping segmented var-ref content.
pub fn paint_value_pill(
    ui: &mut egui::Ui,
    text: &str,
    action_type: &str,
    known: &KnownVariableNames,
    is_dark: bool,
) -> egui::Response {
    let fill = if text == sqyre_domain::CoordinateRef::UNSET_LABEL {
        rgba(action_pastel_color("warning", is_dark))
    } else {
        rgba(action_pastel_color(action_type, is_dark))
    };
    let plain_fg = contrast_fg(fill);
    // Paint segments directly into outer_frame's LTR layout so name pills and
    // value pills share the same nesting (no extra `ui.horizontal` wrapper).
    outer_frame(ui, fill, |ui| {
        crate::widgets::with_item_spacing(ui, Vec2::new(SPACE_2, 0.0), |ui| {
            if sqyre_varref::contains(text) {
                for seg in sqyre_varref::segments(text) {
                    if seg.is_ref {
                        paint_nested_var_chip(ui, &seg.name, known, is_dark);
                    } else if !seg.text.is_empty() {
                        paint_plain_segment(ui, &seg.text, plain_fg);
                    }
                }
            } else {
                paint_plain_segment(ui, text, plain_fg);
            }
        });
    })
}

/// Labeled outer pill whose value is a variable-name chip.
pub fn paint_variable_name_pill(
    ui: &mut egui::Ui,
    label: &str,
    var_name: &str,
    action_type: &str,
    known: &KnownVariableNames,
    is_dark: bool,
) -> egui::Response {
    let fill = rgba(action_pastel_color(action_type, is_dark));
    let name = var_name.trim();
    let fg = contrast_fg(fill);
    // Paint directly into outer_frame's LTR Center layout (no nested horizontal).
    outer_frame(ui, fill, |ui| {
        crate::widgets::with_item_spacing(ui, Vec2::new(SPACE_2, 0.0), |ui| {
            if !label.is_empty() {
                paint_plain_segment(ui, &format!("{label}: "), fg);
            }
            if !name.is_empty() {
                paint_nested_var_chip(ui, name, known, is_dark);
            }
        });
    })
}

pub(crate) fn paint_summary_pill_limited(
    ui: &mut egui::Ui,
    action_type: &str,
    pill: &SummaryPill,
    known: &KnownVariableNames,
    is_dark: bool,
    max_width: f32,
    show_hover: bool,
) -> egui::Response {
    let full = summary_pill_text(pill);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let full_width = ui
        .painter()
        .layout_no_wrap(full.clone(), font, Color32::WHITE)
        .size()
        .x
        + CHIP_PAD_X * 2.0;
    if full_width > max_width {
        return paint_flat_summary_pill(
            ui,
            &full,
            summary_fill(action_type, pill, is_dark),
            max_width,
            show_hover,
        );
    }
    match &pill.prefix {
        Some(label) => paint_variable_name_pill(ui, label, &pill.text, action_type, known, is_dark),
        None => paint_value_pill(ui, &pill.text, action_type, known, is_dark),
    }
}

pub(crate) fn paint_summary_pill_tip(
    ui: &mut egui::Ui,
    action_type: &str,
    pill: &SummaryPill,
    known: &KnownVariableNames,
    is_dark: bool,
) -> egui::Response {
    // Tip summary rows wrap whole `wrap_unit`s. Never wrap a Label of raw
    // `{ref} - n` inside the pastel Frame: mid-row leftover width stacked the
    // expression while `wrap_unit` treated that tall narrow size as fitting.
    // `${}` / mid-row pills paint at natural segmented width so the unit moves
    // to the next row. Long plain Type text that already owns the tip column
    // may still wrap inside the frame (AccessKit keeps the full string).
    let full = summary_pill_text(pill);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let fill = summary_fill(action_type, pill, is_dark);
    let full_width = ui
        .painter()
        .layout_no_wrap(full.clone(), font, Color32::WHITE)
        .size()
        .x
        + CHIP_PAD_X * 2.0;
    let at_row_start = ui.cursor().min.x <= ui.max_rect().left() + 0.5;
    if full_width > ui.available_width() && at_row_start && !sqyre_varref::contains(&pill.text) {
        // Long plain Type text: wrap inside the tip column (AccessKit exposes
        // the full string for hover disclosure tests). `${}` expressions never
        // take this path — they stay single-line segmented chips.
        let fg = contrast_fg(fill);
        return egui::Frame::new()
            .fill(fill)
            .corner_radius(egui::CornerRadius::same(OUTER_RADIUS as u8))
            .inner_margin(chip_inner_margin())
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(egui::RichText::new(full).color(fg))
                        .wrap()
                        .selectable(false),
                )
            })
            .response;
    }
    match &pill.prefix {
        Some(label) => paint_variable_name_pill(ui, label, &pill.text, action_type, known, is_dark),
        None => paint_value_pill(ui, &pill.text, action_type, known, is_dark),
    }
}

fn summary_pill_text(pill: &SummaryPill) -> String {
    match &pill.prefix {
        Some(prefix) => format!("{prefix}: {}", pill.text),
        None => pill.text.clone(),
    }
}

fn summary_fill(action_type: &str, pill: &SummaryPill, is_dark: bool) -> Color32 {
    if pill.text == sqyre_domain::CoordinateRef::UNSET_LABEL {
        rgba(action_pastel_color("warning", is_dark))
    } else {
        rgba(action_pastel_color(action_type, is_dark))
    }
}

fn paint_flat_summary_pill(
    ui: &mut egui::Ui,
    full: &str,
    fill: Color32,
    max_width: f32,
    show_hover: bool,
) -> egui::Response {
    let fg = contrast_fg(fill);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let pad = Vec2::new(CHIP_PAD_X * 2.0, CHIP_PAD_Y * 2.0);
    let galley = single_line_galley(ui, full, font, fg, (max_width - pad.x).max(0.0));
    let (rect, response) = ui.allocate_exact_size(galley.size() + pad, Sense::hover());
    ui.painter().rect(
        rect,
        OUTER_RADIUS,
        fill,
        Stroke::NONE,
        egui::StrokeKind::Inside,
    );
    paint_galley_centered(ui, rect, galley.clone(), fg);
    if show_hover {
        text_hover_if(response, full, galley.elided)
    } else {
        response
    }
}

fn should_show_var_ref_overlay(text: &str, focused: bool) -> bool {
    !focused && !text.is_empty() && sqyre_varref::contains(text)
}

fn should_show_var_name_overlay(text: &str, focused: bool) -> bool {
    !focused && !text.trim().is_empty()
}

/// Incomplete `{prefix` at the caret (no closing `}` yet).
#[derive(Debug, Clone, PartialEq, Eq)]
struct IncompleteVarRef {
    /// Character index of `{`.
    start_char: usize,
    /// Text after `{` up to the caret.
    prefix: String,
}

/// Identifier-shaped incomplete prefix (empty, or `[A-Za-z_][A-Za-z0-9_]*`).
fn is_incomplete_ref_prefix(after: &str) -> bool {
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
fn find_incomplete_var_ref(text: &str, cursor_char: usize) -> Option<IncompleteVarRef> {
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

fn byte_index_from_char_index(s: &str, char_index: usize) -> usize {
    s.char_indices()
        .nth(char_index)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

/// Filter known names by prefix (case-insensitive); empty prefix → all (up to limit).
fn var_completion_options(prefix: &str, known: &KnownVariableNames, limit: usize) -> Vec<String> {
    let p = prefix.to_ascii_lowercase();
    let mut names: Vec<String> = known.iter().map(str::to_string).collect();
    names.sort_by_key(|a| a.to_ascii_lowercase());
    names
        .into_iter()
        .filter(|n| p.is_empty() || n.to_ascii_lowercase().starts_with(&p))
        .take(limit)
        .collect()
}

fn format_ref_insertion(name: &str) -> String {
    format!("{{{name}}}")
}

fn apply_var_completion(
    value: &mut String,
    start_char: usize,
    cursor_char: usize,
    name: &str,
) -> usize {
    let start_byte = byte_index_from_char_index(value, start_char);
    let end_byte = byte_index_from_char_index(value, cursor_char);
    let insertion = format_ref_insertion(name);
    value.replace_range(start_byte..end_byte, &insertion);
    start_char + insertion.chars().count()
}

#[derive(Clone, Default)]
struct VarAutocompleteNav {
    selected: usize,
    prefix: String,
}

/// Capture nav keys (and consume them) when autocomplete was open last frame.
fn take_var_ac_keys(ui: &mut egui::Ui, was_open: bool) -> (bool, bool, bool, bool) {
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

/// Finite field width for TextEdit / overlay hit targets.
///
/// Callers may pass [`f32::INFINITY`] to mean "fill remaining row space".
/// Non-finite widths must never reach `Rect::expand2` — that reports an
/// infinite min size and ratchets parent windows forever. Use
/// [`crate::widgets::visible_width`] (not `available_width`) so fill does not
/// claim leftover room toward Window `max_size`.
pub(crate) fn resolve_edit_width(ui: &egui::Ui, desired_width: f32, reserve_trailing: f32) -> f32 {
    if desired_width.is_finite() {
        desired_width.max(0.0)
    } else {
        (crate::widgets::visible_width(ui) - reserve_trailing).max(40.0)
    }
}

pub(crate) fn validation_icon_reserve(ui: &egui::Ui, validation: &EntryValidation) -> f32 {
    match validation_level(validation) {
        ValidationLevel::None => 0.0,
        ValidationLevel::Warning | ValidationLevel::Error => 18.0 + ui.spacing().item_spacing.x,
    }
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
fn var_ref_text_edit(
    ui: &mut egui::Ui,
    id: egui::Id,
    value: &mut String,
    known: &KnownVariableNames,
    desired_width: f32,
    multiline: Option<usize>,
) -> egui::Response {
    let keys = var_ref_autocomplete_keys(ui, id);

    let output = if let Some(rows) = multiline {
        egui::TextEdit::multiline(value)
            .id(id)
            .desired_width(desired_width)
            .desired_rows(rows)
            .show(ui)
    } else {
        egui::TextEdit::singleline(value)
            .id(id)
            .desired_width(desired_width)
            .margin(crate::widgets::num_entry::TEXT_STEPPER_MARGIN)
            .show(ui)
    };
    if multiline.is_none() {
        // Same S-stroke column as `num_entry`; appears only while the text is
        // a pure integer (`{var}`/expression content gets plain text editing).
        crate::widgets::num_entry::string_steppers(
            ui,
            id,
            output.response.rect,
            value,
            i32::MIN..=i32::MAX,
        );
    }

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

/// Shared suggestion-popup chrome; callers retain token grammar, key routing,
/// suggestion filtering, and row content. A leaf popup needs no nested registration.
pub(crate) fn show_autocomplete_popup(
    response: &egui::Response,
    id: egui::Id,
    popup_width: f32,
    max_height: f32,
    add_suggestions: impl FnOnce(&mut egui::Ui),
) {
    egui::Popup::from_response(response)
        .id(id)
        .open(true)
        .align(RectAlign::BOTTOM_START)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(popup_width)
        .show(|ui| {
            ui.set_min_width(popup_width);
            ui.set_max_height(max_height);
            crate::widgets::show_dialog_scroll(ui, popup_width, max_height, |ui| {
                ui.set_max_width(popup_width);
                add_suggestions(ui);
            });
        });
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
    show_autocomplete_popup(
        response,
        ac_id.with("popup"),
        popup_width,
        crate::widgets::SUGGEST_POPUP_MAX_H,
        |ui| {
            for (i, name) in suggestions.iter().enumerate() {
                let selected = i == nav.selected;
                let label = format_ref_insertion(name);
                let resp = ui.selectable_label(selected, egui::RichText::new(label).monospace());
                if resp.clicked() {
                    chosen = Some(name.clone());
                }
                if selected {
                    resp.scroll_to_me(None);
                }
            }
        },
    );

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

/// Click-to-edit overlay over a painted var chip/readout: keyboard-focusable,
/// with a focus ring and AccessKit metadata (reads as the text field it opens).
fn click_to_edit_hit(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    id: egui::Id,
    label: &str,
    value: &str,
) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    crate::widgets::paint_keyboard_focus_ring(ui, rect, &resp);
    let enabled = ui.is_enabled();
    let text = if label.is_empty() {
        value.to_string()
    } else {
        format!("{label}: {value}")
    };
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, enabled, text.clone())
    });
    resp
}

/// Options for [`chip_or_edit`].
#[derive(Clone, Copy)]
struct ChipEdit<'a> {
    /// Reserve this width for the chip slot (`None` keeps the chip's natural size).
    target_width: Option<f32>,
    /// Whether the unfocused field shows its chip instead of the editor.
    show_overlay: fn(&str, bool) -> bool,
    help: &'a str,
}

/// Paint a chip and, when `target_width` is set, reserve the same width as the
/// editor so the click target is this field's layout slot — never a rect that
/// spills into a neighbor (symmetric [`Rect::expand2`] stole clicks leftward;
/// a rightward-only expand overlapped the next AccessKit node).
fn paint_chip_slot(
    ui: &mut egui::Ui,
    target_width: Option<f32>,
    value: &str,
    chip: impl FnOnce(&mut egui::Ui, &str) -> egui::Response,
) -> egui::Rect {
    let chip_resp = chip(ui, value);
    match target_width {
        Some(w) => {
            // `allocate_exact_size` after the chip inserts `item_spacing`; subtract
            // it so chip + gap + pad == `w` instead of `w + spacing`.
            let gap = ui.spacing().item_spacing.x;
            let pad_w = (w - chip_resp.rect.width() - gap).max(0.0);
            if pad_w > 0.0 {
                let (pad, _) = ui
                    .allocate_exact_size(Vec2::new(pad_w, chip_resp.rect.height()), Sense::hover());
                chip_resp.rect.union(pad)
            } else {
                chip_resp.rect
            }
        }
        None => chip_resp.rect,
    }
}

/// Paint a var chip that swaps to the real editor on click, or the editor itself.
fn chip_or_edit(
    ui: &mut egui::Ui,
    key: &str,
    label: &str,
    value: &mut String,
    opts: ChipEdit<'_>,
    chip: impl FnOnce(&mut egui::Ui, &str) -> egui::Response,
    edit: impl FnOnce(&mut egui::Ui, egui::Id, &mut String) -> egui::Response,
) -> egui::Response {
    let ChipEdit {
        target_width,
        show_overlay,
        help,
    } = opts;
    let id = ui.id().with((key, label));
    let focused = ui.memory(|m| m.has_focus(id));
    if show_overlay(value, focused) {
        let rect = paint_chip_slot(ui, target_width, value, chip);
        let hit = crate::action_tooltip::help::tip(
            click_to_edit_hit(ui, rect, id.with("overlay_hit"), label, value),
            help,
        );
        if hit.clicked() {
            ui.memory_mut(|m| m.request_focus(id));
        }
        hit
    } else {
        crate::action_tooltip::help::tip(edit(ui, id, value), help)
    }
}

/// Variable-name field that becomes a nested chip when unfocused.
#[expect(
    clippy::too_many_arguments,
    reason = "var-name editor: icon, label, theme, width, and help text"
)]
pub fn var_name_text_edit(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    value: &mut String,
    known: &KnownVariableNames,
    is_dark: bool,
    desired_width: f32,
    help: &str,
) {
    crate::widgets::pair_labeled(ui, icon, label, |ui| {
        let width = resolve_edit_width(ui, desired_width, 0.0);
        let _resp = chip_or_edit(
            ui,
            "var_name_edit",
            label,
            value,
            ChipEdit {
                target_width: Some(width),
                show_overlay: should_show_var_name_overlay,
                help,
            },
            |ui, value| paint_nested_var_chip(ui, value, known, is_dark),
            |ui, id, value| {
                ui.add(
                    egui::TextEdit::singleline(value)
                        .id(id)
                        .desired_width(width),
                )
            },
        );
    });
}

/// Severity of a validated entry. Error beats warning beats none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationLevel {
    None,
    Warning,
    Error,
}

/// Single predicate for a validated entry: error iff `error` non-empty;
/// warning iff `warning` non-empty and no error; error > warning > none.
pub fn validation_level(v: &EntryValidation) -> ValidationLevel {
    if !v.error.is_empty() {
        ValidationLevel::Error
    } else if !v.warning.is_empty() {
        ValidationLevel::Warning
    } else {
        ValidationLevel::None
    }
}

/// Trailing error/warning icon. Errors take priority.
pub fn paint_entry_validation_icon(ui: &mut egui::Ui, v: &EntryValidation) {
    match validation_level(v) {
        ValidationLevel::Error => {
            crate::widgets::error_icon(ui, v.error.as_str());
        }
        ValidationLevel::Warning => {
            crate::widgets::warn_icon(ui, v.warning.as_str());
        }
        ValidationLevel::None => {}
    }
}

/// Stroke color for compact validated chips (error > warning > none).
pub fn entry_validation_stroke(v: &EntryValidation) -> Option<Stroke> {
    match validation_level(v) {
        ValidationLevel::Error => Some(Stroke::new(1.5, crate::theme::error_fg())),
        ValidationLevel::Warning => Some(Stroke::new(1.5, crate::theme::warn_fg())),
        ValidationLevel::None => None,
    }
}

/// Hover tip for a validated entry (error preferred).
pub fn entry_validation_tip(v: &EntryValidation) -> Option<&str> {
    match validation_level(v) {
        ValidationLevel::Error => Some(v.error.as_str()),
        ValidationLevel::Warning => Some(v.warning.as_str()),
        ValidationLevel::None => None,
    }
}

/// Labeled var-ref field with live validation icon.
///
/// Presentation of one var-ref field, separate from its value and theme.
#[derive(Clone, Copy)]
pub struct VarFieldOpts<'a> {
    /// Finite width, or [`f32::INFINITY`] to fill the remaining row.
    pub desired_width: f32,
    pub validation: &'a EntryValidation,
    /// Phosphor glyph for the field icon.
    pub icon: &'a str,
    /// Description appended to the icon's `name:` tooltip; empty for none.
    pub help: &'a str,
}

/// Pass a finite width, or [`f32::INFINITY`] to fill the remaining row
/// (after the label, leaving room for a validation icon when present).
pub fn validated_var_ref_edit(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    theme: VarTheme<'_>,
    opts: VarFieldOpts<'_>,
) {
    let VarFieldOpts { icon, .. } = opts;
    crate::widgets::pair_labeled(ui, icon, label, |ui| {
        let _resp = paint_validated_var_ref(ui, label, value, theme, opts);
    });
}

pub(crate) fn paint_validated_var_ref(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    theme: VarTheme<'_>,
    opts: VarFieldOpts<'_>,
) -> egui::Response {
    let VarTheme {
        known_vars: known,
        is_dark,
    } = theme;
    let VarFieldOpts {
        desired_width,
        validation,
        help,
        ..
    } = opts;
    let width = resolve_edit_width(ui, desired_width, validation_icon_reserve(ui, validation));
    let resp = chip_or_edit(
        ui,
        "validated_var_ref",
        label,
        value,
        ChipEdit {
            target_width: Some(width),
            show_overlay: should_show_var_ref_overlay,
            help,
        },
        |ui, value| {
            let plain_fg = ui.visuals().text_color();
            outer_frame(ui, Color32::TRANSPARENT, |ui| {
                paint_var_ref_content(ui, value, known, is_dark, plain_fg);
            })
        },
        |ui, id, value| var_ref_text_edit(ui, id, value, known, width, None),
    );
    paint_entry_validation_icon(ui, validation);
    resp
}

/// Multiline var-ref field with live validation icon.
///
/// Pass a finite width, or [`f32::INFINITY`] to fill available width.
pub fn validated_var_ref_multiline_edit(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    theme: VarTheme<'_>,
    rows: usize,
    opts: VarFieldOpts<'_>,
) {
    let VarTheme {
        known_vars: known,
        is_dark,
    } = theme;
    let VarFieldOpts {
        desired_width,
        validation,
        icon,
        help,
    } = opts;
    crate::widgets::pair_labeled(ui, icon, label, |ui| {
        paint_entry_validation_icon(ui, validation);
        let mut width = resolve_edit_width(ui, desired_width, 0.0);
        let avail = ui.available_width();
        if avail.is_finite() {
            width = width.min(avail).max(40.0);
        }
        chip_or_edit(
            ui,
            "validated_var_ref_multi",
            label,
            value,
            ChipEdit {
                target_width: None,
                show_overlay: should_show_var_ref_overlay,
                help,
            },
            |ui, value| {
                let plain_fg = ui.visuals().text_color();
                outer_frame(ui, Color32::TRANSPARENT, |ui| {
                    ui.set_max_width(width);
                    for line in value.split('\n') {
                        paint_var_ref_content(ui, line, known, is_dark, plain_fg);
                    }
                })
            },
            |ui, id, value| var_ref_text_edit(ui, id, value, known, width, Some(rows)),
        );
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn validation_level_error_warning_none_table() {
        use super::{validation_level, ValidationLevel};
        use sqyre_validate::EntryValidation;
        let cases = [
            ("", "", ValidationLevel::None),
            ("", "warn", ValidationLevel::Warning),
            ("err", "", ValidationLevel::Error),
            ("err", "warn", ValidationLevel::Error),
        ];
        for (error, warning, expected) in cases {
            let v = EntryValidation {
                error: error.into(),
                warning: warning.into(),
            };
            assert_eq!(
                validation_level(&v),
                expected,
                "error={error:?} warning={warning:?}"
            );
        }
    }

    use super::*;
    use sqyre_domain::known_variable_set;

    #[test]
    fn resolve_edit_width_clamps_infinity_to_available() {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_max_width(200.0);
            let finite = resolve_edit_width(ui, 160.0, 0.0);
            assert_eq!(finite, 160.0);
            let fill = resolve_edit_width(ui, f32::INFINITY, 20.0);
            assert!(fill.is_finite(), "fill width must be finite");
            assert!(fill <= ui.available_width());
            assert!(fill >= 40.0);
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn var_ref_overlay_only_when_unfocused_with_ref() {
        assert!(should_show_var_ref_overlay("{x}", false));
        assert!(!should_show_var_ref_overlay("{x}", true));
        assert!(!should_show_var_ref_overlay("plain", false));
        assert!(!should_show_var_ref_overlay("", false));
        assert!(should_show_var_ref_overlay("1+{count}", false));
    }

    #[test]
    fn var_name_overlay_when_nonempty_unfocused() {
        assert!(should_show_var_name_overlay("count", false));
        assert!(!should_show_var_name_overlay("count", true));
        assert!(!should_show_var_name_overlay("  ", false));
        assert!(!should_show_var_name_overlay("", false));
    }

    #[test]
    fn chip_slot_reserves_editor_width_without_overlapping_neighbor() {
        let ctx = egui::Context::default();
        let known = known_variable_set(["Left", "Right"]);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 120.0));
        let mut left_slot = egui::Rect::NOTHING;
        let mut right_slot = egui::Rect::NOTHING;

        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                ui.horizontal(|ui| {
                    left_slot = paint_chip_slot(ui, Some(160.0), "Left", |ui, v| {
                        paint_nested_var_chip(ui, v, &known, true)
                    });
                    right_slot = paint_chip_slot(ui, Some(160.0), "Right", |ui, v| {
                        paint_nested_var_chip(ui, v, &known, true)
                    });
                });
            },
        )
        .drop_without_applying_deltas();

        assert!(
            (left_slot.width() - 160.0).abs() < 1.0,
            "left slot should match editor width, got {}",
            left_slot.width()
        );
        assert!(
            left_slot.max.x <= right_slot.min.x + f32::EPSILON,
            "left slot must not spill into the right field: {left_slot:?} vs {right_slot:?}"
        );
        assert!(
            !right_slot.contains(left_slot.center()),
            "right slot must not cover the left chip center"
        );
    }

    #[test]
    fn click_on_left_chip_focuses_left_editor_not_neighbor() {
        let ctx = egui::Context::default();
        let known = known_variable_set(["Left", "Right"]);
        let mut left = "Left".to_string();
        let mut right = "Right".to_string();
        let mut left_center = egui::Pos2::ZERO;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 120.0));
        let opts = ChipEdit {
            target_width: Some(160.0),
            show_overlay: should_show_var_name_overlay,
            help: "",
        };

        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                ui.horizontal(|ui| {
                    let hit = chip_or_edit(
                        ui,
                        "var_name_edit",
                        "left",
                        &mut left,
                        opts,
                        |ui, v| paint_nested_var_chip(ui, v, &known, true),
                        |ui, id, v| {
                            ui.add(egui::TextEdit::singleline(v).id(id).desired_width(160.0))
                        },
                    );
                    // Click near the left edge of the slot (on the chip, not the pad).
                    left_center = egui::pos2(hit.rect.min.x + 10.0, hit.rect.center().y);
                    chip_or_edit(
                        ui,
                        "var_name_edit",
                        "right",
                        &mut right,
                        opts,
                        |ui, v| paint_nested_var_chip(ui, v, &known, true),
                        |ui, id, v| {
                            ui.add(egui::TextEdit::singleline(v).id(id).desired_width(160.0))
                        },
                    );
                });
            },
        )
        .drop_without_applying_deltas();

        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![
                    egui::Event::PointerMoved(left_center),
                    egui::Event::PointerButton {
                        pos: left_center,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::default(),
                    },
                    egui::Event::PointerButton {
                        pos: left_center,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::default(),
                    },
                ],
                ..Default::default()
            },
            |ui| {
                ui.horizontal(|ui| {
                    chip_or_edit(
                        ui,
                        "var_name_edit",
                        "left",
                        &mut left,
                        opts,
                        |ui, v| paint_nested_var_chip(ui, v, &known, true),
                        |ui, id, v| {
                            ui.add(egui::TextEdit::singleline(v).id(id).desired_width(160.0))
                        },
                    );
                    chip_or_edit(
                        ui,
                        "var_name_edit",
                        "right",
                        &mut right,
                        opts,
                        |ui, v| paint_nested_var_chip(ui, v, &known, true),
                        |ui, id, v| {
                            ui.add(egui::TextEdit::singleline(v).id(id).desired_width(160.0))
                        },
                    );
                });
            },
        )
        .drop_without_applying_deltas();

        let mut left_has = false;
        let mut right_has = false;
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                ui.horizontal(|ui| {
                    let left_id = ui.id().with(("var_name_edit", "left"));
                    let right_id = ui.id().with(("var_name_edit", "right"));
                    left_has = ui.memory(|m| m.has_focus(left_id));
                    right_has = ui.memory(|m| m.has_focus(right_id));
                    chip_or_edit(
                        ui,
                        "var_name_edit",
                        "left",
                        &mut left,
                        opts,
                        |ui, v| paint_nested_var_chip(ui, v, &known, true),
                        |ui, id, v| {
                            ui.add(egui::TextEdit::singleline(v).id(id).desired_width(160.0))
                        },
                    );
                    chip_or_edit(
                        ui,
                        "var_name_edit",
                        "right",
                        &mut right,
                        opts,
                        |ui, v| paint_nested_var_chip(ui, v, &known, true),
                        |ui, id, v| {
                            ui.add(egui::TextEdit::singleline(v).id(id).desired_width(160.0))
                        },
                    );
                });
            },
        )
        .drop_without_applying_deltas();

        assert!(
            left_has && !right_has,
            "left chip click must focus left editor (left={left_has} right={right_has})"
        );
    }

    #[test]
    fn incomplete_var_ref_at_caret() {
        let r = find_incomplete_var_ref("x={co", 5).unwrap();
        assert_eq!(r.start_char, 2);
        assert_eq!(r.prefix, "co");

        let r = find_incomplete_var_ref("{", 1).unwrap();
        assert_eq!(r.start_char, 0);
        assert_eq!(r.prefix, "");

        assert!(find_incomplete_var_ref("{count}", 7).is_none());
        assert!(find_incomplete_var_ref("plain", 5).is_none());
        assert!(find_incomplete_var_ref("{a b", 4).is_none());
        // `{{` is a literal-`{` escape. `$` before `{` is not a reference.
        assert!(find_incomplete_var_ref("{{co", 4).is_none());
        assert!(find_incomplete_var_ref("a=${b", 5).is_none());
        assert!(find_incomplete_var_ref("${", 2).is_none());
    }

    #[test]
    fn completion_filters_and_applies() {
        let known: KnownVariableNames = ["Count", "Cols", "other"].into_iter().collect();
        let opts = var_completion_options("c", &known, 10);
        assert_eq!(opts, vec!["Cols".to_string(), "Count".to_string()]);

        let mut text = "1+{co".to_string();
        let cursor = apply_var_completion(&mut text, 2, 5, "Count");
        assert_eq!(text, "1+{Count}");
        assert_eq!(cursor, 9);
    }

    #[test]
    fn paint_smoke_with_nested_refs() {
        let ctx = egui::Context::default();
        let known = known_variable_set(["count"]);
        ctx.run_ui(egui::RawInput::default(), |ui| {
            paint_value_pill(ui, "1+{count}", "setvariable", &known, false);
            paint_variable_name_pill(ui, "Variable", "count", "setvariable", &known, false);
            paint_nested_var_chip(ui, "missing", &known, false);
            let pill = SummaryPill {
                text: "{step}".into(),
                prefix: None,
            };
            paint_summary_pill_tip(ui, "setvariable", &pill, &known, true);
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn summary_pills_fit_tree_row_at_hidpi() {
        let ctx = egui::Context::default();
        let known = known_variable_set(["count"]);
        for (ppp, base) in [(1.0, 14.0_f32), (1.5, 14.0), (2.0, 16.0), (1.25, 20.0)] {
            ctx.set_pixels_per_point(ppp);
            let mut style = (*ctx.global_style()).clone();
            style.text_styles.insert(
                egui::TextStyle::Small,
                egui::FontId::proportional((base * 0.85).round()),
            );
            style
                .text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(base));
            ctx.set_global_style(style);
            ctx.run_ui(egui::RawInput::default(), |ui| {
                let row_h = crate::paint_metrics::row_height(ui);
                ui.horizontal(|ui| {
                    let value = paint_value_pill(ui, "{count}", "click", &known, true);
                    let name = paint_variable_name_pill(ui, "Var", "count", "click", &known, true);
                    for pill in [value, name] {
                        assert!(
                            pill.rect.height() <= row_h + 0.01,
                            "ppp {ppp} base {base}: pill {:.2} > row {row_h:.2}",
                            pill.rect.height()
                        );
                    }
                });
            })
            .drop_without_applying_deltas();
        }
    }

    #[test]
    fn plain_value_and_name_pills_share_row_height() {
        let ctx = egui::Context::default();
        let known = known_variable_set(["foundY"]);
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.horizontal(|ui| {
                let name =
                    paint_variable_name_pill(ui, "Variable", "foundY", "setvariable", &known, true);
                let plain = paint_value_pill(ui, "foundY -10", "setvariable", &known, true);
                let with_ref = paint_value_pill(ui, "{foundY} -10", "setvariable", &known, true);
                for (label, value) in [("plain", plain), ("ref", with_ref)] {
                    assert!(
                        (name.rect.height() - value.rect.height()).abs() < 0.5,
                        "{label}: name {:.1} vs value {:.1}",
                        name.rect.height(),
                        value.rect.height()
                    );
                    assert!(
                        (name.rect.min.y - value.rect.min.y).abs() < 0.5,
                        "{label}: tops diverge name {:.1} vs value {:.1}",
                        name.rect.min.y,
                        value.rect.min.y
                    );
                }
            });
        })
        .drop_without_applying_deltas();
    }

    /// Tip summary rows wrap whole units. A mid-row leftover narrower than
    /// `{foundY} - 10` must keep the expression pill single-line (and move it
    /// to the next row) — not wrap raw `${}` text inside the pastel chrome.
    #[test]
    fn tip_expression_pills_stay_single_line_on_wrap_row() {
        let ctx = egui::Context::default();
        let known = known_variable_set(["foundY"]);
        let expr = SummaryPill {
            text: "{foundY} - 10".into(),
            prefix: None,
        };
        let tip_w = 200.0_f32;
        let mut ref_h = 0.0_f32;
        let mut tip_h = 0.0_f32;
        let mut spacer_max_y = 0.0_f32;
        let mut expr_min_y = 0.0_f32;
        for frame in 0..6 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1024.0, 768.0),
                )),
                time: Some(frame as f64 * 0.25),
                predicted_dt: 0.25,
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| {
                // Unconstrained reference: segmented expression pill height.
                ref_h = paint_value_pill(ui, &expr.text, "setvariable", &known, true)
                    .rect
                    .height();
                ui.set_width(tip_w);
                ui.set_max_width(tip_w);
                crate::widgets::wrapped_row(ui, |ui| {
                    crate::widgets::with_dense_spacing(ui, |ui| {
                        let band_h = crate::paint_metrics::summary_pill_height(ui);
                        // Leave only a narrow leftover so the expression cannot fit
                        // mid-row (the old wrapping-Label overflow path).
                        let prev_h = ui.spacing().interact_size.y;
                        crate::widgets::with_interact_height(ui, band_h, |ui| {
                            let spacer = crate::widgets::wrap_unit(ui, |ui| {
                                crate::widgets::with_interact_height(ui, prev_h, |ui| {
                                    ui.allocate_exact_size(
                                        egui::vec2(tip_w - 36.0, band_h),
                                        Sense::hover(),
                                    )
                                    .1
                                })
                            })
                            .inner;
                            spacer_max_y = spacer.rect.max.y;
                            let painted = crate::widgets::wrap_unit(ui, |ui| {
                                crate::widgets::with_interact_height(ui, prev_h, |ui| {
                                    paint_summary_pill_tip(ui, "setvariable", &expr, &known, true)
                                })
                            })
                            .inner;
                            tip_h = painted.rect.height();
                            expr_min_y = painted.rect.min.y;
                        });
                    });
                });
            });
            out.drop_without_applying_deltas();
        }
        assert!(
            (tip_h - ref_h).abs() < 0.5,
            "tip expression pill stacked inside chrome: ref {ref_h:.1} vs tip {tip_h:.1}"
        );
        assert!(
            expr_min_y >= spacer_max_y - 1.0,
            "expression pill stayed on the leftover slot instead of wrapping to the next row \
             (spacer max y {spacer_max_y:.1}, expr min y {expr_min_y:.1})"
        );
    }
}
