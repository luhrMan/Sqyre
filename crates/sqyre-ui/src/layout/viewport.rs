//! Visible layout budget: what a `Ui` can actually paint into, as opposed to
//! the leftover room egui reports toward a window's `max_size`.

use super::dialogs::dialog_constrain_rect;

/// Visible layout budget for a Ui — not leftover room toward a Window `max_size`.
///
/// egui [`Window`]s auto-expand to content `min_size` and do not shrink. Dialogs
/// use [`super::show_floater`], which sets `max_size` to the
/// screen constrain rect. Widgets that treat `available_width()` as a **minimum**
/// (`set_width` / `set_min_width` / `TextEdit::desired_width` / column counts /
/// `ScrollArea::auto_shrink([false, _])` without a max) therefore grow the window
/// every frame until it hits the screen edge.
///
/// Prefer the painted region (`clip_rect` ∩ `max_rect`), then clamp to available
/// and the dialog constrain rect. Prefer `FloaterOpts::fill_body` for Window bodies
/// whose children size themselves from available space.
///
/// Popup surfaces ([`egui::UiKind::Tooltip`]/[`egui::UiKind::Popup`]/
/// [`egui::UiKind::Menu`]) are self-sizing `Area`s: `max_rect` is last frame's
/// own size and `clip_rect` the constrain rect, so clip ∩ max_rect ratchets
/// narrower every frame — wrapped text collapses to one-character rows. Their
/// real bound is the constrain rect the surface positions within.
pub(crate) fn visible_size(ui: &egui::Ui) -> egui::Vec2 {
    let constrain = dialog_constrain_rect(ui.ctx()).size();
    if ui.stack().contained_in(egui::UiKind::Tooltip)
        || ui.stack().contained_in(egui::UiKind::Popup)
        || ui.stack().contained_in(egui::UiKind::Menu)
    {
        return egui::vec2(constrain.x.max(1.0), constrain.y.max(1.0));
    }
    let clip = ui.clip_rect().size();
    let max_rect = ui.max_rect().size();
    let avail = ui.available_size();
    egui::vec2(
        visible_axis(avail.x, clip.x, max_rect.x, constrain.x),
        visible_axis(avail.y, clip.y, max_rect.y, constrain.y),
    )
}

fn visible_axis(avail: f32, clip: f32, max_rect: f32, constrain: f32) -> f32 {
    let cap = constrain.max(1.0);
    // Prefer the current painted region. `available_*` can include leftover room
    // toward Window::max_size and must not drive min_size.
    let current = clip.min(max_rect);
    let v = if current.is_finite() && current > 1.0 {
        current.min(avail).min(cap)
    } else if avail.is_finite() && avail > 1.0 {
        avail.min(cap)
    } else {
        (cap * 0.4).max(1.0)
    };
    v.clamp(1.0, cap)
}

/// [`visible_size`].x
pub(crate) fn visible_width(ui: &egui::Ui) -> f32 {
    visible_size(ui).x
}

/// [`visible_size`].y
pub(crate) fn visible_height(ui: &egui::Ui) -> f32 {
    visible_size(ui).y
}

/// Right-edge width covered by a floating vertical scrollbar.
///
/// [`crate::theme::scroll_style`] reserves no lane
/// (`floating_allocated_width = 0`), so the bar — and its `bar_width`-wide
/// hit rect — overlay the content edge: this returns `bar_width` under the
/// app style. Subtract when sizing columns or anchoring chrome to the
/// visible right edge.
pub(crate) fn floating_scrollbar_overlay_width(ui: &egui::Ui) -> f32 {
    let scroll = &ui.spacing().scroll;
    if scroll.floating {
        (scroll.bar_width - scroll.floating_allocated_width).max(0.0)
    } else {
        0.0
    }
}

/// [`visible_width`] minus [`floating_scrollbar_overlay_width`] (at least 1px).
pub(crate) fn visible_content_width(ui: &egui::Ui) -> f32 {
    (visible_width(ui) - floating_scrollbar_overlay_width(ui)).max(1.0)
}

/// Child Ui laid out in `rect` and clipped to it (within the parent's clip).
///
/// Use instead of `scope_builder` when overflow must neither paint outside
/// `rect` nor grow the parent's min rect.
pub(crate) fn clipped_child(ui: &mut egui::Ui, rect: egui::Rect, layout: egui::Layout) -> egui::Ui {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child
}

/// Shrink this row's `max_width` so its right edge lands on the painted clip.
///
/// `Layout::right_to_left` controls anchored at `max_rect().right()` can land
/// past the clip when a parent clips tighter than the layout bound (scroll
/// viewport edges, nested panes). Call it first, before any content in the
/// row: `set_max_width` also returns the cursor to the row's left edge, so
/// widgets added after content already placed paint over it. For rows that must
/// also clear a floating scrollbar's overlay, see
/// [`floating_scrollbar_overlay_width`].
pub(crate) fn clamp_row_right_to_clip(ui: &mut egui::Ui) {
    // Clip is the paint bound, max_rect the layout bound — take the tighter of
    // the two. In bare test contexts the clip can be wider, where
    // `set_max_width` to the clip would expand the row past its pane.
    let right = ui.max_rect().right().min(ui.clip_rect().right());
    ui.set_max_width((right - ui.cursor().min.x).max(1.0));
}
