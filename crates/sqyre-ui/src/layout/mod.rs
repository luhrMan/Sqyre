#![deny(clippy::wildcard_enum_match_arm)]

//! Panel placement (I15 depth → place): the only module that names
//! egui panels. The toolbar is egui's top panel; a side panel slides
//! over the middle (`layout.md`); the centre panel last has the rest.
//! The `View` derive emits a view's placed fields in that
//! order, so panels show from the root `Ui` panel-safely whatever
//! the declaration order; egui's own panel state does the rest.

use crate::intent::Place;
use crate::path::{Path, Segment};
use crate::shell::to_egui_color;
use crate::surface;
use crate::widgets::drawn::{Pen, Points};
use crate::widgets::temp::{set_temp_state, temp_state};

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
        Pen::new(ui.painter()).rect_filled(window, Points::measured(0.0), ui.visuals().panel_fill);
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
    Pen::new(ui.painter()).rect_filled(above, Points::measured(0.0), ui.visuals().panel_fill);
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
fn upright(ctx: &egui::Context) -> bool {
    let window = ctx.viewport_rect();
    window.height() > window.width()
}

/// Show `contents` in the container `place` picks. Only a side panel
/// reads `open`, and egui clears it when the panel's edge is double
/// clicked or dragged shut.
#[expect(
    clippy::disallowed_methods,
    reason = "renderer-owned panel placement (layout is a permitted site)"
)]
pub(crate) fn show_place(
    ui: &mut egui::Ui,
    place: Place,
    path: &Path,
    theme: &sqyre_theme::Theme,
    open: &mut bool,
    contents: impl FnOnce(&mut egui::Ui),
) {
    match place {
        Place::Toolbar => {
            egui::Panel::top(ui.make_persistent_id("sqyre-toolbar"))
                .frame(panel_frame(ui))
                .show(ui, contents);
        }
        Place::Left => {
            let side = egui::Panel::left;
            side_panel(ui, "sqyre-left", side, None, theme, open, contents);
        }
        Place::Right => {
            let (side, first) = (egui::Panel::right, Some(sqyre_theme::Size::FormPanel));
            side_panel(ui, "sqyre-right", side, first, theme, open, contents);
        }
        Place::Center => {
            // The side panels' frame, so the three panels' heads and
            // feet stand on the same lines (`layout.md`).
            egui::CentralPanel::default()
                .frame(panel_frame(ui))
                .show(ui, contents);
        }
        Place::Window => {
            let title = place_title(path);
            let id = ui.make_persistent_id(path);
            surface::Surface::window(id, &title).show(ui, contents);
        }
    }
}

/// The left or right panel, a [`drawer`] over the middle.
fn side_panel(
    ui: &mut egui::Ui,
    name: &str,
    side: fn(egui::Id) -> egui::Panel,
    first: Option<sqyre_theme::Size>,
    theme: &sqyre_theme::Theme,
    open: &mut bool,
    contents: impl FnOnce(&mut egui::Ui),
) {
    let id = ui.make_persistent_id(name);
    drawer(ui, id, side, first, theme, open, contents);
}

/// A side panel's `contents`, under `id` whether the window is upright
/// or wide, so what is typed in keeps the keyboard when the window
/// turns (`layout.md`).
fn side_contents(ui: &mut egui::Ui, id: egui::Id, contents: impl FnOnce(&mut egui::Ui)) {
    // egui remembers a panel at its content's width. The contents get
    // a `Ui` of their own that the panel does not measure, so only
    // the user sets its width (`layout.md`).
    ui.take_available_width();
    let room = ui.available_rect_before_wrap();
    let builder = egui::UiBuilder::new().max_rect(room).scope_id(id);
    contents(&mut ui.new_child(builder));
}

/// How much of the window's width a [`drawer`] takes when the window
/// is taller than it is wide.
const DRAWER_SHARE: f32 = 0.85;

/// The least and most of the window's width a side panel takes on any
/// other window (`layout.md`).
const PANEL_SHARE_MIN: f32 = 0.15;
const PANEL_SHARE_MAX: f32 = 0.4;

/// A side panel over the middle (`layout.md`). The rest of the middle
/// is dimmed, and a click or tap there closes the panel.
fn drawer(
    ui: &mut egui::Ui,
    id: egui::Id,
    side: fn(egui::Id) -> egui::Panel,
    first: Option<sqyre_theme::Size>,
    theme: &sqyre_theme::Theme,
    open: &mut bool,
    contents: impl FnOnce(&mut egui::Ui),
) {
    let page = ui.available_rect_before_wrap();
    // Still the page's own order, so menus, windows and prompts stand
    // above it, but over the panels.
    let layer = egui::LayerId::new(egui::Order::Background, id.with("layer"));
    let builder = egui::UiBuilder::new()
        .id_salt("drawer")
        .layer_id(layer)
        .max_rect(page);
    let mut over = ui.new_child(builder);
    // Sizing is egui's on a wide window: the panel's `first` width
    // (else egui's default) and persisted panel state decide, within
    // 15 to 40 percent of the window. Neither side panel scrolls as a
    // whole: each view owns its scrolling (a list's virtual rows, a
    // form's scroll area) above its pinned foot via [`foot`], so
    // navigation and form actions stay visible (`layout.md`).
    let mut panel = side(id).frame(panel_frame(ui));
    if upright(ui.ctx()) {
        panel = panel
            .exact_size(page.width() * DRAWER_SHARE)
            .resizable(false);
    } else {
        let window = page.width();
        if let Some(first) = first {
            panel = panel.default_size(first.points());
        }
        panel = panel.size_range(window * PANEL_SHARE_MIN..=window * PANEL_SHARE_MAX);
    }
    let shown = panel.show_collapsible(&mut over, open, |ui| side_contents(ui, id, contents));
    if shown.is_none() {
        // Closed, there is no layer to catch what is meant for the middle.
        return;
    }
    ui.memory_mut(|memory| {
        let state = egui::AreaState {
            pivot_pos: Some(page.min),
            size: Some(page.size()),
            ..Default::default()
        };
        memory.areas_mut().set_state(layer, state);
        memory.areas_mut().move_to_top(layer);
    });
    // What the panel left, down to the window's edge. It dims as the
    // panel slides in.
    let beside = over.available_rect_before_wrap();
    let current = (page.width() - beside.width()).max(0.0);
    let span = if upright(ui.ctx()) {
        page.width() * DRAWER_SHARE
    } else {
        current.max(page.width() * PANEL_SHARE_MIN)
    };
    let slid = (current / span).clamp(0.0, 1.0);
    let dim = to_egui_color(theme.palette().scrim).gamma_multiply(slid);
    Pen::new(over.painter()).rect_filled(beside, Points::measured(0.0), dim);
    // Leave the resize edge free on a wide window, so a drag or a
    // double click there still belongs to the panel (`shell.md`).
    let mut hit = beside;
    if !upright(ui.ctx()) {
        let grab = over.style().interaction.resize_grab_radius_side;
        if beside.min.x > page.min.x {
            hit.min.x += grab;
        } else {
            hit.max.x -= grab;
        }
    }
    let tapped = over.interact(hit, id.with("beside"), egui::Sense::click());
    if tapped.clicked() {
        *open = false;
    }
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
        assert!(
            spans
                .iter()
                .any(|span| close(span.min, screen.left()) && close(span.max, screen.right())),
            "the centre foot crosses the window: {lines:?}"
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
    /// whether each side panel shows: one at a time, as the page has
    /// them (`layout.md`).
    fn panel_widths(
        ctx: &egui::Context,
        window: f32,
        content: f32,
        open: [bool; 2],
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
                let mut left = open[0];
                let mut right = open[1];
                for (place, slot, shown) in
                    [(Place::Left, 0, &mut left), (Place::Right, 2, &mut right)]
                {
                    show_place(
                        ui,
                        place,
                        &Path::root(),
                        &sqyre_theme::Theme::default(),
                        shown,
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
                    show_place(ui, side, &Path::root(), &theme, &mut true, |ui| {
                        let field =
                            crate::widgets::singleline_response(ui, "Name", &mut String::new());
                        if frame == 0 {
                            field.request_focus();
                        }
                        typed_in = field.has_focus();
                    });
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
                show_place(ui, Place::Left, &Path::root(), &theme, &mut open, |ui| {
                    width = ui.clip_rect().width();
                });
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

    /// Each side panel stays within 15 and 40 percent of a wide window
    /// (`layout.md`). The middle keeps the whole width under them.
    #[test]
    fn side_panels_keep_to_their_share_of_the_window() {
        let shares = |ctx: &egui::Context, window: f32, open: [bool; 2], frames| {
            panel_widths(ctx, window, 0.0, open, frames)
                .map(|width| (width / window * 100.0).round())
        };
        let left = egui::Context::default();
        let settle = || vec![vec![]; 3];
        assert_eq!(
            shares(&left, 2000.0, [true, false], settle()),
            [15.0, 100.0, 0.0]
        );
        assert_eq!(
            shares(&left, 2000.0, [true, false], drag(300.0, 1990.0)),
            [40.0, 100.0, 0.0]
        );
        let right = egui::Context::default();
        assert_eq!(
            shares(&right, 2000.0, [false, true], settle()),
            [0.0, 100.0, 15.0]
        );
        assert_eq!(
            shares(&right, 2000.0, [false, true], drag(1700.0, 10.0)),
            [0.0, 100.0, 40.0]
        );
        let narrow = egui::Context::default();
        let shares_narrow = shares(&narrow, 800.0, [true, false], settle());
        assert!(
            (15.0..=40.0).contains(&shares_narrow[0]),
            "{shares_narrow:?}"
        );
        assert_eq!(shares_narrow[1], 100.0);
    }

    /// What a side panel holds never sets its width (`layout.md`).
    #[test]
    fn contents_too_wide_for_a_side_panel_leave_its_width_alone() {
        let ctx = egui::Context::default();
        let widths = [10.0, 10.0, 3000.0, 3000.0, 3000.0, 10.0]
            .map(|content| panel_widths(&ctx, 2000.0, content, [true, false], vec![vec![]]));
        assert!(widths.iter().all(|width| *width == widths[0]), "{widths:?}");
    }

    #[test]
    fn place_title_uses_last_named_segment() {
        let p = Path::named("macros").child(Segment::Field("blur"));
        assert_eq!(place_title(&p), "blur");
        assert_eq!(place_title(&Path::root()), "Details");
    }
}
