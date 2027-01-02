#![deny(clippy::wildcard_enum_match_arm)]

//! Panel placement (I15 depth → place): the only module that names
//! egui panels. The toolbar is egui's top panel; the left bar stands
//! beside the middle and the right one slides over it (`layout.md`); the
//! centre panel last has the rest.
//! The `View` derive emits a view's placed fields in that
//! order, so panels show from the root `Ui` panel-safely whatever
//! the declaration order; egui's own panel state does the rest.

pub(crate) mod swipe;

use std::time::Duration;

use self::swipe::Swiped;
use crate::intent::Room;
use crate::path::{Path, Segment};
use crate::shell::to_egui_color;
use crate::surface;
use crate::view::PanelOpening;
use crate::widgets;
use crate::widgets::drawn::{Pen, Points};
use crate::widgets::temp::{set_temp_state, temp_state};
use crate::Repaint;

/// A left-to-right row whose children share one vertical centre
/// (`layout.md`). Tree, list and form rows, pairs and their helpers
/// go through here. The row takes its children's height, so a
/// centred row cannot eat the panel below it.
pub(crate) fn centred_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    allocate_centred_row(ui, false, add)
}

/// [`centred_row`] that wraps whole children onto the next line when
/// the row is full (`layout.md`).
pub(crate) fn centred_wrapped_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    allocate_centred_row(ui, true, add)
}

/// Allocate a centred row at the control height so children share
/// one centre on the frame they are measured (`layout.md`). A row
/// that starts at height 0 grows as children arrive, and egui
/// centres each child in the height so far, which steps them down.
/// The seed stays the control height every frame: feeding last
/// frame's used height back in lets a tall row keep its slack.
fn allocate_centred_row<R>(
    ui: &mut egui::Ui,
    wrap: bool,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let mut height = ui.spacing().interact_size.y;
    if ui.layout().is_horizontal() {
        // A row inside a taller row shares that row's centre.
        height = height.max(ui.available_height());
    }
    let width = ui.available_width();
    let mut layout = egui::Layout::left_to_right(egui::Align::Center);
    if wrap {
        layout = layout.with_main_wrap(true);
    }
    ui.allocate_ui_with_layout(egui::vec2(width, height), layout, add)
        .inner
}

/// Like [`centred_wrapped_row`] for match-check controls that wrap
/// in a toolbar band.
pub(crate) fn wrapped_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    centred_wrapped_row(ui, add)
}

/// How far the page is slid up while a keyboard covers most of a window
/// wider than tall.
#[derive(Clone, Copy, Default)]
struct Slid {
    by: f32,
    /// How much of the window was covered.
    covered: f32,
    /// Touched since the last key, so it stays where it is.
    rests: bool,
}

/// Show the window's `contents` clear of the edges the system draws
/// over, with the panels' background reaching under them
/// (`layout.md`). Where nothing is covered they have the whole window,
/// in the same scope: a widget's id, and so the keyboard's focus, holds
/// when an edge is first covered. A keyboard that leaves the page too
/// little height covers its bottom instead, and what is typed in slides
/// up above it with the page.
pub(crate) fn clear_of_covered_edges(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    let window = ui.ctx().viewport_rect();
    let clear = ui.ctx().content_rect();
    let above = egui::Rect::everything_above(clear.top()).intersect(window);
    if clear != window {
        Pen::new(ui.painter()).rect_filled(window, Points::ZERO, ui.visuals().panel_fill);
    }
    let covered = window.bottom() - clear.bottom();
    let key = egui::Id::unique("page-slid");
    // The system's own bars cover far less than a quarter.
    if window.width() <= window.height() || covered <= window.height() / 4.0 {
        set_temp_state(ui.ctx(), key, Slid::default());
        ui.scope_builder(egui::UiBuilder::new().max_rect(clear), contents);
        return;
    }
    let last: Slid = temp_state(ui.ctx(), key);
    let page = clear.with_max_y(window.bottom());
    let page = page.translate(egui::vec2(0.0, -last.by));
    ui.scope_builder(egui::UiBuilder::new().max_rect(page), contents);
    Pen::new(ui.painter()).rect_filled(above, Points::ZERO, ui.visuals().panel_fill);
    let (typed, touched) = ui.input(|i| {
        let typed = |event: &egui::Event| {
            use egui::Event::{Ime, Key, Text};
            matches!(event, Ime(_) | Key { .. } | Text(_))
        };
        (i.events.iter().any(typed), i.pointer.any_pressed())
    });
    let mut now = Slid {
        covered,
        rests: !typed && covered == last.covered && (touched || last.rests),
        ..last
    };
    if let Some(editor) = ui.output(|output| output.ime).filter(|_| !now.rests) {
        let gap = ui.spacing().interact_size.y;
        // In one too tall for the room, the cursor is what is typed at.
        let too_tall = editor.rect.height() + gap > clear.height();
        let shown = if too_tall {
            editor.cursor_rect
        } else {
            editor.rect
        };
        now.by = (last.by + shown.bottom() + gap - clear.bottom()).clamp(0.0, covered);
    }
    if now.by != last.by {
        ui.ctx().request_repaint();
    }
    set_temp_state(ui.ctx(), key, now);
}

/// Whether the window is taller than it is wide, so a side panel
/// takes most of the width (`layout.md`).
pub(crate) fn upright(ctx: &egui::Context) -> bool {
    let window = ctx.viewport_rect();
    window.height() > window.width()
}

/// Show `contents` in the container `room` picks.
#[expect(
    clippy::disallowed_methods,
    reason = "renderer-owned panel placement (layout is a permitted site)"
)]
pub(crate) fn show_place(
    ui: &mut egui::Ui,
    room: Room,
    path: &Path,
    contents: impl FnOnce(&mut egui::Ui),
) {
    match room {
        Room::Toolbar => {
            egui::Panel::top(ui.make_persistent_id("sqyre-toolbar"))
                .frame(panel_frame(ui))
                .show(ui, contents);
        }
        Room::Center => {
            // The side panels' frame, so the three panels' heads and
            // feet stand on the same lines (`layout.md`).
            egui::CentralPanel::default()
                .frame(panel_frame(ui))
                .show(ui, contents);
        }
        Room::Window => {
            let title = place_title(path);
            let id = ui.make_persistent_id(path);
            surface::Surface::window(id, &title).show(ui, contents);
        }
    }
}

/// What the closed right panel's strip shows: its picture, and above it
/// the mark of the panel's problems (`layout.md`).
pub(crate) struct StripFace {
    pub(crate) picture: widgets::RowIcon,
    pub(crate) mark: Option<crate::ProblemMark>,
}

/// What the right panel is shown with.
pub(crate) struct Side<'a> {
    pub(crate) theme: &'a sqyre_theme::Theme,
    pub(crate) opening: PanelOpening,
    /// What its strip shows while it is closed.
    pub(crate) strip: &'a StripFace,
}

/// Show `contents` in the right panel, a [`Drawer`] over the middle. Its
/// strip opens it in `open`, and egui clears `open` when the panel's
/// edge is double clicked or dragged shut.
pub(crate) fn show_side(
    ui: &mut egui::Ui,
    side: &Side<'_>,
    open: &mut bool,
    contents: impl FnOnce(&mut egui::Ui),
) {
    Drawer::new(ui, side).show(ui, open, contents);
}

/// Marks the contents of the left bar.
const BAR: &str = "sqyre-bar";

/// Whether `ui` is in the left bar, which has room for icons alone
/// (`layout.md`).
pub(crate) fn in_bar(ui: &egui::Ui) -> bool {
    let mut levels = ui.stack().iter();
    levels.any(|level| level.info.tags.contains(BAR))
}

/// `contents` one under the other in the middle of the left bar.
pub(crate) fn bar_column<R>(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.vertical_centered(contents).inner
}

/// How much of the window's width the left bar takes, but room for an icon
/// at the least.
const BAR_SHARE: f32 = 0.015;

/// The least room between an icon's highlight in the left bar and the lines at
/// the bar's sides, in points.
const BAR_MARGIN: f32 = 2.0;

/// How far right in `ui` what stands over a button's corner may reach: in the
/// left bar no nearer to its line than a highlight does.
pub(crate) fn corner_limit(ui: &egui::Ui) -> f32 {
    let kept = if in_bar(ui) {
        bar_line(ui.style()) + BAR_MARGIN
    } else {
        0.0
    };
    ui.clip_rect().right() - kept
}

/// How far `anchor`, in the left bar's `ui`, is from the bar's right side,
/// where what opens beside the bar stands. The clip will not do: the bar's
/// foot has a narrower one.
pub(crate) fn bar_gap(ui: &egui::Ui, anchor: egui::Rect) -> f32 {
    let mut levels = ui.stack().iter();
    let bar = levels.find(|level| level.kind() == Some(egui::UiKind::LeftPanel));
    bar.map_or(0.0, |bar| (bar.max_rect.right() - anchor.right()).max(0.0))
}

/// The width of the line between the left bar and the middle.
fn bar_line(style: &egui::Style) -> f32 {
    let line = style.visuals.widgets.noninteractive.bg_stroke;
    line.width.round()
}

/// The width of the window's own line, which is drawn over the left bar's
/// outer side.
fn window_line(style: &egui::Style) -> f32 {
    style.visuals.window_stroke.width.round()
}

/// What an icon's highlight and the lines at its sides take of the left bar.
fn bar_taken(style: &egui::Style) -> f32 {
    let highlight = sqyre_theme::Size::Icon.points() + style.spacing.button_padding.x * 2.0;
    highlight + bar_line(style) + window_line(style)
}

/// The width of the left bar in a window `window` wide.
pub(crate) fn bar_width(style: &egui::Style, window: f32) -> f32 {
    (window * BAR_SHARE).max(bar_taken(style) + BAR_MARGIN * 2.0)
}

/// Show `contents` in the left bar, beside the middle (`layout.md`): always
/// there, and always one icon in its highlight and [`BAR_MARGIN`]s or
/// [`BAR_SHARE`] wide. What room is left goes to the margins.
#[expect(
    clippy::disallowed_methods,
    reason = "renderer-owned panel placement (layout is a permitted site)"
)]
pub(crate) fn show_bar(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    let width = bar_width(ui.style(), ui.max_rect().width());
    let side = (width - bar_taken(ui.style())) / 2.0;
    let mut frame = panel_frame(ui);
    let margin = frame.inner_margin.leftf().min(side);
    let margin = margin.max(BAR_MARGIN);
    frame.inner_margin.left = (margin + window_line(ui.style())) as i8;
    frame.inner_margin.right = margin as i8;
    let id = ui.make_persistent_id("sqyre-left");
    egui::Panel::left(id)
        .frame(frame)
        .exact_size(width)
        .resizable(false)
        .show(ui, |ui| {
            // Nothing stands side by side.
            ui.spacing_mut().item_spacing.x = 0.0;
            side_contents(ui, id, egui::UiStackInfo::default().with_tag(BAR), contents);
        });
}

/// Whether the edge of the closed right panel is no handle, as on Android, where
/// a finger near it would catch it and a swipe from there brings the panel
/// out (`layout.md`).
fn edge_is_swiped(ctx: &egui::Context) -> bool {
    ctx.os() == egui::os::OperatingSystem::Android
}

/// A layer for the right panel over the page: still the page's own order, so
/// menus, windows and prompts stand above it, but over the panels.
fn panel_layer(id: egui::Id) -> egui::LayerId {
    egui::LayerId::new(egui::Order::Background, id)
}

/// A `Ui` on `layer` over the `page`. Made in every frame, so the ids of what
/// follows in `ui` never change.
fn over_page(ui: &mut egui::Ui, name: &str, layer: egui::LayerId, page: egui::Rect) -> egui::Ui {
    let builder = egui::UiBuilder::new()
        .id_salt(name)
        .layer_id(layer)
        .max_rect(page);
    ui.new_child(builder)
}

/// The layer of the widget that has the keyboard.
pub(crate) fn focus_layer(ctx: &egui::Context) -> Option<egui::LayerId> {
    let focused = ctx.memory(egui::Memory::focused)?;
    ctx.read_response(focused).map(|widget| widget.layer_id)
}

/// The width egui remembers for the panel `id`.
fn kept_width(ctx: &egui::Context, id: egui::Id) -> Option<f32> {
    egui::PanelState::load(ctx, id).map(|kept| kept.size().x)
}

/// The dimmed middle beside an open side panel, this frame.
#[derive(Clone, Copy, Default)]
struct DimmedBeside {
    frame: u64,
    rect: Option<egui::Rect>,
}

fn dimmed_beside_id() -> egui::Id {
    egui::Id::unique("sqyre-dimmed-beside")
}

/// Remember the dimmed middle so hover can still reach what it covers.
fn note_dimmed_beside(ctx: &egui::Context, rect: egui::Rect) {
    set_temp_state(
        ctx,
        dimmed_beside_id(),
        DimmedBeside {
            frame: ctx.cumulative_frame_nr(),
            rect: Some(rect),
        },
    );
}

/// Whether egui itself counts the pointer as on `response`.
fn egui_has_pointer(response: &egui::Response) -> bool {
    response.hovered() || response.contains_pointer() || response.container_contains_pointer()
}

/// Whether the pointer is on `response`, including through the dimmed
/// middle beside an open side panel. A click there still closes the panel.
pub(crate) fn pointer_on(response: &egui::Response) -> bool {
    if egui_has_pointer(response) {
        return true;
    }
    let noted: DimmedBeside = temp_state(&response.ctx, dimmed_beside_id());
    if noted.frame != response.ctx.cumulative_frame_nr() {
        return false;
    }
    let Some(beside) = noted.rect else {
        return false;
    };
    let Some(pos) = response.ctx.pointer_hover_pos() else {
        return false;
    };
    beside.contains(pos) && response.interact_rect.contains(pos)
}

/// A side panel's `contents`, under `id` whether the window is upright
/// or wide, so what is typed in keeps the keyboard when the window
/// turns (`layout.md`). `tags` say what they are in.
fn side_contents(
    ui: &mut egui::Ui,
    id: egui::Id,
    tags: egui::UiStackInfo,
    contents: impl FnOnce(&mut egui::Ui),
) {
    let room = ui.available_rect_before_wrap();
    // egui remembers a panel at its content's width. The contents get
    // a `Ui` of their own that the panel does not measure, so only
    // the user sets its width (`layout.md`).
    ui.take_available_width();
    let builder = egui::UiBuilder::new()
        .max_rect(room)
        .ui_stack_info(tags)
        .scope_id(id);
    contents(&mut ui.new_child(builder));
}

/// How much of the width a [`Drawer`] takes of what the left bar leaves, when
/// the window is taller than it is wide.
const DRAWER_SHARE: f32 = 0.85;

/// How much of the window's width a closed [`Drawer`] still shows.
const STRIP_SHARE: f32 = 0.02;

/// How long the pointer rests on the closed right panel's strip, or stays
/// out of the window after leaving by that side, before the panel
/// slides out (`layout.md`).
const HOVER_DELAY: Duration = Duration::from_millis(500);

/// How wide the closed right panel's strip is in a window `window` wide:
/// its share, but room for an icon at the least (`layout.md`).
pub(crate) fn strip_width(window: f32) -> f32 {
    (window * STRIP_SHARE).max(sqyre_theme::Size::Icon.points())
}

/// The least and the most of the window's width the right panel takes on any
/// other window (`layout.md`).
const PANEL_SHARE_MIN: f32 = 0.05;
const PANEL_SHARE_MAX: f32 = 0.4;

/// Whether the closed right panel is out because the pointer rests on it
/// (`layout.md`). A click in it opens it for good.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Peek {
    /// Only its strip shows, or it is open.
    #[default]
    Tucked,
    /// Out over the middle until the pointer leaves it.
    Out,
}

/// A closed panel waiting out its delay before it peeks.
#[derive(Clone, Copy, Debug, Default)]
enum HoverWait {
    /// Nothing is waiting.
    #[default]
    Idle,
    /// The pointer is on the strip, since this time on egui's clock.
    Resting { since: f64 },
    /// The pointer left the window by this panel's side, since this
    /// time on egui's clock.
    LeftBySide { since: f64 },
    /// The panel was open until now: a pointer still on the strip does not
    /// rest there until it has been elsewhere.
    Spent,
}

/// Where the pointer is for a closed panel's strip.
#[derive(Clone, Copy, Debug)]
enum StripPointer {
    /// On it, at rest.
    On,
    /// Over it, but pressed, or with a menu or prompt between them.
    Over,
    /// It left the window by the strip's side in this frame.
    LeftBySide,
    /// Out of the window.
    Gone,
    /// Somewhere else in the window.
    Elsewhere,
}

impl HoverWait {
    /// The wait after this frame's `pointer`, and whether [`HOVER_DELAY`] is
    /// up.
    fn after(self, now: f64, pointer: StripPointer, ctx: &egui::Context) -> (Self, Peek) {
        let since = self.since().unwrap_or(now);
        let next = match (pointer, self) {
            (StripPointer::On | StripPointer::Over, Self::Spent) => Self::Spent,
            (StripPointer::On, Self::Idle | Self::Resting { .. } | Self::LeftBySide { .. }) => {
                Self::Resting { since }
            }
            (StripPointer::LeftBySide, _) | (StripPointer::Gone, Self::LeftBySide { .. }) => {
                Self::LeftBySide { since }
            }
            (StripPointer::Over | StripPointer::Gone | StripPointer::Elsewhere, _) => Self::Idle,
        };
        match next {
            Self::Idle | Self::Spent => (next, Peek::Tucked),
            Self::Resting { since } | Self::LeftBySide { since } => {
                let elapsed = Duration::from_secs_f64((now - since).max(0.0));
                if elapsed >= HOVER_DELAY {
                    (Self::Idle, Peek::Out)
                } else {
                    Repaint::At(HOVER_DELAY.saturating_sub(elapsed)).apply(ctx);
                    (next, Peek::Tucked)
                }
            }
        }
    }

    fn since(self) -> Option<f64> {
        match self {
            Self::Idle | Self::Spent => None,
            Self::Resting { since } | Self::LeftBySide { since } => Some(since),
        }
    }
}

/// Where the pointer last moved in the window, and the step it took
/// there, to tell which edge it left the window by: a quick move off
/// the window's side can skip its strip between two moves.
#[derive(Clone, Copy, Debug, Default)]
struct Trail {
    at: Option<egui::Pos2>,
    step: egui::Vec2,
}

impl Trail {
    /// Follow this frame's `events`; the point on the window's side
    /// `edge` (an x) where the pointer left the window by it, if it did,
    /// within the page's `rows`.
    fn follow(
        &mut self,
        events: &[egui::Event],
        edge: f32,
        rows: egui::Rangef,
    ) -> Option<egui::Pos2> {
        let mut left_by = None;
        for event in events {
            // Only these two of egui's events move the pointer.
            if let egui::Event::PointerMoved(to) = event {
                self.step = self.at.map_or(egui::Vec2::ZERO, |at| *to - at);
                self.at = Some(*to);
                left_by = None;
            } else if matches!(event, egui::Event::PointerGone) {
                left_by = self.at.take().and_then(|at| self.crossing(at, edge, rows));
                self.step = egui::Vec2::ZERO;
            }
        }
        left_by
    }

    /// Where a pointer last at `at` and heading along `step` meets
    /// `edge`, if it heads that way and meets it within `rows`.
    fn crossing(&self, at: egui::Pos2, edge: f32, rows: egui::Rangef) -> Option<egui::Pos2> {
        let to_edge = edge - at.x;
        if to_edge == 0.0 {
            return rows.contains(at.y).then_some(at);
        }
        if self.step.x == 0.0 || to_edge.signum() != self.step.x.signum() {
            return None;
        }
        let y = at.y + self.step.y * (to_edge / self.step.x);
        rows.contains(y).then(|| egui::pos2(edge, y))
    }
}

/// How the closed right panel comes out while the pointer rests on what shows
/// of it, and goes back (`layout.md`).
struct HoverPeek {
    /// The panel's.
    id: egui::Id,
    opening: PanelOpening,
    /// What shows of the panel while it is closed.
    strip: egui::Rect,
    /// The x of the window's side the panel stands at.
    edge: f32,
}

impl HoverPeek {
    fn key(&self) -> egui::Id {
        self.id.with("peek")
    }

    /// Whether the panel is out in this frame.
    fn now(&self, ctx: &egui::Context, open: bool) -> Peek {
        match self.opening {
            PanelOpening::Hover if !open => temp_state(ctx, self.key()),
            PanelOpening::Hover | PanelOpening::Click => Peek::Tucked,
        }
    }

    /// Have the panel go back at once.
    fn tuck(&self, ctx: &egui::Context) {
        set_temp_state(ctx, self.key(), Peek::Tucked);
    }

    /// Follow this frame's pointer, for the next frame. The panel takes up
    /// `visible`; out, it stays while the mouse button is down, wherever the
    /// pointer is. `ours` is whether nothing stands over the panel at a place.
    fn follow(
        &self,
        ui: &egui::Ui,
        open: bool,
        visible: egui::Rect,
        ours: impl Fn(egui::Pos2) -> bool,
    ) {
        let peeked = self.now(ui.ctx(), open);
        let trail_key = self.id.with("trail");
        let mut trail: Trail = temp_state(ui.ctx(), trail_key);
        let wait_key = self.id.with("hover-wait");
        let wait: HoverWait = temp_state(ui.ctx(), wait_key);
        let (pointer, down, left_by, now) = ui.input(|input| {
            (
                input.pointer.hover_pos(),
                input.pointer.any_down(),
                trail.follow(&input.events, self.edge, self.strip.y_range()),
                input.time,
            )
        });
        set_temp_state(ui.ctx(), trail_key, trail);
        // Its strip is at the edge the pointer left by.
        let left_over_strip =
            left_by.is_some_and(|at| ours(egui::pos2(self.strip.center().x, at.y)));
        let at = match pointer {
            // One that presses or drags there does not rest.
            Some(pos) if self.strip.contains(pos) && !down && ours(pos) => StripPointer::On,
            Some(pos) if self.strip.contains(pos) => StripPointer::Over,
            _ if left_over_strip => StripPointer::LeftBySide,
            Some(_) => StripPointer::Elsewhere,
            None => StripPointer::Gone,
        };
        // Out of the window, it waits for the pointer's return.
        let stays = down || pointer.is_none_or(|pos| visible.contains(pos));
        let (wait, peek) = if open {
            (HoverWait::Spent, Peek::Tucked)
        } else {
            match (self.opening, peeked) {
                (PanelOpening::Hover, Peek::Tucked) => wait.after(now, at, ui.ctx()),
                (PanelOpening::Hover, Peek::Out) if stays => (HoverWait::Idle, Peek::Out),
                (PanelOpening::Hover | PanelOpening::Click, Peek::Tucked | Peek::Out) => {
                    (HoverWait::Idle, Peek::Tucked)
                }
            }
        };
        set_temp_state(ui.ctx(), wait_key, wait);
        set_temp_state(ui.ctx(), self.key(), peek);
        if peek != peeked {
            Repaint::Tick.apply(ui.ctx());
        }
    }
}

/// The right panel, over the middle (`layout.md`). Closed, a strip of it
/// stays at its side, and the strip opens it. Open, the rest of the
/// middle is dimmed, and a click or tap there closes it.
struct Drawer<'a> {
    id: egui::Id,
    theme: &'a sqyre_theme::Theme,
    opening: PanelOpening,
    strip: &'a StripFace,
    /// The window below the toolbar and beside the left bar, which the
    /// drawer stands over.
    page: egui::Rect,
    /// The window's width.
    window: f32,
    upright: bool,
}

impl<'a> Drawer<'a> {
    /// What the `Ui` on its layer is called.
    const OVER: &'static str = "drawer";

    fn new(ui: &egui::Ui, shown: &Side<'a>) -> Self {
        Self {
            id: ui.make_persistent_id("sqyre-right"),
            theme: shown.theme,
            opening: shown.opening,
            strip: shown.strip,
            page: ui.available_rect_before_wrap(),
            window: ui.max_rect().width(),
            upright: upright(ui.ctx()),
        }
    }

    /// The panel open, as egui sizes it. Sizing is egui's on a wide
    /// window: its first width and persisted panel state decide, within 5 to 40 percent of the
    /// window. No side panel scrolls as a whole: each view owns its
    /// scrolling (a list's virtual rows, a form's scroll area) above its
    /// pinned foot via [`foot`], so navigation and form actions stay
    /// visible (`layout.md`).
    fn panel(&self, ui: &egui::Ui) -> egui::Panel {
        let panel = egui_panel(self.id)
            .frame(panel_frame(ui))
            .drag_to_open(!edge_is_swiped(ui.ctx()));
        if self.upright {
            return panel.exact_size(self.whole_width(ui)).resizable(false);
        }
        // Never narrower than its strip, which has a floor of its own.
        let least = (self.window * PANEL_SHARE_MIN).max(self.strip_width());
        panel
            .default_size(self.whole_width(ui))
            .size_range(least..=self.window * PANEL_SHARE_MAX)
    }

    /// The id egui keeps the panel's width under, on the drawer's layer over
    /// `ui`.
    fn panel_id(&self, ui: &egui::Ui) -> egui::Id {
        ui.make_persistent_id(egui::IdSalt::new(Self::OVER))
            .with(self.id)
    }

    /// How wide the panel stands once it is out.
    fn whole_width(&self, ui: &egui::Ui) -> f32 {
        if self.upright {
            return self.page.width() * DRAWER_SHARE;
        }
        let kept = kept_width(ui.ctx(), self.panel_id(ui));
        kept.unwrap_or(sqyre_theme::Size::FormPanel.points())
    }

    fn strip_width(&self) -> f32 {
        strip_width(self.window)
    }

    /// The x of the window's side the drawer stands at.
    fn edge(&self) -> f32 {
        self.page.max.x
    }

    fn hover(&self) -> HoverPeek {
        HoverPeek {
            id: self.id,
            opening: self.opening,
            strip: self.strip_rect(),
            edge: self.edge(),
        }
    }

    /// Where the strip stands at the page's side.
    fn strip_rect(&self) -> egui::Rect {
        self.page.with_min_x(self.edge() - self.strip_width())
    }

    /// Show the drawer and its `contents`. A press on its strip opens it
    /// in `open`; so does one in it while it peeks out.
    fn show(self, ui: &mut egui::Ui, open: &mut bool, contents: impl FnOnce(&mut egui::Ui)) {
        let page = self.page;
        let layer = panel_layer(self.id.with("layer"));
        let hover = self.hover();
        let way = self.whole_width(ui) - self.strip_width();
        let swiped = swipe::follow(ui.ctx(), way, open);
        // A swiped panel stands partly past the window's edge.
        let (held, past) = match swiped {
            Swiped::At(share) => (true, way * (1.0 - share)),
            Swiped::No | Swiped::Done => (false, 0.0),
        };
        let mut over = over_page(ui, Self::OVER, layer, page.with_max_x(page.max.x + past));
        if held {
            // Its contents measure their room by what shows of them: they
            // slide as they are laid out, not in the room still in view.
            over.set_clip_rect(over.max_rect());
            hover.tuck(ui.ctx());
        }
        match swiped {
            Swiped::No => {}
            // egui slides nothing by itself, now or next.
            Swiped::At(_) | Swiped::Done => {
                let slide = self.panel_id(ui).with("animation");
                ui.ctx().animate_bool_with_time(slide, held || *open, 0.0);
            }
        }
        let was_out = held || *open || hover.now(ui.ctx(), *open) == Peek::Out;
        if was_out {
            // What it holds measures its room by the layer's, from the
            // first frame it is out.
            cover(ui, layer, page);
        }
        let strip = self.strip_rect();
        let mut out = was_out;
        let panel = self.panel(ui);
        let shown = panel.show_collapsible(&mut over, &mut out, |ui| {
            side_contents(ui, self.id, egui::UiStackInfo::default(), contents);
        });
        // egui shuts it when its edge is double clicked or dragged shut.
        if was_out && !out && !held {
            *open = false;
        }
        let visible = shown.map_or(strip, |shown| {
            shown.response.rect.intersect(page).union(strip)
        });
        let tucked = visible.width() <= strip.width() + 0.5;
        let mut strip_clicked = false;
        if tucked {
            let response = over
                .interact(strip, self.id.with("strip"), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            // The strip is the panel's only opener, so it carries the name.
            widgets::labeled(&response, egui::Role::Button, true, "Show right panel");
            // Assistive tech clicks the strip without a pointer press.
            strip_clicked = response.clicked();
        }
        let ours = |pos: egui::Pos2| ui.ctx().layer_id_at(pos) == Some(layer);
        let pressed = ui.input(|input| {
            // A finger on the strip may begin a swipe: its tap opens it.
            let pressed = input.pointer.any_pressed() && !input.any_touches();
            pressed.then(|| input.pointer.press_origin()).flatten()
        });
        let opens = |at: egui::Pos2| visible.contains(at) && ours(at);
        if !*open && (strip_clicked || pressed.is_some_and(opens)) {
            *open = true;
        }
        hover.follow(ui, *open, visible, ours);
        if tucked {
            cover(ui, layer, strip);
        } else {
            self.cover_beside(ui, &mut over, layer, visible, open);
        }
        // The strip is a panel of its own beside the middle, under the
        // drawer: the panel slides out over it, and nothing of the
        // middle is ever under it.
        egui_panel(self.id.with("strip-panel"))
            .exact_size(strip.width())
            .resizable(false)
            .frame(panel_frame(ui).inner_margin(0))
            .show(ui, |ui| {
                if tucked {
                    self.summary(ui);
                }
            });
    }

    /// The square `at` places from the top of the strip.
    fn strip_square(&self, ui: &egui::Ui, at: usize) -> egui::Rect {
        let strip = self.strip_rect();
        let gap = ui.spacing().item_spacing.y;
        let side = (strip.width() - gap * 2.0).max(sqyre_theme::Size::Icon.points());
        let top = strip.top() + gap + (side + gap) * at as f32;
        let centre = egui::pos2(strip.center().x, top + side / 2.0);
        egui::Rect::from_center_size(centre, egui::vec2(side, side))
    }

    /// What the panel holds, on its strip: its problems' mark at
    /// the top, and its picture under it (`layout.md`).
    fn summary(&self, ui: &egui::Ui) {
        if let Some(mark) = &self.strip.mark {
            let colour = widgets::problem_mark::mark_kind(mark).color(ui, self.theme);
            let at = self.strip_square(ui, 0);
            widgets::icon::paint(ui.painter(), at, &widgets::problem_mark::MARK_ICON, colour);
        }
        let under = self.strip_square(ui, usize::from(self.strip.mark.is_some()));
        let colour = ui.visuals().weak_text_color();
        self.strip.picture.paint(ui, under, colour);
    }

    /// What the drawer leaves of the page beside the `visible` panel
    /// while it is out: its layer covers it, dimmed as the panel slides
    /// in, and a click or tap there closes the panel.
    fn cover_beside(
        &self,
        ui: &egui::Ui,
        over: &mut egui::Ui,
        layer: egui::LayerId,
        visible: egui::Rect,
        open: &mut bool,
    ) {
        let page = self.page;
        let strip_width = self.strip_width();
        cover(ui, layer, page);
        ui.ctx().move_to_top(layer);
        // What the panel left, down to the window's edge.
        let beside = over.available_rect_before_wrap();
        let way = self.whole_width(ui) - strip_width;
        let slid = ((visible.width() - strip_width) / way).clamp(0.0, 1.0);
        let dim = to_egui_color(self.theme.palette().scrim).gamma_multiply(slid);
        Pen::new(over.painter()).rect_filled(beside, Points::ZERO, dim);
        // Leave the resize edge free on a wide window, so a drag or a
        // double click there still belongs to the panel (`shell.md`).
        let mut hit = beside;
        if !self.upright {
            let grab = over.style().interaction.resize_grab_radius_side;
            hit.max.x -= grab;
        }
        let tapped = over.interact(hit, self.id.with("beside"), egui::Sense::click());
        note_dimmed_beside(ui.ctx(), hit);
        if tapped.clicked() {
            *open = false;
            self.hover().tuck(ui.ctx());
        }
    }
}

/// The egui panel at the window's right side, under `id`.
#[expect(
    clippy::disallowed_methods,
    reason = "renderer-owned panel placement (layout is a permitted site)"
)]
fn egui_panel(id: egui::Id) -> egui::Panel {
    egui::Panel::right(id)
}

/// Have the drawer's `layer` take the pointer over `rect`, and only
/// there, this frame.
fn cover(ui: &egui::Ui, layer: egui::LayerId, rect: egui::Rect) {
    let state = egui::AreaState {
        pivot_pos: Some(rect.min),
        size: Some(rect.size()),
        ..Default::default()
    };
    ui.memory_mut(|memory| memory.areas_mut().set_state(layer, state));
}

/// A pinned foot strip at the bottom of the panel `ui` sits in
/// (`layout.md`): egui's bottom panel reserves its height first,
/// so shown before the panel's scrolling content it stays
/// visible while that content scrolls above it. Its buttons start
/// at the panel's content edge, and its separator crosses the
/// panel's padding to both of the panel's edges.
#[expect(
    clippy::disallowed_methods,
    reason = "renderer-owned panel placement (layout is a permitted site)"
)]
pub(crate) fn foot(ui: &mut egui::Ui, id: &egui::Id, contents: impl FnOnce(&mut egui::Ui)) {
    // egui's own line stops at the padding of the panel the foot
    // sits in, so the foot draws its line itself.
    let mut frame = foot_frame(ui);
    frame.inner_margin.left = 0;
    frame.inner_margin.right = 0;
    let strip = egui::Panel::bottom(*id)
        .frame(frame)
        .show_separator_line(false)
        .show(ui, contents)
        .response
        .rect;
    let padding = container_padding(ui);
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    ui.painter().hline(
        (strip.left() - padding.leftf())..=(strip.right() + padding.rightf()),
        strip.top() + stroke.width / 2.0,
        stroke,
    );
}

/// The panel frame: the foot's fill and window margin on the sides
/// and top (`layout.md`). The bottom is the zero step, so a panel's
/// foot meets the window.
fn panel_frame(ui: &egui::Ui) -> egui::Frame {
    let mut frame = foot_frame(ui);
    frame.inner_margin.bottom = ui.spacing().scroll.bar_outer_margin as i8;
    frame
}

/// A foot keeps the window margin above and below its buttons. The
/// panel itself has no bottom margin, so this strip meets the window.
fn foot_frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::side_top_panel(ui.style()).inner_margin(ui.spacing().window_margin)
}

/// A scroll area keeps its content's margin in a frame of its own.
fn scroll_content_frame(level: &egui::UiStack) -> bool {
    level.kind() == Some(egui::UiKind::Frame)
        && level.parent.as_ref().and_then(|parent| parent.kind()) == Some(egui::UiKind::ScrollArea)
}

/// The margin a scroll area keeps around its content. Zero outside one.
pub(crate) fn scroll_content_margin(ui: &egui::Ui) -> egui::Margin {
    ui.stack()
        .iter()
        .find(|level| scroll_content_frame(level))
        .map_or(egui::Margin::ZERO, |level| level.frame().inner_margin)
}

/// The padding between `ui` and the edges of the panel, popup, prompt or
/// window it sits in, for what crosses it to stand on the edge itself.
/// None inside a scroll area, whose own bar stands there.
pub(crate) fn container_padding(ui: &egui::Ui) -> egui::Margin {
    container_frame(ui).map_or(egui::Margin::ZERO, |level| level.frame().inner_margin)
}

/// From edge to edge of the panel, popup or window `ui` is in, or of
/// what shows of it while it scrolls.
pub(crate) fn container_width(ui: &egui::Ui) -> egui::Rangef {
    let width = match container_frame(ui) {
        Some(level) => {
            // Wider than its room when what it holds gets no narrower.
            let content = ui.max_rect().union(ui.min_rect());
            (content + level.frame().inner_margin).x_range()
        }
        None => ui.clip_rect().x_range(),
    };
    // A popup's room is the window's, until it has taken its contents'
    // width; its line stays clear.
    let line = ui.visuals().window_stroke.width;
    let popup = ui.memory(|memory| memory.area_rect(ui.layer_id().id));
    popup.map_or(width, |popup| {
        width.intersection(popup.shrink(line).x_range())
    })
}

/// The bottom padding, when `ui` sits on the container's bottom content
/// edge so a horizontal bar can stand on the container's outer edge.
/// Zero when something else, such as a panel's foot, is below.
pub(crate) fn padding_below_at_container_bottom(ui: &egui::Ui) -> i8 {
    let pad = container_padding(ui).bottom;
    if pad == 0 {
        return 0;
    }
    let room = ui.available_rect_before_wrap();
    let edge = ui.clip_rect().bottom();
    if (edge - room.bottom() - f32::from(pad)).abs() <= 1.5 {
        pad
    } else {
        0
    }
}

fn container_frame(ui: &egui::Ui) -> Option<&egui::UiStack> {
    ui.stack()
        .iter()
        .take_while(|level| level.kind() != Some(egui::UiKind::ScrollArea))
        .find(|level| level.kind() == Some(egui::UiKind::Frame))
        .filter(|level| !scroll_content_frame(level))
}

/// A window's title from its path's last named segment.
fn place_title(path: &Path) -> String {
    match path.segments().last() {
        Some(Segment::Named(name) | Segment::Field(name)) => (*name).to_string(),
        _ => "Details".to_string(),
    }
}

#[cfg(test)]
mod wrapping_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intent::Place;

    /// Show `contents` at `place`, as the walk does: a side panel with
    /// a strip that says only what it is.
    fn show_place(
        ui: &mut egui::Ui,
        place: Place,
        path: &Path,
        theme: &sqyre_theme::Theme,
        open: &mut bool,
        opening: PanelOpening,
        contents: impl FnOnce(&mut egui::Ui),
    ) {
        let strip = StripFace {
            picture: widgets::RowIcon::from(crate::widgets::icon::glyph::TAG),
            mark: None,
        };
        let room = match place {
            Place::Left => return show_bar(ui, contents),
            Place::Right => None,
            Place::Toolbar => Some(Room::Toolbar),
            Place::Center => Some(Room::Center),
            Place::Window => Some(Room::Window),
        };
        if let Some(room) = room {
            return super::show_place(ui, room, path, contents);
        }
        let shown = Side {
            theme,
            opening,
            strip: &strip,
        };
        show_side(ui, &shown, open, contents);
    }

    /// The feet of the left, centre and right panels are one band
    /// (`layout.md`): one separator height, each line reaching the
    /// panel edges.
    #[test]
    fn panel_feet_share_one_line_across_the_window() {
        let ctx = egui::Context::default();
        let mut output = egui::FullOutput::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0));
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            output = ctx.run_ui(input, |ui| {
                for (place, name) in [
                    (Place::Left, "left"),
                    (Place::Right, "right"),
                    (Place::Center, "centre"),
                ] {
                    show_place(
                        ui,
                        place,
                        &Path::root(),
                        &sqyre_theme::Theme::default(),
                        &mut true,
                        PanelOpening::Hover,
                        |ui| {
                            // A view's node nests its own `Ui` in the panel's.
                            ui.push_id("node", |ui| {
                                foot(ui, &ui.make_persistent_id(name), |ui| {
                                    centred_row(ui, |ui| ui.label(name));
                                });
                            });
                        },
                    );
                }
            });
            output.textures_delta.clear();
        }
        let lines: Vec<(egui::Rangef, f32)> = output
            .shapes
            .iter()
            .filter_map(|clipped| {
                let egui::Shape::LineSegment { points: [a, b], .. } = &clipped.shape else {
                    return None;
                };
                let visible = egui::Rangef::new(a.x, b.x).intersection(clipped.clip_rect.x_range());
                (a.y == b.y).then_some((visible, a.y))
            })
            .collect();
        assert_eq!(lines.len(), 3, "one separator per foot: {lines:?}");
        let y = lines[0].1;
        assert!(lines.iter().all(|line| line.1 == y), "{lines:?}");
        let close = |a: f32, b: f32| (a - b).abs() <= 1.0;
        let spans: Vec<_> = lines.iter().map(|line| line.0).collect();
        // The middle stands between the left bar and the right one's strip.
        let strip = strip_width(screen.width());
        let left = spans.iter().find(|span| close(span.min, screen.left()));
        let left = left.expect("the left foot").max;
        assert!(
            spans
                .iter()
                .any(|span| close(span.min, left) && close(span.max, screen.right() - strip)),
            "the centre foot crosses the middle: {lines:?}"
        );
        assert!(
            spans
                .iter()
                .any(|span| { close(span.min, screen.left()) && span.max < screen.right() - 1.0 }),
            "the left foot reaches its panel: {lines:?}"
        );
        assert!(
            spans
                .iter()
                .any(|span| { span.min > screen.left() + 1.0 && close(span.max, screen.right()) }),
            "the right foot reaches its panel: {lines:?}"
        );
    }

    /// The widths of the left, centre and right panels after `frames`
    /// of a `window` points wide window, each with its own events. The
    /// side panels hold something `content` points wide. `open` is
    /// whether the right one shows.
    fn panel_widths(
        ctx: &egui::Context,
        window: f32,
        content: f32,
        open: bool,
        frames: Vec<Vec<egui::Event>>,
    ) -> [f32; 3] {
        let mut widths = [0.0; 3];
        for events in frames {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(window, 600.0),
                )),
                events,
                ..Default::default()
            };
            widths = [0.0; 3];
            ctx.run_ui(input, |ui| {
                for (place, slot) in [(Place::Left, 0), (Place::Right, 2)] {
                    show_place(
                        ui,
                        place,
                        &Path::root(),
                        &sqyre_theme::Theme::default(),
                        &mut { open },
                        PanelOpening::Hover,
                        |ui| {
                            widths[slot] = ui.clip_rect().width();
                            ui.allocate_space(egui::vec2(content, 10.0));
                        },
                    );
                }
                show_place(
                    ui,
                    Place::Center,
                    &Path::root(),
                    &sqyre_theme::Theme::default(),
                    &mut true,
                    PanelOpening::Hover,
                    |ui| {
                        widths[1] = ui.clip_rect().width();
                    },
                );
            })
            .textures_delta
            .clear();
        }
        widths
    }

    /// Frames that drag from `from` to `to` across the window's middle.
    fn drag(from: f32, to: f32) -> Vec<Vec<egui::Event>> {
        let at = |x| egui::pos2(x, 300.0);
        let button = |x, pressed| egui::Event::PointerButton {
            pos: at(x),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        vec![
            vec![egui::Event::PointerMoved(at(from))],
            vec![button(from, true)],
            vec![egui::Event::PointerMoved(at(to))],
            vec![button(to, false)],
            vec![],
        ]
    }

    /// What is typed in a side panel keeps the keyboard when a phone is
    /// turned, over the middle and beside it (`layout.md`).
    #[test]
    fn a_field_in_a_side_panel_keeps_the_keyboard_when_the_phone_turns() {
        for side in [Place::Left, Place::Right] {
            let ctx = egui::Context::default();
            ctx.set_os(egui::os::OperatingSystem::Android);
            let upright = egui::vec2(411.0, 914.0);
            for (frame, size) in [upright, upright, upright.yx(), upright.yx(), upright]
                .into_iter()
                .enumerate()
            {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                };
                let mut typed_in = false;
                ctx.run_ui(input, |ui| {
                    let theme = sqyre_theme::Theme::default();
                    show_place(
                        ui,
                        side,
                        &Path::root(),
                        &theme,
                        &mut true,
                        PanelOpening::Hover,
                        |ui| {
                            let field =
                                crate::widgets::singleline_response(ui, "Name", &mut String::new());
                            if frame == 0 {
                                field.request_focus();
                            }
                            typed_in = field.has_focus();
                        },
                    );
                })
                .textures_delta
                .clear();
                assert!(typed_in, "{side:?}, frame {frame}, {size:?}");
            }
        }
    }

    /// A drawer slides in the first time it opens too, and dims the middle
    /// as it does (`layout.md`).
    #[test]
    fn a_drawer_slides_in_the_first_time_it_opens() {
        let ctx = egui::Context::default();
        let theme = sqyre_theme::Theme::default();
        let mut widths = Vec::new();
        for frame in 0..40_u8 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 900.0),
                )),
                time: Some(f64::from(frame) / 60.0),
                ..Default::default()
            };
            let mut width = 0.0;
            ctx.run_ui(input, |ui| {
                let mut open = frame > 1;
                show_place(
                    ui,
                    Place::Right,
                    &Path::root(),
                    &theme,
                    &mut open,
                    PanelOpening::Hover,
                    |ui| {
                        width = ui.clip_rect().width();
                    },
                );
            })
            .textures_delta
            .clear();
            widths.push(width);
        }
        assert_eq!(widths[..2], [0.0, 0.0], "closed");
        assert!(
            widths.iter().any(|width| (1.0..330.0).contains(width)),
            "it slides: {widths:?}"
        );
        assert!((widths[39] - 340.0).abs() <= 1.0, "{widths:?}");
    }

    /// Show `show` in a window of `size`, a frame for each of `frames`, with
    /// the pointer at each one's place and a press there where it says so.
    fn pointer_frames(
        size: egui::Vec2,
        frames: &[(Option<egui::Pos2>, bool)],
        mut show: impl FnMut(&mut egui::Ui),
    ) {
        let ctx = egui::Context::default();
        let mut released = None;
        let mut was_in = false;
        for (frame, &(pointer, press)) in (0_u16..).zip(frames) {
            // Out of the window, egui hears once that it went.
            let mut events = match pointer {
                Some(at) => vec![egui::Event::PointerMoved(at)],
                None if was_in => vec![egui::Event::PointerGone],
                None => Vec::new(),
            };
            was_in = pointer.is_some();
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            // Released the frame after it is pressed, where it was.
            events.extend(released.take().map(|at| button(at, false)));
            if let (true, Some(at)) = (press, pointer) {
                events.push(button(at, true));
                released = Some(at);
            }
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                time: Some(f64::from(frame) / 60.0),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, &mut show).textures_delta.clear();
        }
    }

    /// The width the right panel's contents show in each of the
    /// [`pointer_frames`] of an upright window 400 wide. `open` is the saved
    /// flag, which the drawer sets.
    fn peek_widths(
        opening: PanelOpening,
        open: &mut bool,
        frames: &[(Option<egui::Pos2>, bool)],
    ) -> Vec<f32> {
        let theme = sqyre_theme::Theme::default();
        let mut widths = Vec::new();
        pointer_frames(egui::vec2(400.0, 900.0), frames, |ui| {
            let mut width = 0.0;
            let path = Path::root();
            show_place(ui, Place::Right, &path, &theme, open, opening, |ui| {
                width = ui.clip_rect().width();
            });
            widths.push(width);
        });
        widths
    }

    /// The right panel's strip, a point in the open panel past it, and
    /// one in the middle.
    const ON_STRIP: egui::Pos2 = egui::pos2(390.0, 450.0);
    const IN_PANEL: egui::Pos2 = egui::pos2(200.0, 450.0);
    const IN_MIDDLE: egui::Pos2 = egui::pos2(20.0, 450.0);

    /// `frames` frames with the pointer at `at`, pressed in the first
    /// where `press` says.
    fn rest(at: egui::Pos2, frames: usize, press: bool) -> Vec<(Option<egui::Pos2>, bool)> {
        (0..frames)
            .map(|frame| (Some(at), press && frame == 0))
            .collect()
    }

    /// `frames` frames with the pointer out of the window.
    fn away(frames: usize) -> Vec<(Option<egui::Pos2>, bool)> {
        vec![(None, false); frames]
    }

    /// Only the strip shows, which holds nothing of the panel's.
    fn is_strip(width: f32) -> bool {
        width == 0.0
    }

    fn is_open(width: f32) -> bool {
        (width - 340.0).abs() <= 1.0
    }

    /// With Open panels on hover, resting the pointer on a closed
    /// panel's strip for half a second slides it out, and it
    /// slides back once the pointer leaves it; it stays closed in the
    /// settings (`layout.md`).
    #[test]
    fn a_closed_panel_peeks_out_while_the_pointer_rests_on_its_strip() {
        let mut open = false;
        let frames = [
            rest(IN_MIDDLE, 3, false),
            rest(ON_STRIP, 60, false),
            rest(IN_PANEL, 10, false),
            rest(IN_MIDDLE, 30, false),
        ]
        .concat();
        let widths = peek_widths(PanelOpening::Hover, &mut open, &frames);
        assert!(widths[..3].iter().copied().all(is_strip), "{widths:?}");
        assert!(
            widths[3..33].iter().copied().all(is_strip),
            "still closed before half a second: {widths:?}"
        );
        assert!(is_open(widths[62]), "out on the strip: {widths:?}");
        assert!(is_open(widths[72]), "out while in it: {widths:?}");
        assert!(is_strip(widths[102]), "back once it leaves: {widths:?}");
        assert!(!open, "never opened in the settings");
    }

    /// Resting on a closed panel's strip for less than half a
    /// second, then leaving it, leaves the panel closed (`layout.md`).
    #[test]
    fn a_short_rest_on_a_strip_leaves_the_panel_closed() {
        let mut open = false;
        let frames = [
            rest(IN_MIDDLE, 3, false),
            rest(ON_STRIP, 10, false),
            rest(IN_MIDDLE, 30, false),
        ]
        .concat();
        let widths = peek_widths(PanelOpening::Hover, &mut open, &frames);
        assert!(
            widths.iter().copied().all(is_strip),
            "a short rest leaves it closed: {widths:?}"
        );
        assert!(!open, "never opened in the settings");
    }

    /// A panel that peeks out stays out while the pointer is out of the
    /// window, and back in it, slides back once the pointer is beside
    /// it (`layout.md`).
    #[test]
    fn a_peeking_panel_waits_while_the_pointer_is_out_of_the_window() {
        let mut open = false;
        let frames = [
            rest(ON_STRIP, 60, false),
            away(30),
            rest(IN_PANEL, 10, false),
            away(10),
            rest(IN_MIDDLE, 30, false),
        ]
        .concat();
        let widths = peek_widths(PanelOpening::Hover, &mut open, &frames);
        assert!(
            is_open(widths[89]),
            "out while the pointer is away: {widths:?}"
        );
        assert!(
            is_open(widths[99]),
            "and when it comes back in it: {widths:?}"
        );
        assert!(is_open(widths[109]), "away again: {widths:?}");
        assert!(
            is_strip(widths[139]),
            "back beside it, it slides back: {widths:?}"
        );
        assert!(!open, "never opened in the settings");
    }

    /// A pointer that leaves the window by a closed panel's side, too
    /// quick to rest on its strip, slides the panel out after half
    /// a second; leaving the other way does not (`layout.md`).
    #[test]
    fn a_pointer_leaving_by_a_panels_side_slides_it_out() {
        let near = egui::pos2(340.0, 450.0);
        let mut open = false;
        let frames = [rest(IN_PANEL, 3, false), rest(near, 1, false), away(60)].concat();
        let widths = peek_widths(PanelOpening::Hover, &mut open, &frames);
        assert!(is_strip(widths[3]), "{widths:?}");
        assert!(
            widths[4..34].iter().copied().all(is_strip),
            "still closed before half a second: {widths:?}"
        );
        assert!(
            is_open(widths[63]),
            "it left by the panel's side: {widths:?}"
        );
        let frames = [rest(near, 3, false), rest(IN_PANEL, 1, false), away(60)].concat();
        let widths = peek_widths(PanelOpening::Hover, &mut open, &frames);
        assert!(
            widths.iter().copied().all(is_strip),
            "it left the other way: {widths:?}"
        );
        assert!(!open, "never opened in the settings");
    }

    /// Leaving the window by a closed panel's side and coming back
    /// beside it before half a second leaves the panel closed
    /// (`layout.md`).
    #[test]
    fn coming_back_before_the_hover_delay_leaves_the_panel_closed() {
        let near = egui::pos2(340.0, 450.0);
        let mut open = false;
        let frames = [
            rest(IN_PANEL, 3, false),
            rest(near, 1, false),
            away(8),
            rest(IN_MIDDLE, 30, false),
        ]
        .concat();
        let widths = peek_widths(PanelOpening::Hover, &mut open, &frames);
        assert!(
            widths.iter().copied().all(is_strip),
            "coming back early leaves it closed: {widths:?}"
        );
        assert!(!open, "never opened in the settings");
    }

    /// A click in a panel that peeks out opens it: it stays out when
    /// the pointer leaves, until a click beside it (`layout.md`).
    #[test]
    fn a_click_in_a_peeking_panel_keeps_it_open() {
        let mut open = false;
        let frames = [
            rest(ON_STRIP, 60, false),
            rest(IN_PANEL, 2, true),
            rest(IN_MIDDLE, 30, false),
        ]
        .concat();
        let widths = peek_widths(PanelOpening::Hover, &mut open, &frames);
        assert!(open, "the click opened it: {widths:?}");
        assert!(is_open(widths[91]), "it stays out: {widths:?}");
        let frames = [rest(IN_MIDDLE, 3, false), rest(IN_MIDDLE, 30, true)].concat();
        let widths = peek_widths(PanelOpening::Hover, &mut open, &frames);
        assert!(!open, "the click beside it closed it");
        assert!(is_strip(widths[32]), "{widths:?}");
    }

    /// A panel that closes with the pointer where its strip is stays
    /// closed until the pointer has left the strip (`layout.md`).
    #[test]
    fn a_panel_closed_under_the_pointer_stays_closed_until_it_leaves() {
        let mut open = true;
        let frames = [
            rest(IN_MIDDLE, 30, false),
            rest(IN_MIDDLE, 2, true),
            rest(ON_STRIP, 60, false),
            rest(IN_MIDDLE, 3, false),
            rest(ON_STRIP, 60, false),
        ]
        .concat();
        let widths = peek_widths(PanelOpening::Hover, &mut open, &frames);
        assert!(!open, "the click closed it");
        assert!(is_strip(widths[91]), "{widths:?}");
        assert!(is_open(widths[154]), "{widths:?}");
    }

    /// With Open panels on hover off, resting on the strip does nothing,
    /// and a click or tap on it opens the panel (`layout.md`).
    #[test]
    fn with_hover_off_a_click_on_the_strip_opens_the_panel() {
        let mut open = false;
        let widths = peek_widths(PanelOpening::Click, &mut open, &rest(ON_STRIP, 60, false));
        assert!(widths.iter().copied().all(is_strip), "{widths:?}");
        assert!(!open);
        let frames = [rest(ON_STRIP, 3, false), rest(ON_STRIP, 60, true)].concat();
        let widths = peek_widths(PanelOpening::Click, &mut open, &frames);
        assert!(open, "the click opened it");
        assert!(is_open(widths[62]), "{widths:?}");
    }

    /// A strip is a fiftieth of the window, but never narrower than an
    /// icon (`layout.md`).
    #[test]
    fn a_strip_is_a_fiftieth_of_the_window_and_holds_an_icon() {
        let icon = sqyre_theme::Size::Icon.points();
        assert_eq!(strip_width(400.0), icon);
        assert_eq!(strip_width(3000.0), 60.0);
    }

    /// The glyphs the closed right panel with `strip` paints on its strip,
    /// top first, and their colours.
    fn strip_glyphs(strip: &StripFace) -> Vec<(String, egui::Color32)> {
        let ctx = egui::Context::default();
        let theme = sqyre_theme::Theme::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1600.0, 900.0),
            )),
            ..Default::default()
        };
        let side = Side {
            theme: &theme,
            opening: PanelOpening::Hover,
            strip,
        };
        let mut output = ctx.run_ui(input, |ui| {
            show_side(ui, &side, &mut false, |_| {});
        });
        output.textures_delta.clear();
        let mut glyphs: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|clipped| {
                let egui::Shape::Text(text) = &clipped.shape else {
                    return None;
                };
                let on_strip = text.pos.x > 1600.0 - strip_width(1600.0);
                on_strip.then(|| {
                    (
                        text.pos.y,
                        text.galley.text().to_owned(),
                        text.fallback_color,
                    )
                })
            })
            .collect();
        glyphs.sort_by(|a, b| a.0.total_cmp(&b.0));
        glyphs
            .into_iter()
            .map(|(_, text, colour)| (text, colour))
            .collect()
    }

    /// The closed right panel's strip shows the mark of the worst of its
    /// problems at the top, red for an error, orange for a warning, nothing
    /// with none, and its picture under it (`layout.md`).
    #[test]
    fn a_strip_shows_its_panels_picture_and_worst_mark() {
        let tag = crate::widgets::icon::glyph::TAG;
        let warning = crate::widgets::icon::glyph::WARNING.to_owned();
        let at = Path::root();
        let strip = |mark| StripFace {
            picture: widgets::RowIcon::from(tag),
            mark,
        };
        let shown = |strip: &StripFace| -> Vec<String> {
            strip_glyphs(strip)
                .into_iter()
                .map(|(text, _)| text)
                .collect()
        };
        assert_eq!(shown(&strip(None)), [tag]);
        let worst = crate::ProblemMark::merged([
            crate::ProblemMark::warning(at.clone(), "slow"),
            crate::ProblemMark::error(at.clone(), "broken"),
        ]);
        let glyphs = strip_glyphs(&strip(worst));
        assert_eq!(
            glyphs
                .iter()
                .map(|(text, _)| text.clone())
                .collect::<Vec<_>>(),
            [&warning, tag]
        );
        let theme = sqyre_theme::Theme::default();
        let red = egui::Context::default()
            .global_style()
            .visuals
            .error_fg_color;
        assert_eq!(glyphs[0].1, red, "the error outranks the warning");
        let orange = strip_glyphs(&strip(Some(crate::ProblemMark::warning(at, "slow"))));
        assert_eq!(orange[0].1, to_egui_color(theme.palette().warning));
    }

    /// The left bar is 1.5 percent of the window, or a highlighted icon's width
    /// and its margins where that is more, and dragging its edge changes nothing (`layout.md`).
    #[test]
    fn the_left_bar_keeps_its_width() {
        for (window, width) in [(4000.0, 60.0), (3000.0, 45.0), (800.0, 40.0)] {
            let ctx = egui::Context::default();
            for frames in [vec![vec![]; 3], drag(width, 300.0)] {
                let [left, ..] = panel_widths(&ctx, window, 0.0, false, frames);
                assert_eq!(left.round(), width, "of {window}");
            }
        }
    }

    /// The right panel is 5 to 40 percent of a wide window and stands over
    /// the middle, which has what the bar and the strip leave (`layout.md`).
    #[test]
    fn the_right_panel_keeps_to_its_share_of_the_window() {
        let ctx = egui::Context::default();
        let widths = |frames| panel_widths(&ctx, 2000.0, 0.0, true, frames).map(f32::round);
        let middle = 2000.0 - 40.0 - strip_width(2000.0);
        assert_eq!(widths(vec![vec![]; 3]), [40.0, middle, 300.0]);
        assert_eq!(widths(drag(1700.0, 10.0)), [40.0, middle, 800.0]);
        assert_eq!(widths(drag(1200.0, 1950.0)), [40.0, middle, 100.0]);
    }

    /// What a side panel holds never sets its width (`layout.md`).
    #[test]
    fn contents_too_wide_for_a_side_panel_leave_its_width_alone() {
        let ctx = egui::Context::default();
        let widths = [10.0, 10.0, 3000.0, 3000.0, 3000.0, 10.0]
            .map(|content| panel_widths(&ctx, 2000.0, content, true, vec![vec![]]));
        assert!(widths.iter().all(|width| *width == widths[0]), "{widths:?}");
    }

    #[test]
    fn place_title_uses_last_named_segment() {
        let p = Path::named("macros").child(Segment::Field("blur"));
        assert_eq!(place_title(&p), "blur");
        assert_eq!(place_title(&Path::root()), "Details");
    }
}
