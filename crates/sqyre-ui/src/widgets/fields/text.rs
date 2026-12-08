//! Form field helpers (text, search, combo).
use crate::help;
use crate::help::chrome as ht;
use crate::text::elide::{combo_text_elided, text_hover_if};
use crate::widgets::num_entry::{num_entry, NumEntry};
use crate::widgets::TextWidth;
use egui;
use std::ops::RangeInclusive;

/// Standard single-line text edit width.
pub(crate) const W_TEXT: f32 = 220.0;
/// Standard variable / scalar ref edit width.
pub(crate) const W_VAR: f32 = 160.0;

fn shown_frame_key(id: egui::Id) -> egui::Id {
    id.with("search_shown_frame")
}

/// Focus the search field on the frame it appears: the first paint, or the
/// first after a frame without one (its surface closed, or the field was
/// hidden). Surfaces never re-arm this on open or close.
pub(crate) fn focus_search_on_appear(ui: &mut egui::Ui, id: egui::Id, resp: &egui::Response) {
    let key = shown_frame_key(id);
    let frame = ui.ctx().cumulative_frame_nr();
    let prev = ui.ctx().data_mut(|d| {
        let prev = d.get_temp::<u64>(key);
        d.insert_temp(key, frame);
        prev
    });
    // A later pass of the same frame (`request_discard`) has already focused.
    if prev.is_none_or(|p| p.saturating_add(1) < frame) {
        resp.request_focus();
    }
}

/// Treat the field as newly shown on its next paint — for a surface that
/// stays open while its content is replaced (the next run prompt).
pub(crate) fn refocus_search(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|d| d.remove::<u64>(shown_frame_key(id)));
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

/// Labeled single-line text edit.
pub(crate) fn text_field(
    ui: &mut egui::Ui,
    field: super::FieldLabel<'_>,
    value: &mut String,
    width: TextWidth,
) {
    crate::layout::pair_labeled(ui, field.icon, field.label, |ui| {
        ui.add(
            crate::widgets::TextEdit::singleline(value)
                .width(width)
                .tip(field.help),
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

/// Options for [`num_text_field`].
#[derive(Clone)]
pub(crate) struct NumFieldOpts {
    /// `desired_width` for the edit; default is [`W_TEXT`].
    pub width: f32,
    /// Accepted integer range (the steppers clamp to it).
    pub range: RangeInclusive<i32>,
}

/// Labeled integer-capable text field (see [`crate::widgets::TextEdit::steppers`]).
pub(crate) fn num_text_field(
    ui: &mut egui::Ui,
    field: super::FieldLabel<'_>,
    value: &mut String,
    opts: NumFieldOpts,
) {
    crate::layout::pair_labeled(ui, field.icon, field.label, |ui| {
        ui.add(
            crate::widgets::TextEdit::singleline(value)
                .width(TextWidth::Fixed(opts.width))
                .steppers(opts.range.clone())
                .tip(field.help),
        );
    });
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

/// Options for [`search_field`] / [`search_row`].
#[derive(Default)]
pub(crate) struct SearchFieldOpts<'a> {
    /// Placeholder inside the field; empty for none.
    pub hint: &'a str,
    /// Focus the field when it appears ([`focus_search_on_appear`] keyed off
    /// this window/picker id).
    pub focus_id: Option<egui::Id>,
    /// Trailing red eraser that empties the field while it has text.
    pub(crate) clearable: bool,
    /// Pinned field id — needed when a sibling drawn before the field (e.g.
    /// the toggling clear eraser) would shift the auto id and drop keyboard focus.
    pub(crate) stable_id: Option<egui::Id>,
    /// Icon button inside the pair, after the clear eraser.
    pub(crate) trailing: Option<SearchTrailing<'a>>,
    /// `/` and Ctrl+F focus the field while its window is the top layer and
    /// no other widget there has focus.
    pub(crate) shortcuts: bool,
    /// No leading magnifier: a magnifier toggle beside the field already
    /// says what it is.
    pub(crate) bare: bool,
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

/// The one search row for lists, pickers, dialogs, and panels: `beside`
/// widgets (expand-all, refresh) trail a [`search_field`] that fills the rest.
/// The row scrolls sideways only when even the narrowest field overflows.
///
/// No separator follows it: the filtered body sits flush under the row.
pub(crate) fn search_row(
    ui: &mut egui::Ui,
    value: &mut String,
    opts: SearchFieldOpts<'_>,
    beside: Option<&mut (dyn FnMut(&mut egui::Ui) + '_)>,
) -> SearchFieldResp {
    crate::layout::show_overflow(ui, "search_row", 1.0, |ui| {
        fill_row(
            ui,
            |ui| {
                if let Some(beside) = beside {
                    beside(ui);
                }
            },
            |ui| search_field(ui, value, opts),
        )
    })
}

/// Magnifier + fill-width filter field (+ optional trailing clear eraser).
/// Surfaces paint it through [`search_row`]; call it directly only inside a
/// row that already owns the layout (a header strip).
///
/// The magnifier, the edit, the eraser, and any [`SearchTrailing`] share one
/// [`super::pair_icon`] frame.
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
        shortcuts,
        bare,
    } = opts;
    // A focus target needs one field id across passes: `search_row`'s overflow
    // strip may repaint the frame in a scroll area, which changes auto ids.
    let stable_id = stable_id.or_else(|| focus_id.map(|f| f.with("search_field")));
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
    let mut clear_slot = |ui: &mut egui::Ui| {
        cleared = ui
            .add(crate::widgets::Button::clear("Clear search"))
            .clicked();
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
    let mut magnifier = |ui: &mut egui::Ui| {
        search_icon(ui);
    };
    let leading: Option<&mut dyn FnMut(&mut egui::Ui)> =
        (!bare).then_some(&mut magnifier as &mut dyn FnMut(&mut egui::Ui));
    let response = crate::layout::pair_slots(
        ui,
        leading,
        |ui| search_edit(ui, value, hint, stable_id, focus_id, slots),
        &mut slot_refs,
    )
    .inner;
    drop(slot_refs);
    if cleared {
        value.clear();
    }
    if shortcuts {
        focus_on_search_shortcut(ui, &response);
    }
    SearchFieldResp {
        changed: cleared || response.changed(),
        response,
        trailing_clicked,
    }
}

/// `/` or Ctrl+F focuses `field` while its window is the top layer and no
/// other widget there holds the keyboard.
fn focus_on_search_shortcut(ui: &mut egui::Ui, field: &egui::Response) {
    let ctx = ui.ctx();
    let layer = ui.layer_id();
    if !crate::layout::focus_nav::is_top_layer(ctx, layer) {
        return;
    }
    if !field.has_focus() && crate::layout::focus_nav::focused_in_layer(ctx, layer) {
        return;
    }
    let hit = ui.input_mut(|i| {
        i.consume_key(egui::Modifiers::NONE, egui::Key::Slash)
            || i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)
    });
    if hit {
        field.request_focus();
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

/// Width one trailing icon slot (eraser, extra icon) takes inside the search
/// pair: the icon button and the hairline gap before it.
pub(crate) fn search_slot_width(ui: &egui::Ui) -> f32 {
    crate::widgets::icon_btn_side(ui) + ui.spacing().item_spacing.x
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
    let width = (room - trailing_slots as f32 * search_slot_width(ui)).max(24.0);
    let mut edit = crate::widgets::TextEdit::singleline(value)
        .hint(hint)
        .width(TextWidth::Fixed(width));
    if let Some(id) = stable_id {
        edit = edit.id(id);
    }
    let resp = ui.add(edit);
    if let Some(fid) = focus_id {
        focus_search_on_appear(ui, fid, &resp);
    }
    resp
}

/// Labeled numeric entry (no `.prefix`); configure speed/range/etc via `configure`.
pub(crate) fn drag_field<Num: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    field: super::FieldLabel<'_>,
    value: &mut Num,
    configure: impl Fn(NumEntry<'_, Num>) -> NumEntry<'_, Num>,
) {
    crate::layout::pair_labeled(ui, field.icon, field.label, |ui| {
        ui.add(configure(num_entry(value)).tip(field.help));
    });
}
