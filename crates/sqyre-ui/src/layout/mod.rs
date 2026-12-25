#![deny(clippy::wildcard_enum_match_arm)]

//! Panel placement (I15 depth → place): the only module that names
//! egui panels. This is a thin match over egui's native panels —
//! top (the toolbar), left, right, then the centre panel last —
//! with no machinery of our own around them. The `View` derive emits a view's placed fields in that
//! order, so panels show from the root `Ui` panel-safely whatever
//! the declaration order; egui's own panel state does the rest.

use crate::intent::Place;
use crate::path::{Path, Segment};
use crate::surface;
use sqyre_theme::Size;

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

/// How much of a form's width a field takes (`layout.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldSpan {
    /// This many columns, beside the small fields around it.
    Columns(usize),
    /// The whole row.
    Row,
}

impl FieldSpan {
    /// The columns that hold `width`.
    pub(crate) fn holding(ui: &egui::Ui, width: f32) -> Self {
        let gap = ui.spacing().item_spacing.x;
        let step = sqyre_theme::Size::FieldColumn.points() + gap;
        Self::Columns(((width + gap) / step).ceil() as usize)
    }
}

/// Marks the `Ui` of a field on columns, which its pair fills.
const FILLED: &str = "sqyre-filled-columns";

/// The width a control in a field's pair stretches to: all that is
/// left of the pair when the field fills its columns (`layout.md`),
/// else none, so the control is as wide as what it shows.
pub(crate) fn fill_width(ui: &egui::Ui) -> f32 {
    if ui.stack().iter().any(|level| level.tags().contains(FILLED)) {
        ui.available_width()
    } else {
        0.0
    }
}

/// The columns a section's fields stand on (`layout.md`). Their
/// width is the theme's and their number the container's, neither
/// from what the fields hold, so typing in one never moves another.
pub(crate) struct FieldColumns {
    left: f32,
    /// The top of the row being filled.
    top: f32,
    /// From one column's left edge to the next one's.
    step: f32,
    gap: f32,
    count: usize,
    /// The first free column of the row being filled.
    next: usize,
}

impl FieldColumns {
    pub(crate) fn new(ui: &egui::Ui) -> Self {
        let room = ui.available_rect_before_wrap();
        let column = sqyre_theme::Size::FieldColumn.points();
        let gap = ui.spacing().item_spacing.x;
        Self {
            left: room.left(),
            top: room.top(),
            step: column + gap,
            gap,
            count: crate::widgets::icon_grid::columns(room.width(), column, gap),
            next: 0,
        }
    }

    /// Show a field in its place: on the next columns that hold it, or
    /// on a row of its own. The fields of one entry of a rows block
    /// follow each other along that entry's line instead.
    pub(crate) fn place<R>(
        &mut self,
        ui: &mut egui::Ui,
        span: FieldSpan,
        add: impl FnOnce(&mut egui::Ui) -> R,
    ) -> R {
        if ui.layout().is_horizontal() {
            return add(ui);
        }
        let mut place = ui.available_rect_before_wrap();
        let taken = match span {
            FieldSpan::Columns(columns) => columns,
            FieldSpan::Row => self.count,
        };
        if self.next + taken > self.count {
            self.next = 0;
        }
        if self.next == 0 {
            self.top = place.top();
        }
        place.min = egui::pos2(self.left + self.step * self.next as f32, self.top);
        self.next += taken;
        let mut info = egui::UiStackInfo::default();
        if let FieldSpan::Columns(_) = span {
            let columns = self.step * taken as f32 - self.gap;
            place.set_width(columns.min(place.width()));
            info = info.with_tag(FILLED);
        }
        let builder = egui::UiBuilder::new()
            .max_rect(place)
            .layout(egui::Layout::top_down(egui::Align::Min))
            .ui_stack_info(info);
        ui.scope_builder(builder, add).inner
    }
}

/// Show `contents` in the container `place` picks. Only a side panel
/// reads `open`, and egui clears it when the panel's edge is double
/// clicked or dragged shut. `right_open` is whether the right panel
/// shows, for the room the left one, placed before it, leaves it.
#[expect(
    clippy::disallowed_methods,
    reason = "renderer-owned panel placement (layout is a permitted site)"
)]
pub(crate) fn show_place(
    ui: &mut egui::Ui,
    place: Place,
    path: &Path,
    open: &mut bool,
    right_open: bool,
    contents: impl FnOnce(&mut egui::Ui),
) {
    match place {
        Place::Toolbar => {
            egui::Panel::top(ui.make_persistent_id("sqyre-toolbar")).show(ui, contents);
        }
        Place::Left => {
            let right = right_open.then(|| right_panel_width(ui));
            side_panel(
                ui,
                egui::Panel::left(ui.make_persistent_id("sqyre-left")),
                side_panel_cap(ui.available_width(), right),
                open,
                contents,
            );
        }
        Place::Right => side_panel(
            ui,
            egui::Panel::right(right_panel_salt(ui)),
            side_panel_cap(ui.available_width(), None),
            open,
            contents,
        ),
        Place::Center => {
            // The side panels' frame, so the three panels' heads and
            // feet stand on the same lines (`layout.md`).
            egui::CentralPanel::default()
                .frame(egui::Frame::side_top_panel(ui.style()))
                .show(ui, contents);
        }
        Place::Window => {
            let title = place_title(path);
            let id = ui.make_persistent_id(path);
            surface::Surface::window(id, &title).show(ui, contents);
        }
    }
}

fn right_panel_salt(ui: &egui::Ui) -> egui::Id {
    ui.make_persistent_id("sqyre-right")
}

/// The width egui remembers for the right panel, or the narrowest
/// one before it has first shown.
fn right_panel_width(ui: &egui::Ui) -> f32 {
    // egui keys a panel's state by its salt in the `Ui` it shows in.
    let id = ui
        .scope_id()
        .with_salt(egui::IdSalt::new(right_panel_salt(ui)));
    egui::PanelState::load(ui.ctx(), id).map_or(Size::SidePanelMin.points(), |state| state.size().x)
}

/// The widest a side panel gets in `available`, so the centre keeps
/// its least width (`layout.md`). `other` is the width of the open
/// side panel still to be placed: it keeps that width while this one
/// has its own least width, and half the room once there is not
/// enough for both.
fn side_panel_cap(available: f32, other: Option<f32>) -> f32 {
    let room = (available - Size::CenterPanelMin.points()).max(0.0);
    match other {
        Some(other) => (room - other).max(Size::SidePanelMin.points().min(room / 2.0)),
        None => room,
    }
}

fn side_panel(
    ui: &mut egui::Ui,
    panel: egui::Panel,
    cap: f32,
    open: &mut bool,
    contents: impl FnOnce(&mut egui::Ui),
) {
    // Sizing is egui's: its default width and persisted panel state
    // decide, up to the cap that keeps the centre in view. A cap under
    // the least width lowers that too, so it goes last. Neither side
    // panel scrolls as a whole: each view owns its scrolling (a
    // list's virtual rows, a form's scroll area) above its pinned
    // foot via [`foot`], so navigation and form actions stay
    // visible (`layout.md`).
    let panel = panel.min_size(Size::SidePanelMin.points()).max_size(cap);
    panel.show_collapsible(ui, open, |ui| {
        // egui remembers a panel at its content's width, so content
        // narrower than the panel would shrink it.
        ui.take_available_width();
        contents(ui);
    });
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
    let mut frame = egui::Frame::side_top_panel(ui.style());
    frame.inner_margin.left = 0;
    frame.inner_margin.right = 0;
    let strip = egui::Panel::bottom(*id)
        .frame(frame)
        .show_separator_line(false)
        .show(ui, contents)
        .response
        .rect;
    let padding = ui
        .stack()
        .iter()
        .find(|level| level.kind() == Some(egui::UiKind::Frame))
        .map_or(egui::Margin::ZERO, |level| level.frame().inner_margin);
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    ui.painter().hline(
        (strip.left() - padding.leftf())..=(strip.right() + padding.rightf()),
        strip.top() + stroke.width / 2.0,
        stroke,
    );
}

/// A window's title from its path's last named segment.
fn place_title(path: &Path) -> String {
    match path.segments().last() {
        Some(Segment::Named(name) | Segment::Field(name)) => (*name).to_string(),
        _ => "Details".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The feet of the left, centre and right panels are one band
    /// (`layout.md`): one separator height, each line reaching the
    /// panel edges, so together they cross the whole window.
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
                    show_place(ui, place, &Path::root(), &mut true, true, |ui| {
                        // A view's node nests its own `Ui` in the panel's.
                        ui.push_id("node", |ui| {
                            foot(ui, &ui.make_persistent_id(name), |ui| {
                                centred_row(ui, |ui| ui.label(name));
                            });
                        });
                    });
                }
            });
            output.textures_delta.clear();
        }
        let mut lines: Vec<(egui::Rangef, f32)> = output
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
        lines.sort_by(|a, b| a.0.min.total_cmp(&b.0.min));
        let [left, centre, right] = lines[..] else {
            panic!("one separator per foot: {lines:?}");
        };
        assert_eq!(left.1, centre.1, "left and centre feet: {lines:?}");
        assert_eq!(right.1, centre.1, "right and centre feet: {lines:?}");
        // A side panel keeps its own vertical separator's width free.
        let close = |a: f32, b: f32| (a - b).abs() <= 1.0;
        assert!(close(left.0.min, screen.left()), "{lines:?}");
        assert!(close(left.0.max, centre.0.min), "{lines:?}");
        assert!(close(centre.0.max, right.0.min), "{lines:?}");
        assert!(close(right.0.max, screen.right()), "{lines:?}");
    }

    /// The widths of the left, centre and right panels after `frames`
    /// of a `window` points wide window, each with its own events.
    fn panel_widths(
        ctx: &egui::Context,
        window: f32,
        right_open: bool,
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
                for (place, slot) in [(Place::Left, 0), (Place::Right, 2), (Place::Center, 1)] {
                    let mut open = place != Place::Right || right_open;
                    show_place(ui, place, &Path::root(), &mut open, right_open, |ui| {
                        // A panel clips its contents to its own rect.
                        widths[slot] = ui.clip_rect().width();
                    });
                }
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

    /// The side panels never cover the centre (`layout.md`): a drag
    /// stops where the centre is at its least width, and leaves the
    /// other panel's width alone.
    #[test]
    fn side_panels_leave_the_centre_its_least_width() {
        let close = |a: f32, b: f32| (a - b).abs() <= 1.0;
        let least = Size::CenterPanelMin.points();
        let settle = || vec![vec![]; 3];

        let ctx = egui::Context::default();
        let [left, _, right] = panel_widths(&ctx, 900.0, true, settle());
        let dragged = panel_widths(&ctx, 900.0, true, drag(left, 880.0));
        assert!(close(dragged[1], least), "left dragged: {dragged:?}");
        assert!(close(dragged[2], right), "right keeps {right}: {dragged:?}");

        let ctx = egui::Context::default();
        let [left, _, right] = panel_widths(&ctx, 900.0, true, settle());
        let dragged = panel_widths(&ctx, 900.0, true, drag(900.0 - right, 20.0));
        assert!(close(dragged[1], least), "right dragged: {dragged:?}");
        assert!(close(dragged[0], left), "left keeps {left}: {dragged:?}");

        // A narrower window takes the room from the side panels, past
        // their own least width when it has to.
        for window in [600.0, 400.0] {
            let shrunk = panel_widths(&ctx, window, true, settle());
            assert!(close(shrunk[1], least), "{window} wide: {shrunk:?}");
            assert!(shrunk[0] > 0.0 && shrunk[2] > 0.0, "{window}: {shrunk:?}");
        }

        // A closed right panel holds no room back.
        let ctx = egui::Context::default();
        let [left, ..] = panel_widths(&ctx, 900.0, false, settle());
        let dragged = panel_widths(&ctx, 900.0, false, drag(left, 880.0));
        assert!(
            close(dragged[0], 900.0 - least),
            "right closed: {dragged:?}"
        );
    }

    #[test]
    fn place_title_uses_last_named_segment() {
        let p = Path::named("macros").child(Segment::Field("blur"));
        assert_eq!(place_title(&p), "blur");
        assert_eq!(place_title(&Path::root()), "Details");
    }
}
