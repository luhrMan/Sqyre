//! Shared app dialog chrome and dismiss-only rows.

use crate::widgets::right_button_row;
use egui;

/// Keep floating dialogs at least this fraction of the viewport away from each edge.
pub(crate) const DIALOG_EDGE_MARGIN_FRAC: f32 = 0.025;

/// Minimum content-rect size delta (points) before treating the OS window as resized.
const VIEWPORT_SIZE_EPSILON: f32 = 1.0;

/// Fixed Modal body width on wide windows; narrower windows use the dialog bounds.
const MODAL_BODY_MAX_WIDTH: f32 = 440.0;

/// Bounds available to a fixed Modal body, including its frame margin for
/// callers that divide the remaining height between scrolling content and a footer.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ModalPopupLayout {
    pub bounds: egui::Rect,
    pub margin: egui::Vec2,
}

/// Centered, width-capped [`egui::Modal`] with the shared popup frame.
///
/// This is the fixed-Modal counterpart to [`fit_dialog_popup`]'s `egui::Window`
/// chrome. Dismissal stays with the caller: the Modal response is deliberately
/// not interpreted as a close request.
pub(crate) fn show_modal_popup(
    ctx: &egui::Context,
    id: egui::Id,
    add_contents: impl FnOnce(&mut egui::Ui, ModalPopupLayout),
) {
    let bounds = dialog_constrain_rect(ctx);
    let frame = crate::theme::popup_frame_ctx(ctx);
    let margin = frame.total_margin().sum();
    let body_w = (bounds.width() - margin.x).clamp(0.0, MODAL_BODY_MAX_WIDTH);
    let area = egui::Modal::default_area(id)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(bounds.center())
        .constrain_to(bounds);
    egui::Modal::new(id)
        .area(area)
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(body_w);
            add_contents(ui, ModalPopupLayout { bounds, margin });
        });
}

/// Compact floater floor (defaults editor, tip-adjacent popups).
/// Shared max height for autocomplete / tag-suggest popups (YAML + tags).
pub(crate) const SUGGEST_POPUP_MAX_H: f32 = 180.0;

pub(crate) const FLOATER_MIN_COMPACT: [f32; 2] = [220.0, 120.0];
/// Small modal floor (overlay icon picker).
pub(crate) const FLOATER_MIN_MODAL: [f32; 2] = [320.0, 280.0];
/// Medium panel floor (Variables).
/// Large editor / settings floor (Data Editor left+right, Settings width).
// `FLOATER_MIN_EDITOR` removed; only used by auto-compact spacing (removed).
/// Searchable picker floor (items / coords / macros / windows).
pub(crate) const FLOATER_MIN_PICKER: [f32; 2] = [400.0, 280.0];
/// Command palette floor.
pub(crate) const FLOATER_MIN_PALETTE: [f32; 2] = [400.0, 200.0];
/// Old/new [`egui::Context::content_rect`] for one frame after an OS window resize.
///
/// Floating dialogs apply this via [`fit_dialog_popup`] so
/// their size and position keep the same fraction of the viewport.
#[derive(Debug, Clone, Copy)]
pub struct ViewportScaleEvent {
    pub(crate) old_content: egui::Rect,
    pub(crate) new_content: egui::Rect,
}

/// Main-viewport size tracker + one-frame scale event for floating dialogs.
#[derive(Debug, Default, Clone)]
pub struct ViewportScaleState {
    pub(crate) last_content: Option<egui::Rect>,
    pub pending: Option<ViewportScaleEvent>,
}

impl ViewportScaleState {
    /// Update from the current content rect; sets [`Self::pending`] for one frame on resize.
    pub fn sync(&mut self, ctx: &egui::Context) {
        sync_viewport_window_scale(ctx, &mut self.last_content, &mut self.pending);
    }

    pub fn pending_ref(&self) -> Option<&ViewportScaleEvent> {
        self.pending.as_ref()
    }
}

fn viewport_size_changed(a: egui::Rect, b: egui::Rect) -> bool {
    (a.width() - b.width()).abs() > VIEWPORT_SIZE_EPSILON
        || (a.height() - b.height()).abs() > VIEWPORT_SIZE_EPSILON
}

/// Track OS window size; set [`ViewportScaleEvent`] for one frame when it changes.
///
/// Steady-state (size unchanged): clear any stale pending event and return.
///
/// While the primary button is held (client-side `BeginResize` after OS title
/// bar is off), suppress mid-drag scale events and keep the pre-resize origin
/// so open floaters are not relayout'd on every configure. The coalesced event
/// fires on the first size delta after release. WM-driven size changes without
/// a held click (tiling, maximize, harness zoom) still emit immediately.
pub(crate) fn sync_viewport_window_scale(
    ctx: &egui::Context,
    last_content: &mut Option<egui::Rect>,
    pending: &mut Option<ViewportScaleEvent>,
) {
    let content = ctx.content_rect();
    let Some(applied) = *last_content else {
        *last_content = Some(content);
        *pending = None;
        return;
    };

    if !viewport_size_changed(content, applied) {
        *pending = None;
        return;
    }

    if applied.width() <= 1.0 || applied.height() <= 1.0 {
        *last_content = Some(content);
        *pending = None;
        return;
    }

    // BeginResize keeps primary_down true for the whole gesture; CSD/WM
    // resizes that never pressed inside the egui surface are unaffected.
    if ctx.input(|i| i.pointer.primary_down()) {
        *pending = None;
        return;
    }

    *pending = Some(ViewportScaleEvent {
        old_content: applied,
        new_content: content,
    });
    *last_content = Some(content);
}

fn scale_rect_with_viewport(rect: egui::Rect, event: &ViewportScaleEvent) -> egui::Rect {
    let old = event.old_content;
    let new = event.new_content;
    let sx = new.width() / old.width();
    let sy = new.height() / old.height();
    let min = egui::pos2(
        new.min.x + (rect.min.x - old.min.x) * sx,
        new.min.y + (rect.min.y - old.min.y) * sy,
    );
    let size = egui::vec2(rect.width() * sx, rect.height() * sy).max(egui::vec2(1.0, 1.0));
    egui::Rect::from_min_size(min, size)
}

/// One-frame clamp of Window min/max to the scaled outer rect so egui's private
/// Resize `desired_size` picks up the new size; position via `current_pos`.
fn apply_pending_viewport_scale<'a>(
    window: egui::Window<'a>,
    ctx: &egui::Context,
    id: egui::Id,
    pending: &ViewportScaleEvent,
) -> egui::Window<'a> {
    let Some(rect) = ctx.memory(|m| m.area_rect(id)) else {
        return window;
    };
    let scaled = scale_rect_with_viewport(rect, pending);
    let constrain = dialog_constrain_rect(ctx);
    let scaled = scaled.intersect(constrain);
    if scaled.width() < 1.0 || scaled.height() < 1.0 {
        return window;
    }
    let size = scaled.size();
    // min == max clamps Resize::desired_size this frame; next frame normal bounds restore.
    window.current_pos(scaled.min).min_size(size).max_size(size)
}

/// [`egui::Context::content_rect`] inset by [`DIALOG_EDGE_MARGIN_FRAC`] on each side.
pub(crate) fn dialog_constrain_rect(ctx: &egui::Context) -> egui::Rect {
    let rect = ctx.content_rect();
    rect.shrink2(egui::vec2(
        rect.width() * DIALOG_EDGE_MARGIN_FRAC,
        rect.height() * DIALOG_EDGE_MARGIN_FRAC,
    ))
}

fn apply_dialog_bounds<'a>(window: egui::Window<'a>, ctx: &egui::Context) -> egui::Window<'a> {
    let rect = dialog_constrain_rect(ctx);
    window.constrain_to(rect).max_size(rect.size())
}

fn fit_dialog_common<'a>(
    window: egui::Window<'a>,
    ctx: &egui::Context,
    id: egui::Id,
    pending_scale: Option<&ViewportScaleEvent>,
) -> egui::Window<'a> {
    let window = window.id(id);
    let window = apply_dialog_bounds(window, ctx);
    // Title chrome SSOT lives next to `popup_frame` / `compact_title_frame`.
    let window = window.title_frame(crate::theme::compact_title_frame(
        ctx.global_style().as_ref(),
    ));
    match pending_scale {
        Some(pending) => apply_pending_viewport_scale(window, ctx, id, pending),
        None => window,
    }
}

/// Visible layout budget for a Ui — not leftover room toward a Window `max_size`.
///
/// egui [`Window`]s auto-expand to content `min_size` and do not shrink. Dialogs
/// use [`fit_dialog_popup`], which sets `max_size` to the
/// screen constrain rect. Widgets that treat `available_width()` as a **minimum**
/// (`set_width` / `set_min_width` / `TextEdit::desired_width` / column counts /
/// `ScrollArea::auto_shrink([false, _])` without a max) therefore grow the window
/// every frame until it hits the screen edge.
///
/// Prefer the painted region (`clip_rect` ∩ `max_rect`), then clamp to available
/// and the dialog constrain rect. Prefer [`fill_resize_body`] for Window bodies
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

/// Shrink this row's `max_width` so its right edge lands on the painted clip.
///
/// `Layout::right_to_left` controls anchored at `max_rect().right()` can land
/// past the clip when a parent clips tighter than the layout bound (scroll
/// viewport edges, nested panes). `set_max_width` anchors at the cursor, so
/// the bound is `clip.right - cursor.left` — call after any left-side
/// content, immediately before the right-aligned widgets. For rows that must
/// also clear a floating scrollbar's overlay, see
/// [`floating_scrollbar_overlay_width`].
pub(crate) fn clamp_row_right_to_clip(ui: &mut egui::Ui) {
    // Clip is the paint bound, max_rect the layout bound — take the tighter of
    // the two. In bare test contexts the clip can be wider, where
    // `set_max_width` to the clip would expand the row past its pane.
    let right = ui.max_rect().right().min(ui.clip_rect().right());
    ui.set_max_width((right - ui.cursor().min.x).max(1.0));
}

/// Fill a resizable [`egui::Window`] body without ratcheting its Resize state.
///
/// Allocates exactly the Resize target — `available_size` is already bounded
/// by the window's `inner_rect` (`desired_size`), clamped to the dialog
/// region — and runs `add_body` in a [`Ui::new_child`] so child `min_size`
/// cannot advance the parent (unlike [`Ui::scope_builder`], which would push
/// edges off-screen).
///
/// Do not bound the body by `clip_rect`: the painted window lags a frame
/// behind `desired_size` while a dialog settles open, so a clip-bounded body
/// reports a shrinking `min_size` and the window stair-steps toward its final
/// size a few points per frame.
///
/// Use with [`fit_dialog_popup`]: an outer Window scroll would make
/// `available_size` track `max_size` and defeat this.
pub(crate) fn fill_resize_body(
    ui: &mut egui::Ui,
    add_body: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let cap = dialog_constrain_rect(ui.ctx()).size();
    let avail = ui.available_size();
    let size = egui::vec2(avail.x.min(cap.x).max(1.0), avail.y.min(cap.y).max(1.0));
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::hover());
    let mut body = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    body.set_clip_rect(rect.intersect(ui.clip_rect()));
    body.set_max_size(rect.size());
    add_body(&mut body);
    resp
}

/// Keep a floating dialog inside [`dialog_constrain_rect`] with **no** outer
/// scroll — for compact auto-sized confirms / record modals, and for panes that
/// allocate their own body/footer and inner [`ScrollArea`]s.
///
/// Pair with [`fill_resize_body`] when the window is resizable and owns an
/// inner scroll (Add Action, defaults edit, Variables, Settings, Data Editor,
/// pickers, action logs, recorded-actions review). An outer Window scroll
/// nests badly with those and defeats resize fill.
pub(crate) fn fit_dialog_popup<'a>(
    window: egui::Window<'a>,
    ctx: &egui::Context,
    id: egui::Id,
    pending_scale: Option<&ViewportScaleEvent>,
) -> egui::Window<'a> {
    fit_dialog_common(window, ctx, id, pending_scale)
}

/// Shared options for [`show_floater`] — Window + fit + optional fill/Esc.
pub(crate) struct FloaterOpts<'a> {
    pub title: egui::WidgetText,
    pub id: egui::Id,
    pub open: &'a mut bool,
    pub(crate) min_size: [f32; 2],
    pub(crate) default_size: [f32; 2],
    pub pending_scale: Option<&'a ViewportScaleEvent>,
    pub(crate) collapsible: bool,
    pub resizable: bool,
    /// Wrap `add_contents` in [`fill_resize_body`] (resizable panel bodies).
    pub(crate) fill_body: bool,
    pub(crate) title_bar: bool,
    pub order: Option<egui::Order>,
    pub anchor: Option<(egui::Align2, egui::Vec2)>,
    pub(crate) default_pos: Option<egui::Pos2>,
    /// When true, [`consume_escape`] after the body clears `*open`.
    pub(crate) escape_closes: bool,
}

impl<'a> FloaterOpts<'a> {
    /// Resizable panel defaults: fill body, collapsible title bar, no Esc wire-up.
    pub fn panel(
        title: impl Into<egui::WidgetText>,
        id: egui::Id,
        open: &'a mut bool,
        min_size: [f32; 2],
        default_size: [f32; 2],
        pending_scale: Option<&'a ViewportScaleEvent>,
    ) -> Self {
        Self {
            title: title.into(),
            id,
            open,
            min_size,
            default_size,
            pending_scale,
            collapsible: true,
            resizable: true,
            fill_body: true,
            title_bar: true,
            order: None,
            anchor: None,
            default_pos: None,
            escape_closes: false,
        }
    }

    pub(crate) fn collapsible(mut self, collapsible: bool) -> Self {
        self.collapsible = collapsible;
        self
    }

    pub fn order(mut self, order: egui::Order) -> Self {
        self.order = Some(order);
        self
    }

    pub(crate) fn default_pos(mut self, pos: egui::Pos2) -> Self {
        self.default_pos = Some(pos);
        self
    }
}

/// Constrained floating window: `fit_dialog_popup` + optional [`fill_resize_body`] / Esc.
///
/// Prefer this over hand-rolling `Window::new` + fit + fill for panel floaters.
/// Leave specialized chrome (command palette, chord record, tip shells) on the
/// lower-level helpers.
pub(crate) fn show_floater(
    ctx: &egui::Context,
    opts: FloaterOpts<'_>,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let FloaterOpts {
        title,
        id,
        open,
        min_size,
        default_size,
        pending_scale,
        collapsible,
        resizable,
        fill_body,
        title_bar,
        order,
        anchor,
        default_pos,
        escape_closes,
    } = opts;

    let mut open_flag = *open;
    let mut window = egui::Window::new(title)
        .open(&mut open_flag)
        .collapsible(collapsible)
        .resizable(resizable)
        .default_size(default_size)
        .min_size(min_size)
        .title_bar(title_bar);
    if let Some(order) = order {
        window = window.order(order);
    }
    if let Some((align, offset)) = anchor {
        window = window.anchor(align, offset);
    }
    if let Some(pos) = default_pos {
        window = window.default_pos(pos);
    }

    let mut escaped = false;
    fit_dialog_popup(window, ctx, id, pending_scale).show(ctx, |ui| {
        if fill_body {
            fill_resize_body(ui, add_contents);
        } else {
            add_contents(ui);
        }
        if escape_closes {
            escaped = consume_escape(ui);
        }
    });
    *open = open_flag && !escaped;
}

/// Consume Esc only when `ui` is in the top window / popup (or a tooltip), so one
/// press closes one surface instead of whichever window painted first.
use crate::widgets::consume_escape;

/// Cancel-only footer for record / dismiss-only dialogs **without** a title-bar
/// close control (borderless / viewport chrome). Titled `fit_dialog_popup`
/// windows use the title-bar ✕ plus Esc instead — do not paint a Cancel twin.
///
/// Right-aligned like [`confirm_cancel_row`] (Cancel at the right edge). When
/// `esc_dismisses`, Esc is consumed as Cancel (same path as confirms). Pass
/// `false` when Escape is a recordable key (single-key record modal).
pub(crate) fn dismiss_row(ui: &mut egui::Ui, esc_dismisses: bool) -> bool {
    let mut cancel = false;
    right_button_row(ui, |ui| {
        if crate::widgets::cancel_icon_button(ui, "Cancel").clicked() {
            cancel = true;
        }
    });
    if !cancel && esc_dismisses && consume_escape(ui) {
        cancel = true;
    }
    cancel
}

/// Centered, non-resizable popup chrome shared by delete/overwrite confirm prompts.
///
/// Runs `body` inside the window and returns `false` once the user has closed
/// it via the titlebar close control (callers should clear their pending-confirm
/// state in that case, same as an explicit Cancel).
pub(crate) fn confirm_window(
    ctx: &egui::Context,
    title: &str,
    pending_scale: Option<&ViewportScaleEvent>,
    body: impl FnOnce(&mut egui::Ui),
) -> bool {
    let mut open = true;
    let id = egui::Id::new(("sqyre_confirm", title));
    fit_dialog_popup(
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .order(egui::Order::Foreground)
            .open(&mut open),
        ctx,
        id,
        pending_scale,
    )
    .show(ctx, body);
    open
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, RawInput};

    #[test]
    fn consume_escape_only_in_top_window() {
        fn frame(ctx: &egui::Context, input: RawInput) -> (bool, bool) {
            let mut hits = (false, false);
            ctx.run_ui(input, |ui| {
                let ctx = ui.ctx().clone();
                egui::Window::new("lower").show(&ctx, |ui| {
                    let _ = ui.button("a");
                    hits.0 = consume_escape(ui);
                });
                egui::Window::new("upper").show(&ctx, |ui| {
                    let _ = ui.button("b");
                    hits.1 = consume_escape(ui);
                });
            })
            .drop_without_applying_deltas();
            hits
        }

        let ctx = egui::Context::default();
        // First frames are egui's invisible sizing pass.
        for _ in 0..3 {
            assert_eq!(frame(&ctx, RawInput::default()), (false, false));
        }
        let mut esc = RawInput::default();
        esc.events.push(Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        assert_eq!(frame(&ctx, esc), (false, true));
    }

    #[test]
    fn floater_min_sizes_are_ordered() {
        assert_eq!(FLOATER_MIN_COMPACT, [220.0, 120.0]);
        assert_eq!(FLOATER_MIN_MODAL, [320.0, 280.0]);
        assert_eq!(FLOATER_MIN_PICKER, [400.0, 280.0]);
        assert_eq!(FLOATER_MIN_PALETTE, [400.0, 200.0]);
    }

    fn screen(w: f32, h: f32) -> RawInput {
        RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(w, h),
            )),
            ..Default::default()
        }
    }

    fn screen_with_primary_down(w: f32, h: f32) -> RawInput {
        let mut input = screen(w, h);
        input.events.push(Event::PointerButton {
            pos: egui::pos2(w * 0.5, h * 0.5),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        input
    }

    /// Client-side BeginResize (primary held) must not emit a scale event every
    /// configure — only once after release, from the pre-drag origin.
    #[test]
    fn viewport_scale_coalesces_while_primary_held() {
        let ctx = egui::Context::default();
        let mut last = None;
        let mut pending = None;

        ctx.run_ui(screen(800.0, 600.0), |ui| {
            sync_viewport_window_scale(ui.ctx(), &mut last, &mut pending);
        })
        .drop_without_applying_deltas();
        assert!(pending.is_none(), "first frame only seeds origin");
        let origin = last.expect("origin seeded");

        for (w, h) in [(780.0, 590.0), (760.0, 580.0), (740.0, 570.0)] {
            ctx.run_ui(screen_with_primary_down(w, h), |ui| {
                assert!(
                    ui.input(|i| i.pointer.primary_down()),
                    "test setup must hold primary"
                );
                sync_viewport_window_scale(ui.ctx(), &mut last, &mut pending);
            })
            .drop_without_applying_deltas();
            assert!(
                pending.is_none(),
                "mid-drag frame must not scale floaters ({w}x{h})"
            );
            assert_eq!(last, Some(origin), "applied origin stays put mid-drag");
        }

        let mut release = screen(740.0, 570.0);
        release.events.push(Event::PointerButton {
            pos: egui::pos2(370.0, 285.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        });
        ctx.run_ui(release, |ui| {
            assert!(
                !ui.input(|i| i.pointer.primary_down()),
                "release frame must clear primary_down"
            );
            sync_viewport_window_scale(ui.ctx(), &mut last, &mut pending);
        })
        .drop_without_applying_deltas();
        let event = pending.expect("release emits one scale event");
        assert_eq!(event.old_content, origin);
        assert!(
            (event.new_content.width() - 740.0).abs() < 0.5
                && (event.new_content.height() - 570.0).abs() < 0.5,
            "new_content should be the post-drag size, got {:?}",
            event.new_content
        );
        assert_eq!(last.map(|r| (r.width(), r.height())), Some((740.0, 570.0)));
    }

    /// Size changes without a held click (tiling / harness zoom) still emit
    /// immediately so dialogs track the viewport without an extra settle frame.
    #[test]
    fn viewport_scale_emits_immediately_without_pointer() {
        let ctx = egui::Context::default();
        let mut last = None;
        let mut pending = None;

        ctx.run_ui(screen(800.0, 600.0), |ui| {
            sync_viewport_window_scale(ui.ctx(), &mut last, &mut pending);
        })
        .drop_without_applying_deltas();

        ctx.run_ui(screen(640.0, 480.0), |ui| {
            sync_viewport_window_scale(ui.ctx(), &mut last, &mut pending);
        })
        .drop_without_applying_deltas();
        let event = pending.expect("pointer-up size change emits immediately");
        assert!(
            (event.old_content.width() - 800.0).abs() < 0.5
                && (event.new_content.width() - 640.0).abs() < 0.5
        );
    }

    /// Adversarial child (`set_min_width(available)`) must not ratchet a
    /// `fill_resize_body` window toward the constrain rect across frames.
    #[test]
    fn fill_resize_body_stops_available_as_min_from_growing_window() {
        let ctx = egui::Context::default();
        let id = egui::Id::new("fill_resize_growth");
        let mut widths = Vec::new();
        for frame in 0..8 {
            let input = RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 700.0),
                )),
                time: Some(frame as f64 * 0.05),
                predicted_dt: 0.05,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                let ctx = ui.ctx().clone();
                fit_dialog_popup(
                    egui::Window::new("dlg")
                        .resizable(true)
                        .default_size([420.0, 320.0]),
                    &ctx,
                    id,
                    None,
                )
                .show(&ctx, |ui| {
                    fill_resize_body(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label("body");
                    });
                });
            })
            .drop_without_applying_deltas();
            let w = ctx.memory(|m| m.area_rect(id).map(|r| r.width()).unwrap_or(f32::NAN));
            widths.push(w);
        }
        let first = widths[2]; // skip egui sizing frames
        let last = *widths.last().unwrap();
        assert!(
            first.is_finite() && last.is_finite(),
            "window area missing: {widths:?}"
        );
        let constrain_w = dialog_constrain_rect(&ctx).width();
        assert!(
            last < constrain_w * 0.85,
            "window grew toward constrain ({last} vs {constrain_w}); frames={widths:?}"
        );
        assert!(
            (last - first).abs() < 40.0,
            "window width ratcheted across frames ({first} → {last}); frames={widths:?}"
        );
    }
}
