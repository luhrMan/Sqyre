//! Floating dialog chrome: modal popups, fitted windows, floaters, confirm
//! windows, and their viewport-resize scaling.

use crate::widgets::consume_escape;
use crate::widgets::{ConfirmCancel, ConfirmChoice, ConfirmKind};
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
pub(crate) struct PromptLayout {
    pub bounds: egui::Rect,
    pub margin: egui::Vec2,
}

/// The one blocking prompt: a centered, width-capped popup with no title bar
/// or close control that blocks the rest of the window ([`FloaterOpts::modal`])
/// while it shows. Confirms, key / hotkey record, the permissions intro and
/// the run gate all use it; the body ends in its own Confirm / Cancel row.
///
/// Dismissal stays with the caller: nothing here closes the prompt.
pub(crate) fn show_prompt(
    ctx: &egui::Context,
    id: egui::Id,
    add_contents: impl FnOnce(&mut egui::Ui, PromptLayout),
) {
    let bounds = dialog_constrain_rect(ctx);
    let margin = crate::theme::popup_frame_ctx(ctx).total_margin().sum();
    let body_w = (bounds.width() - margin.x).clamp(0.0, MODAL_BODY_MAX_WIDTH);
    show_floater(
        ctx,
        FloaterOpts {
            modal: true,
            ..FloaterOpts::fixed("", id).popup(ctx)
        }
        .order(egui::Order::Foreground),
        |ui| {
            ui.set_width(body_w);
            add_contents(ui, PromptLayout { bounds, margin });
        },
    );
}

/// Id of the [`show_prompt`] named `key` ("Delete", "Import backup?", …).
pub(crate) fn prompt_id(key: &str) -> egui::Id {
    egui::Id::new(("sqyre_prompt", key))
}

/// The answers a confirm offers beside Cancel.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Answers {
    /// One yes / no question: ✓ is this verb, and Enter confirms. Its
    /// answer is `Choice(0)`.
    Verb(&'static str),
    /// Labeled choices; Enter picks the one at the index, if any.
    Choices(&'static [(&'static str, ConfirmKind)], Option<usize>),
}

/// The most references a prompt lists before saying how many more.
const MAX_LISTED_REFS: usize = 12;

/// The references a change will rewrite or clear, one line each ("holder —
/// field"), past [`MAX_LISTED_REFS`] ending in how many more there are.
pub(crate) fn paint_ref_lines(ui: &mut egui::Ui, refs: &[String]) {
    if refs.is_empty() {
        return;
    }
    ui.label("It also changes:");
    for line in refs.iter().take(MAX_LISTED_REFS) {
        ui.label(format!("• {line}"));
    }
    if refs.len() > MAX_LISTED_REFS {
        ui.weak(format!("…and {} more", refs.len() - MAX_LISTED_REFS));
    }
}

/// A question waiting for an answer about `T` (what to delete, which
/// folder to move to, …): open it with the subject, [`Self::show`] it each
/// frame, and act on the subject it hands back with the answer.
#[derive(Debug, Clone)]
pub(crate) struct ConfirmState<T> {
    subject: Option<T>,
}

impl<T> Default for ConfirmState<T> {
    fn default() -> Self {
        Self { subject: None }
    }
}

impl<T> ConfirmState<T> {
    pub(crate) fn open(&mut self, subject: T) {
        self.subject = Some(subject);
    }

    /// Drop the question unanswered (its page closed).
    pub(crate) fn close(&mut self) {
        self.subject = None;
    }

    pub(crate) fn is_open(&self) -> bool {
        self.subject.is_some()
    }

    pub(crate) fn subject(&self) -> Option<&T> {
        self.subject.as_ref()
    }

    pub(crate) fn subject_mut(&mut self) -> Option<&mut T> {
        self.subject.as_mut()
    }

    /// Show the prompt for the waiting subject: `question` names its prompt
    /// and answers, `body` paints the question. Once answered (Esc is
    /// Cancel) the prompt closes and the subject comes back with the answer.
    pub(crate) fn show(
        &mut self,
        ctx: &egui::Context,
        question: impl FnOnce(&T) -> (&'static str, Answers),
        body: impl FnOnce(&mut egui::Ui, &T),
    ) -> Option<(T, ConfirmChoice)> {
        let subject = self.subject.as_ref()?;
        let (key, answers) = question(subject);
        let mut answer = ConfirmChoice::None;
        show_prompt(ctx, prompt_id(key), |ui, _| {
            body(ui, subject);
            answer = match answers {
                Answers::Verb(verb) => match crate::widgets::confirm_cancel_row(ui, verb, true) {
                    ConfirmCancel::Confirm => ConfirmChoice::Choice(0),
                    ConfirmCancel::Cancel => ConfirmChoice::Cancel,
                    ConfirmCancel::None => ConfirmChoice::None,
                },
                Answers::Choices(choices, enter) => {
                    crate::widgets::confirm_choice_row(ui, choices, enter)
                }
            };
        });
        if answer == ConfirmChoice::None {
            return None;
        }
        self.subject.take().map(|s| (s, answer))
    }
}

/// Compact floater floor (defaults editor, tip-adjacent popups).
pub(crate) const FLOATER_MIN_COMPACT: [f32; 2] = [220.0, 120.0];
/// Small modal floor (overlay icon picker).
pub(crate) const FLOATER_MIN_MODAL: [f32; 2] = [320.0, 280.0];
/// Searchable picker floor (items / coords / macros / windows).
pub(crate) const FLOATER_MIN_PICKER: [f32; 2] = [400.0, 280.0];
/// Command palette floor.
pub(crate) const FLOATER_MIN_PALETTE: [f32; 2] = [400.0, 200.0];
/// Old/new [`egui::Context::content_rect`] for one frame after an OS window resize.
///
/// Floating dialogs apply this via [`show_floater`] so
/// their size and position keep the same fraction of the viewport.
#[derive(Debug, Clone, Copy)]
struct ViewportScaleEvent {
    pub(crate) old_content: egui::Rect,
    pub(crate) new_content: egui::Rect,
}

/// Main-viewport size tracker + one-frame scale event, kept in context temp data.
#[derive(Debug, Default, Clone)]
struct ViewportScaleState {
    last_content: Option<egui::Rect>,
    pending: Option<ViewportScaleEvent>,
}

fn viewport_scale_id() -> egui::Id {
    egui::Id::new("sqyre_viewport_scale")
}

/// Track the OS window size for floating dialogs. Call once per frame before
/// any dialog shows; on a resize, [`show_floater`] rescales open dialogs
/// for that one frame.
pub fn sync_viewport_scale(ctx: &egui::Context) {
    let mut state: ViewportScaleState =
        ctx.data(|d| d.get_temp(viewport_scale_id()).unwrap_or_default());
    sync_viewport_window_scale(ctx, &mut state.last_content, &mut state.pending);
    ctx.data_mut(|d| d.insert_temp(viewport_scale_id(), state));
}

/// This frame's viewport resize, if [`sync_viewport_scale`] saw one.
fn pending_viewport_scale(ctx: &egui::Context) -> Option<ViewportScaleEvent> {
    ctx.data(|d| d.get_temp::<ViewportScaleState>(viewport_scale_id()))
        .and_then(|s| s.pending)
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
fn sync_viewport_window_scale(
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

/// Keep a floating dialog inside [`dialog_constrain_rect`] with **no** outer
/// scroll; on a viewport-resize frame, rescale it with the viewport.
fn fit_dialog<'a>(window: egui::Window<'a>, ctx: &egui::Context, id: egui::Id) -> egui::Window<'a> {
    let window = window.id(id);
    let window = apply_dialog_bounds(window, ctx);
    // Title chrome SSOT lives next to `popup_frame` / `compact_title_frame`.
    let window = window.title_frame(crate::theme::compact_title_frame(
        ctx.global_style().as_ref(),
    ));
    match pending_viewport_scale(ctx) {
        Some(pending) => apply_pending_viewport_scale(window, ctx, id, &pending),
        None => window,
    }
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
/// [`show_floater`] runs this for [`FloaterOpts::fill_body`]: an outer Window scroll would make
/// `available_size` track `max_size` and defeat this.
fn fill_resize_body(ui: &mut egui::Ui, add_body: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let cap = dialog_constrain_rect(ui.ctx()).size();
    let avail = ui.available_size();
    let size = egui::vec2(avail.x.min(cap.x).max(1.0), avail.y.min(cap.y).max(1.0));
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::hover());
    let mut body = super::clipped_child(ui, rect, egui::Layout::top_down(egui::Align::Min));
    body.set_max_size(rect.size());
    add_body(&mut body);
    resp
}

/// Shared options for [`show_floater`] — Window + fit + optional fill/Esc.
pub(crate) struct FloaterOpts<'a> {
    pub title: egui::WidgetText,
    pub id: egui::Id,
    /// Shows the title-bar close and receives it; `None` has no close control.
    pub open: Option<&'a mut bool>,
    /// `None` auto-sizes to the body (confirm prompts).
    pub(crate) min_size: Option<[f32; 2]>,
    pub(crate) default_size: Option<[f32; 2]>,
    pub(crate) collapsible: bool,
    pub resizable: bool,
    /// Wrap `add_contents` in [`fill_resize_body`] (resizable panel bodies) —
    /// for panes that own their inner [`egui::ScrollArea`]s. An outer Window
    /// scroll nests badly with those and defeats resize fill.
    pub(crate) fill_body: bool,
    pub(crate) title_bar: bool,
    /// Window frame; `None` keeps the theme's window frame.
    pub(crate) frame: Option<egui::Frame>,
    /// Fixed width (min = max); `None` sizes from content / `default_size`.
    pub(crate) width: Option<f32>,
    pub order: Option<egui::Order>,
    pub anchor: Option<(egui::Align2, egui::Vec2)>,
    pub(crate) default_pos: Option<egui::Pos2>,
    /// Cap below the dialog bounds so a layout bug cannot fill the monitor.
    /// Not applied on a viewport-resize frame, where [`show_floater`]
    /// pins the size.
    pub(crate) max_size: Option<egui::Vec2>,
    /// When true, [`consume_escape`] after the body clears `*open`.
    pub(crate) escape_closes: bool,
    /// Dim everything under the window and take its clicks and keyboard
    /// focus until the window goes away ([`show_prompt`]).
    pub(crate) modal: bool,
}

impl<'a> FloaterOpts<'a> {
    /// Resizable panel defaults: fill body, collapsible title bar, no Esc wire-up.
    pub fn panel(
        title: impl Into<egui::WidgetText>,
        id: egui::Id,
        open: &'a mut bool,
        min_size: [f32; 2],
        default_size: [f32; 2],
    ) -> Self {
        Self {
            title: title.into(),
            id,
            open: Some(open),
            min_size: Some(min_size),
            default_size: Some(default_size),
            collapsible: true,
            resizable: true,
            fill_body: true,
            title_bar: true,
            frame: None,
            width: None,
            order: None,
            anchor: None,
            default_pos: None,
            max_size: None,
            escape_closes: false,
            modal: false,
        }
    }

    /// Centered, auto-sized, non-resizable dialog with no close control —
    /// the caller decides when it goes away (record modals).
    pub(crate) fn fixed(title: impl Into<egui::WidgetText>, id: egui::Id) -> Self {
        Self {
            title: title.into(),
            id,
            open: None,
            min_size: None,
            default_size: None,
            collapsible: false,
            resizable: false,
            fill_body: false,
            title_bar: true,
            frame: None,
            width: None,
            order: None,
            anchor: Some((egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)),
            default_pos: None,
            max_size: None,
            escape_closes: false,
            modal: false,
        }
    }

    /// Popup-style floater: no title bar, popup frame.
    pub(crate) fn popup(self, ctx: &egui::Context) -> Self {
        let mut opts = self.title_bar(false);
        opts.frame = Some(crate::theme::popup_frame_ctx(ctx));
        opts
    }

    pub(crate) fn title_bar(mut self, title_bar: bool) -> Self {
        self.title_bar = title_bar;
        self
    }

    pub(crate) fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    pub(crate) fn fill_body(mut self, fill_body: bool) -> Self {
        self.fill_body = fill_body;
        self
    }

    pub(crate) fn min_size(mut self, size: [f32; 2]) -> Self {
        self.min_size = Some(size);
        self
    }

    pub(crate) fn default_size(mut self, size: [f32; 2]) -> Self {
        self.default_size = Some(size);
        self
    }

    pub(crate) fn anchor(mut self, align: egui::Align2, offset: egui::Vec2) -> Self {
        self.anchor = Some((align, offset));
        self
    }

    pub(crate) fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub(crate) fn collapsible(mut self, collapsible: bool) -> Self {
        self.collapsible = collapsible;
        self
    }

    pub fn order(mut self, order: egui::Order) -> Self {
        self.order = Some(order);
        self
    }

    /// First-open position; replaces any anchor (an anchored window cannot be
    /// placed or moved).
    pub(crate) fn default_pos(mut self, pos: egui::Pos2) -> Self {
        self.default_pos = Some(pos);
        self.anchor = None;
        self
    }

    pub(crate) fn max_size(mut self, size: egui::Vec2) -> Self {
        self.max_size = Some(size);
        self
    }

    pub(crate) fn escape_closes(mut self, closes: bool) -> Self {
        self.escape_closes = closes;
        self
    }
}

/// The one floating-window entry point: a Window kept inside
/// [`dialog_constrain_rect`] (rescaled on viewport resize), plus optional
/// [`fill_resize_body`] / Esc. Raw `egui::Window::new` is disallowed
/// elsewhere (`clippy.toml`).
#[expect(
    clippy::disallowed_methods,
    reason = "show_floater is the floating-window primitive"
)]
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
        collapsible,
        resizable,
        fill_body,
        title_bar,
        frame,
        width,
        order,
        anchor,
        default_pos,
        max_size,
        escape_closes,
        modal,
    } = opts;

    let mut open_flag = open.as_deref().copied().unwrap_or(true);
    let mut window = egui::Window::new(title)
        .collapsible(collapsible)
        .resizable(resizable)
        .title_bar(title_bar);
    if open.is_some() {
        window = window.open(&mut open_flag);
    }
    if let Some(frame) = frame {
        window = window.frame(frame);
    }

    if let Some(size) = default_size {
        window = window.default_size(size);
    }
    if let Some(size) = min_size {
        window = window.min_size(size);
    }
    if let Some(order) = order {
        window = window.order(order);
    }
    if let Some((align, offset)) = anchor {
        window = window.anchor(align, offset);
    }
    if let Some(pos) = default_pos {
        window = window.default_pos(pos);
    }

    let mut window = fit_dialog(window, ctx, id);
    if let Some(w) = width {
        window = window.min_width(w).max_width(w);
    }
    if let (Some(max), None) = (max_size, pending_viewport_scale(ctx)) {
        window = window.max_size(max);
    }
    if modal {
        modal_backdrop(ctx, id);
    }
    let mut escaped = false;
    let shown = window.show(ctx, |ui| {
        if fill_body {
            fill_resize_body(ui, add_contents);
        } else {
            add_contents(ui);
        }
        if escape_closes {
            escaped = consume_escape(ui);
        }
    });
    if let (true, Some(shown)) = (modal, shown) {
        let layer = shown.response.layer_id;
        ctx.move_to_top(layer);
        ctx.memory_mut(|m| m.set_modal_layer(layer));
    }
    if let Some(open) = open {
        *open = open_flag && !escaped;
    }
}

/// Dimmed full-window backdrop under a modal floater; it takes every click
/// and drag so nothing under it reacts (the floater is moved above it).
fn modal_backdrop(ctx: &egui::Context, id: egui::Id) {
    let rect = ctx.content_rect();
    egui::Area::new(id.with("modal_backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            ui.painter()
                .rect_filled(rect, 0.0, egui::Color32::from_black_alpha(100));
            let _ = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        });
}

/// A [`show_prompt`] was open last frame: shell shortcuts wait until it
/// closes.
pub fn modal_open(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.top_modal_layer().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every blocking prompt (confirms, key / hotkey record, permissions
    /// intro, run gate) is a [`show_prompt`]: the widget under it ignores
    /// clicks and [`modal_open`] reports it.
    #[test]
    fn prompt_blocks_clicks_underneath() {
        type Modal = Box<dyn FnMut(&egui::Context)>;
        let modals: Vec<(&str, Option<Modal>)> = vec![
            ("none", None),
            (
                "prompt",
                Some(Box::new(|ctx| {
                    show_prompt(ctx, egui::Id::new("prompt"), |ui, _| {
                        ui.label("prompt body");
                    });
                })),
            ),
        ];
        for (name, mut modal) in modals {
            let blocked = modal.is_some();
            let mut harness = crate::widgets::test_util::harness_ui(
                egui::vec2(800.0, 600.0),
                move |ui, clicks: &mut u32| {
                    if ui.add(crate::widgets::Button::text("under")).clicked() {
                        *clicks += 1;
                    }
                    if let Some(show) = modal.as_mut() {
                        show(ui.ctx());
                    }
                },
                0_u32,
            );
            // Recorders repaint while they wait for keys.
            harness.run_steps(3);
            egui_kittest::kittest::Queryable::get_by_label(&harness, "under").click();
            harness.run_steps(3);
            assert_eq!(*harness.state() == 0, blocked, "{name}: click under");
            assert_eq!(modal_open(&harness.ctx), blocked, "{name}: modal_open");
        }
    }
    use crate::widgets::test_util::key_down;
    use egui::{Event, Key, Modifiers, RawInput};

    #[test]
    fn default_pos_places_a_fixed_floater_instead_of_centering_it() {
        let ctx = egui::Context::default();
        let id = egui::Id::new("placed_floater");
        let pos = egui::pos2(60.0, 50.0);
        for _ in 0..3 {
            let input =
                crate::widgets::test_util::input(crate::widgets::test_util::screen(900.0, 700.0));
            ctx.run_ui(input, |ui| {
                let ctx = ui.ctx().clone();
                show_floater(
                    &ctx,
                    FloaterOpts::fixed("placed", id).default_pos(pos),
                    |ui| {
                        ui.label("body");
                    },
                );
            })
            .drop_without_applying_deltas();
        }
        let rect = ctx.memory(|m| m.area_rect(id)).expect("floater shown");
        assert_eq!(rect.min, pos);
    }

    #[test]
    fn consume_escape_only_in_top_window() {
        #[expect(clippy::disallowed_methods, reason = "bare windows stack test layers")]
        fn frame(ctx: &egui::Context, input: RawInput) -> (bool, bool) {
            let mut hits = (false, false);
            ctx.run_ui(input, |ui| {
                let ctx = ui.ctx().clone();
                egui::Window::new("lower").show(&ctx, |ui| {
                    let _ = ui.add(crate::widgets::Button::text("a"));
                    hits.0 = consume_escape(ui);
                });
                egui::Window::new("upper").show(&ctx, |ui| {
                    let _ = ui.add(crate::widgets::Button::text("b"));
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
        esc.events.push(key_down(Key::Escape));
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
            ..crate::widgets::test_util::input(crate::widgets::test_util::screen(w, h))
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

    /// The context-held tracker reports a resize for exactly the frame it happens.
    #[test]
    fn sync_viewport_scale_exposes_one_frame_event_on_context() {
        let ctx = egui::Context::default();
        let mut seen = Vec::new();
        for (w, h) in [(800.0, 600.0), (640.0, 480.0), (640.0, 480.0)] {
            ctx.run_ui(screen(w, h), |ui| {
                sync_viewport_scale(ui.ctx());
                seen.push(pending_viewport_scale(ui.ctx()).is_some());
            })
            .drop_without_applying_deltas();
        }
        assert_eq!(seen, [false, true, false]);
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
                time: Some(frame as f64 * 0.05),
                predicted_dt: 0.05,
                ..crate::widgets::test_util::input(crate::widgets::test_util::screen(900.0, 700.0))
            };
            ctx.run_ui(input, |ui| {
                let ctx = ui.ctx().clone();
                let mut open = true;
                show_floater(
                    &ctx,
                    FloaterOpts::panel("dlg", id, &mut open, [100.0, 100.0], [420.0, 320.0]),
                    |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label("body");
                    },
                );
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
