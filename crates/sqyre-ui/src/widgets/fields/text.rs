//! Form field helpers (text, search, combo).
use crate::help;
use crate::help::chrome as ht;
use crate::text::elide::{combo_text_elided, text_hover_if};
use crate::widgets::num_entry::{num_entry, NumEntry};
use egui;
use std::ops::RangeInclusive;

/// Standard single-line text edit width.
pub(crate) const W_TEXT: f32 = 220.0;
/// Standard variable / scalar ref edit width.
pub(crate) const W_VAR: f32 = 160.0;

/// Focus the search field once when a picker/dialog opens (`id` should be stable per window).
pub(crate) fn focus_search_once(ui: &mut egui::Ui, id: egui::Id, resp: &egui::Response) {
    let key = id.with("focus_search_once");
    let needs = ui.ctx().data_mut(|d| *d.get_temp_mut_or(key, true));
    if needs {
        resp.request_focus();
        ui.ctx().data_mut(|d| d.insert_temp(key, false));
    }
}

/// Clear one-shot focus so the next open focuses again.
pub(crate) fn reset_focus_search(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|d| d.insert_temp(id.with("focus_search_once"), true));
}

/// Options for [`hint_labeled_text_edit`].
#[derive(Clone, Copy)]
pub(crate) struct HintLabeledEditOpts {
    /// Stable widget id (needed when siblings appear/disappear around the field).
    pub id: Option<egui::Id>,
    /// `TextEdit::desired_width`; `None` leaves egui's default.
    pub(crate) desired_width: Option<f32>,
    /// When false, the edit is shown disabled.
    pub enabled: bool,
}

impl Default for HintLabeledEditOpts {
    fn default() -> Self {
        Self {
            id: None,
            desired_width: None,
            enabled: true,
        }
    }
}

/// Single-line edit whose AccessKit name is the hint (hint alone is not a name).
///
/// Shared by search rows, tag drafts, and DE header search — same AT contract.
pub(crate) fn hint_labeled_text_edit(
    ui: &mut egui::Ui,
    value: &mut String,
    hint: &str,
    opts: HintLabeledEditOpts,
) -> egui::Response {
    let HintLabeledEditOpts {
        id,
        desired_width,
        enabled,
    } = opts;
    let mut edit = egui::TextEdit::singleline(value);
    if let Some(id) = id {
        edit = edit.id(id);
    }
    if let Some(w) = desired_width {
        edit = edit.desired_width(w);
    }
    if !hint.is_empty() {
        edit = edit.hint_text(hint);
    }
    // Prefer `ui.add` when enabled so AccessKit typing updates the bound string
    // the same way raw TextEdit call sites do (see DE header / tag draft).
    let resp = if enabled {
        ui.add(edit)
    } else {
        ui.add_enabled(false, edit)
    };
    if !hint.is_empty() {
        let label = hint.to_owned();
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, enabled, label.clone())
        });
    }
    resp
}

pub(super) fn selected_text_hover(
    ui: &egui::Ui,
    response: egui::Response,
    selected: &str,
    help_text: &str,
) -> egui::Response {
    if combo_text_elided(ui, &response, selected) {
        return if help_text.is_empty() {
            text_hover_if(response, selected, true)
        } else {
            response.on_hover_text(format!("{selected}\n\n{help_text}"))
        };
    }
    help::tip(response, help_text)
}

pub(crate) fn text_field(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    help_text: &str,
    value: &mut String,
) {
    text_field_opts(ui, icon, label, help_text, value, TextFieldOpts::default());
}

/// Options for [`text_field_opts`].
#[derive(Clone, Copy)]
pub(crate) struct TextFieldOpts {
    /// `desired_width` for the edit; default is [`W_TEXT`].
    pub width: f32,
}

impl Default for TextFieldOpts {
    fn default() -> Self {
        Self { width: W_TEXT }
    }
}

/// [`text_field`] with explicit options.
pub(crate) fn text_field_opts(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    help_text: &str,
    value: &mut String,
    opts: TextFieldOpts,
) {
    crate::layout::pair_labeled(ui, icon, label, |ui| {
        let width = if opts.width.is_finite() {
            opts.width
        } else {
            finite_room(ui).max(24.0)
        };
        help::tip(
            ui.add(egui::TextEdit::singleline(value).desired_width(width)),
            help_text,
        );
    });
}

/// Labeled Name edit that hugs its text via [`name_edit_width`] (catalog entities,
/// rename rows). Prefer this over a raw [`egui::TextEdit`] for Name fields.
pub(crate) fn name_text_field(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    help_text: &str,
    value: &mut String,
) {
    crate::layout::pair_labeled(ui, icon, label, |ui| {
        let width = name_edit_width(ui, value, "");
        help::tip(
            ui.add(egui::TextEdit::singleline(value).desired_width(width)),
            help_text,
        );
    });
}

/// Width for a content-sized Name edit: hugs the text (or `hint` while empty),
/// grows as the text fills, and stops at the row's visible width — the
/// singleline scrolls inside the box past that.
pub(crate) fn name_edit_width(ui: &egui::Ui, text: &str, hint: &str) -> f32 {
    name_edit_width_limited(ui, text, hint, f32::INFINITY)
}

/// Narrowest name entry that still shows a few characters (`interact_size.y * 4`).
pub(crate) fn name_edit_floor(ui: &egui::Ui) -> f32 {
    ui.spacing().interact_size.y * 4.0
}

/// [`name_edit_width`] that also stops at `limit`.
///
/// Below the usual floor the field still shrinks so a neighbor can stay on
/// the row; past the cap the singleline scrolls inside the box.
pub(crate) fn name_edit_width_limited(ui: &egui::Ui, text: &str, hint: &str, limit: f32) -> f32 {
    let shown = if text.trim().is_empty() { hint } else { text };
    let font = egui::TextStyle::Body.resolve(ui.style());
    let text_w = ui
        .painter()
        .layout_no_wrap(shown.to_owned(), font, egui::Color32::WHITE)
        .size()
        .x;
    // TextEdit margin (8) + frame stroke (~2) + caret/selection slop.
    let w = text_w + 18.0;
    let min = name_edit_floor(ui);
    let visible = crate::layout::visible_width(ui);
    let room = if limit.is_finite() {
        visible.min(limit).max(1.0)
    } else {
        visible.max(min)
    };
    let floor = if limit.is_finite() {
        min.min(room)
    } else {
        min
    };
    w.clamp(floor, room)
}

/// Options for [`num_text_field_opts`].
#[derive(Clone)]
pub(crate) struct NumFieldOpts {
    /// `desired_width` for the edit; default is [`W_TEXT`].
    pub width: f32,
    /// Accepted integer range (the steppers clamp to it).
    pub range: RangeInclusive<i32>,
}

/// Labeled integer-capable text field (see [`num_text_edit`]).
pub(crate) fn num_text_field_opts(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    help_text: &str,
    value: &mut String,
    opts: NumFieldOpts,
) {
    crate::layout::pair_labeled(ui, icon, label, |ui| {
        help::tip(
            crate::widgets::num_text_edit(ui, value, opts.width, opts.range.clone()),
            help_text,
        );
    });
}

/// [`egui::TextEdit`] with the S-stroke stepper column reserved on its right
/// edge — the same steppers [`num_entry`] fields get. Steppers appear only
/// while `value` parses as a pure integer; steps clamp to `range`.
pub(crate) fn num_text_edit(
    ui: &mut egui::Ui,
    value: &mut String,
    width: f32,
    range: RangeInclusive<i32>,
) -> egui::Response {
    let resp = ui.add(
        egui::TextEdit::singleline(value)
            .desired_width(width)
            .margin(crate::widgets::num_entry::TEXT_STEPPER_MARGIN),
    );
    crate::widgets::num_entry::string_steppers(ui, resp.id, resp.rect, value, range);
    resp
}

/// One row whose `fill` content (e.g. a `desired_width(f32::INFINITY)` field)
/// takes only the width left after `trailing`.
///
/// A fill-width widget followed by siblings in a plain `horizontal` pushes them
/// past the pane edge; egui then widens the parent region, so right-aligned
/// footers and later full-width content stay off-screen at any window size.
/// `trailing` is laid out right-to-left: the first widget added is rightmost.
pub(crate) fn fill_row<R>(
    ui: &mut egui::Ui,
    trailing: impl FnOnce(&mut egui::Ui),
    fill: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.horizontal(|ui| {
        // A reserved floating-scrollbar lane shrinks the scroll clip but not
        // max_rect — bound the row to the clip so `trailing` cannot land in it.
        crate::layout::clamp_row_right_to_clip(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            trailing(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), fill)
                .inner
        })
        .inner
    })
    .inner
}

/// Options for [`search_field`].
pub(crate) struct SearchFieldOpts<'a> {
    /// Placeholder inside the field; empty for none.
    pub hint: &'a str,
    /// Focus the field once when this surface opens
    /// ([`focus_search_once`] keyed off this window/picker id).
    pub focus_id: Option<egui::Id>,
    /// Trailing red eraser that empties the field while it has text.
    pub(crate) clearable: bool,
    /// Pinned field id — needed when a sibling drawn before the field (e.g.
    /// the toggling clear eraser) would shift the auto id and drop keyboard focus.
    pub(crate) stable_id: Option<egui::Id>,
    /// Icon button inside the pair, after the clear eraser.
    pub(crate) trailing: Option<SearchTrailing<'a>>,
}

/// Trailing icon drawn inside a [`search_field`] pair.
pub(crate) struct SearchTrailing<'a> {
    pub glyph: &'a str,
    pub tip: &'a str,
    pub tone: crate::widgets::ButtonTone,
}

/// Outcome of [`search_field`].
pub(crate) struct SearchFieldResp {
    /// The field's response — the magnifier's when the field drops for width.
    /// `has_focus` / `request_focus` / `surrender_focus` apply to it.
    pub response: egui::Response,
    /// Query text changed this frame (edit or eraser clear — `value` is already updated).
    pub changed: bool,
    /// The [`SearchFieldOpts::trailing`] icon was clicked this frame.
    pub(crate) trailing_clicked: bool,
}

/// Magnifier + fill-width filter field (+ optional trailing clear eraser) — the
/// one search row for lists, pickers, dialogs, and panels.
///
/// The magnifier, the edit, the eraser, and any [`SearchTrailing`] share one
/// [`super::pair_icon`] frame. Wrap the row in [`super::show_overflow`] or a
/// [`fill_row`] slot when siblings share the row.
pub(crate) fn search_field(
    ui: &mut egui::Ui,
    value: &mut String,
    opts: SearchFieldOpts<'_>,
) -> SearchFieldResp {
    let SearchFieldOpts {
        hint,
        focus_id,
        clearable,
        stable_id,
        trailing,
    } = opts;
    // `body` holds the `&mut String`, so snapshot emptiness before it is built.
    let has_text = !value.is_empty();
    let trailing = trailing.map(|action| (action.glyph, action.tip, action.tone));
    // egui never allocates a TextEdit narrower than 24px (`MIN_WIDTH`), so
    // below that the field's rect underlaps what follows it. A sliver-wide
    // field is unusable anyway — drop it and keep the icon.
    if ui.available_width() < 24.0 {
        let response = search_icon(ui);
        let trailing_clicked = trailing.is_some_and(|(glyph, tip, tone)| {
            ui.add(crate::widgets::Button::icon(glyph, tip).tone(tone))
                .clicked()
        });
        return SearchFieldResp {
            changed: false,
            response,
            trailing_clicked,
        };
    }
    let show_clear = clearable && has_text;
    let has_trailing = trailing.is_some();
    let slots = u32::from(show_clear) + u32::from(has_trailing);
    let mut cleared = false;
    let mut trailing_clicked = false;
    let response = if slots == 0 {
        crate::layout::pair_leading(
            ui,
            |ui| {
                search_icon(ui);
            },
            |ui| search_edit(ui, value, hint, stable_id, focus_id, 0),
        )
        .inner
    } else {
        let mut clear_slot = |ui: &mut egui::Ui| {
            cleared = crate::widgets::clear_icon_button(ui, "Clear search").clicked();
        };
        let mut extra_slot = |ui: &mut egui::Ui| {
            if let Some((glyph, tip, tone)) = trailing {
                trailing_clicked = ui
                    .add(crate::widgets::Button::icon(glyph, tip).tone(tone))
                    .clicked();
            }
        };
        let mut slot_refs: Vec<&mut dyn FnMut(&mut egui::Ui)> = Vec::with_capacity(2);
        if show_clear {
            slot_refs.push(&mut clear_slot);
        }
        if has_trailing {
            slot_refs.push(&mut extra_slot);
        }
        crate::layout::pair_slots(
            ui,
            |ui| {
                search_icon(ui);
            },
            |ui| search_edit(ui, value, hint, stable_id, focus_id, slots),
            &mut slot_refs,
        )
        .inner
    };
    if cleared {
        value.clear();
    }
    SearchFieldResp {
        changed: cleared || response.changed(),
        response,
        trailing_clicked,
    }
}

/// Remaining width that is actually finite: layout budget, else the clip.
pub(crate) fn finite_room(ui: &egui::Ui) -> f32 {
    let avail = ui.available_width();
    let clip = (ui.clip_rect().right() - ui.cursor().left()).max(0.0);
    if avail.is_finite() && clip.is_finite() {
        avail.min(clip)
    } else if avail.is_finite() {
        avail
    } else if clip.is_finite() && clip > 1.0 {
        clip
    } else {
        240.0
    }
}

fn search_icon(ui: &mut egui::Ui) -> egui::Response {
    let icon = ui
        .label(egui::RichText::new(
            egui_phosphor::regular::MAGNIFYING_GLASS,
        ))
        .on_hover_text(ht::FIELD_SEARCH);
    icon.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Label, true, "Search".to_owned())
    });
    icon
}

fn search_edit(
    ui: &mut egui::Ui,
    value: &mut String,
    hint: &str,
    stable_id: Option<egui::Id>,
    focus_id: Option<egui::Id>,
    trailing_slots: u32,
) -> egui::Response {
    // A finite width, never `INFINITY`. Inside an overflow scroller
    // `available_width()` is infinite, and an infinite edit makes the row
    // wider than the pane so the scroller turns on and off every frame.
    // `stable_id` keeps focus when the trailing eraser appears and disappears.
    // Each trailing slot (eraser, extra icon) keeps its own gap so it stays
    // inside the pair instead of past the pane edge.
    let room = finite_room(ui);
    let slot = crate::widgets::icon_btn_side(ui) + 4.0;
    let width = (room - trailing_slots as f32 * slot).max(24.0);
    let resp = hint_labeled_text_edit(
        ui,
        value,
        hint,
        HintLabeledEditOpts {
            id: stable_id,
            desired_width: Some(width),
            enabled: true,
        },
    );
    if let Some(fid) = focus_id {
        focus_search_once(ui, fid, &resp);
    }
    resp
}

/// Labeled numeric entry (no `.prefix`); configure speed/range/etc via `configure`.
pub(crate) fn drag_field<Num: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    help_text: &str,
    value: &mut Num,
    configure: impl Fn(NumEntry<'_, Num>) -> NumEntry<'_, Num>,
) {
    drag_field_enabled(ui, icon, label, help_text, value, true, configure);
}

pub(crate) fn drag_field_enabled<Num: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    help_text: &str,
    value: &mut Num,
    enabled: bool,
    configure: impl Fn(NumEntry<'_, Num>) -> NumEntry<'_, Num>,
) {
    crate::layout::pair_labeled(ui, icon, label, |ui| {
        help::tip(
            ui.add_enabled(enabled, configure(num_entry(value))),
            help_text,
        );
    });
}
