//! The sideways swipe that brings the right panel out and puts it back under
//! the finger (`layout.md`). [`watch`] tells a swipe from any other touch
//! once a frame, and the panel asks [`follow`] how far out it stands.

use crate::surface;
use crate::widgets::temp::{set_temp_state, temp_state};
use crate::Repaint;

/// How far a finger goes before it is a swipe or something else, in points.
/// Farther than egui's end of a tap, so the way it goes is clear.
const START: f32 = 10.0;

/// How many times farther sideways than up or down a swipe goes.
const SIDEWAYS: f32 = 1.5;

/// How fast a finger is let go, in points a second, for its direction and
/// not its place to say where the panel goes.
const FLING: f32 = 300.0;

/// What the finger does to the right panel.
#[derive(Clone, Copy, Debug, Default)]
enum Swipe {
    #[default]
    None,
    /// The touch is something else until the finger is lifted.
    Refused,
    /// The panel follows the finger.
    Held(Held),
    /// The finger was lifted in this frame, at this speed along x.
    LetGo(Held, f32),
    /// The panel goes the rest of its way, out or back.
    Settling { out: bool },
}

/// A finger that moves the panel.
#[derive(Clone, Copy, Debug)]
struct Held {
    was_out: bool,
    /// The x where the swipe began, and where the finger is.
    from: f32,
    at: f32,
}

impl Held {
    /// How much of the way out a panel that goes `span` points is.
    fn share(&self, span: f32) -> f32 {
        let start = if self.was_out { 1.0 } else { 0.0 };
        let moved = self.from - self.at;
        (start + moved / span.max(1.0)).clamp(0.0, 1.0)
    }
}

/// How the panel stands in this frame.
#[derive(Clone, Copy, Debug)]
pub(super) enum Swiped {
    /// As it is without a swipe.
    No,
    /// This share of its way out.
    At(f32),
    /// The swipe ended: open or closed, with nothing left to slide.
    Done,
}

fn key() -> egui::Id {
    egui::Id::unique("sqyre-panel-swipe")
}

/// Watch this frame's finger, before the panel, which is `open` or not, is
/// shown.
pub(crate) fn watch(ctx: &egui::Context, open: bool) {
    let was: Swipe = temp_state(ctx, key());
    let (touched, several, origin, at, speed) = ctx.input(|i| {
        (
            i.any_touches(),
            i.multi_touch().is_some(),
            i.pointer.press_origin(),
            i.pointer.latest_pos(),
            i.pointer.velocity().x,
        )
    });
    let now = match was {
        Swipe::Held(held) if touched => Swipe::Held(Held {
            at: at.map_or(held.at, |at| at.x),
            ..held
        }),
        Swipe::Held(held) => Swipe::LetGo(held, speed),
        Swipe::Refused if touched => Swipe::Refused,
        // The panel did not take the last one.
        Swipe::Refused | Swipe::LetGo(..) => Swipe::None,
        // A tree takes a drag for a frame before its scroll area has it.
        Swipe::None | Swipe::Settling { .. } if ctx.drag_started_id().is_some() => {
            Repaint::Tick.apply(ctx);
            was
        }
        Swipe::None | Swipe::Settling { .. } => match (origin, at) {
            (Some(origin), Some(at)) if touched && (several || origin.distance(at) > START) => {
                let moved = at - origin;
                let sideways = !several && moved.x.abs() > moved.y.abs() * SIDEWAYS;
                // To the left it brings the panel out, to the right back.
                let moves = sideways
                    && (moved.x > 0.0) == open
                    && on_the_page(ctx, origin)
                    && free(ctx, moved.x);
                if !moves {
                    Swipe::Refused
                } else {
                    // Whatever scrolled under the finger lets go of it.
                    ctx.set_dragged_id(key());
                    Swipe::Held(Held {
                        was_out: open,
                        from: origin.x + START.copysign(moved.x),
                        at: at.x,
                    })
                }
            }
            _ => was,
        },
    };
    set_temp_state(ctx, key(), now);
}

/// Whether `pos` is on the page or its panels, with no menu, window or
/// prompt over them.
fn on_the_page(ctx: &egui::Context, pos: egui::Pos2) -> bool {
    let layer = ctx.layer_id_at(pos);
    !surface::popup_open(ctx) && layer.is_none_or(|at| at.order == egui::Order::Background)
}

/// What a scroll area has out of view at its sides.
#[derive(Clone, Copy, Debug)]
struct SidewaysRoom {
    left: bool,
    right: bool,
}

/// Remember what the scroll area of `output` has out of view at its sides,
/// for a swipe that begins on it. While it is dragged, this stays as it was
/// when the finger came down.
pub(crate) fn note_sideways_room<R>(
    ctx: &egui::Context,
    output: &egui::scroll_area::ScrollAreaOutput<R>,
) {
    // The id egui drags a scroll area's contents by.
    let id = output.id.with("area");
    if ctx.is_being_dragged(id) {
        return;
    }
    let offset = output.state.clamped_offset().x;
    let hidden = output.content_size.x - output.inner_rect.width();
    let room = SidewaysRoom {
        left: offset > 1.0,
        right: offset < hidden - 1.0,
    };
    set_temp_state(ctx, id, Some(room));
}

/// Whether what the finger came down on leaves a drag along `dx` to the
/// panel: a scroll area does when it has nothing more to show that way.
/// Anything else with a drag of its own keeps it.
fn free(ctx: &egui::Context, dx: f32) -> bool {
    let Some(id) = ctx.dragged_id() else {
        return true;
    };
    let room: Option<SidewaysRoom> = temp_state(ctx, id);
    room.is_some_and(|room| if dx > 0.0 { !room.left } else { !room.right })
}

/// How the panel, which goes `span` points on its way out, stands in this
/// frame. Lifting the finger sets `open`.
pub(super) fn follow(ctx: &egui::Context, span: f32, open: &mut bool) -> Swiped {
    let slide = key().with("slide");
    match temp_state(ctx, key()) {
        Swipe::Held(held) => Swiped::At(ctx.animate_value_with_time(slide, held.share(span), 0.0)),
        Swipe::LetGo(held, speed) => {
            let share = held.share(span);
            let out = if speed.abs() >= FLING {
                speed < 0.0
            } else {
                share >= 0.5
            };
            *open = out;
            set_temp_state(ctx, key(), Swipe::Settling { out });
            Repaint::Tick.apply(ctx);
            Swiped::At(ctx.animate_value_with_time(slide, share, 0.0))
        }
        Swipe::Settling { out } => {
            let end = if out { 1.0 } else { 0.0 };
            let time = ctx.global_style().animation_time;
            let share = ctx.animate_value_with_time(slide, end, time);
            // Opened or closed by something else, it is where that says.
            if share == end || *open != out {
                set_temp_state(ctx, key(), Swipe::None);
                Swiped::Done
            } else {
                Repaint::Tick.apply(ctx);
                Swiped::At(share)
            }
        }
        Swipe::None | Swipe::Refused => Swiped::No,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{show_bar, show_place, show_side, strip_width, Side, StripFace};
    use crate::view::PanelOpening;
    use crate::widgets;

    /// What the middle holds under the finger.
    #[derive(Clone, Copy, PartialEq)]
    enum Middle {
        Empty,
        /// Something this wide that scrolls.
        Wide(f32),
        /// Something with a drag of its own.
        Dragged,
    }

    /// A page on a phone, and a finger on it.
    struct Phone {
        ctx: egui::Context,
        size: egui::Vec2,
        middle: Middle,
        open: bool,
        frame: u32,
        /// How wide the panel showed in the last frame.
        width: f32,
        /// How much room the panel gave its contents in each frame.
        rooms: Vec<f32>,
    }

    const UPRIGHT: egui::Vec2 = egui::vec2(400.0, 900.0);

    impl Phone {
        fn new(size: egui::Vec2, middle: Middle) -> Self {
            let ctx = egui::Context::default();
            ctx.set_os(egui::os::OperatingSystem::Android);
            let mut phone = Self {
                ctx,
                size,
                middle,
                open: false,
                frame: 0,
                width: 0.0,
                rooms: Vec::new(),
            };
            phone.rest(4);
            phone
        }

        fn show(&mut self, events: Vec<egui::Event>) {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                time: Some(f64::from(self.frame) / 60.0),
                events,
                ..Default::default()
            };
            self.frame += 1;
            let theme = sqyre_theme::Theme::default();
            let strip = StripFace {
                picture: widgets::RowIcon::from(widgets::icon::glyph::TAG),
                mark: None,
            };
            let (open, middle) = (&mut self.open, self.middle);
            let rooms = &mut self.rooms;
            let mut width = 0.0;
            self.ctx
                .run_ui(input, |ui| {
                    show_bar(ui, |_| {});
                    watch(ui.ctx(), *open);
                    let side = Side {
                        theme: &theme,
                        opening: PanelOpening::Click,
                        strip: &strip,
                    };
                    show_side(ui, &side, open, |ui| {
                        rooms.push(ui.clip_rect().width());
                        let page = ui.ctx().content_rect();
                        width = ui.clip_rect().intersect(page).width();
                    });
                    let path = crate::Path::root();
                    show_place(ui, crate::intent::Room::Center, &path, |ui| match middle {
                        Middle::Empty => {}
                        Middle::Wide(width) => widgets::list::scroll_vertical(ui, |ui| {
                            ui.allocate_space(egui::vec2(width, 2000.0));
                        }),
                        Middle::Dragged => {
                            let room = ui.available_size();
                            ui.allocate_exact_size(room, egui::Sense::click_and_drag());
                        }
                    });
                })
                .textures_delta
                .clear();
            self.width = width;
        }

        fn rest(&mut self, frames: usize) {
            for _ in 0..frames {
                self.show(Vec::new());
            }
        }

        fn touch(&mut self, phase: egui::TouchPhase, pos: egui::Pos2) {
            self.show(crate::test::pointer_events(true, phase, pos));
        }

        /// A finger down at `from` that goes `by` in steps of 5 points at
        /// the most, and is still down.
        fn hold(&mut self, from: egui::Pos2, by: egui::Vec2) {
            self.touch(egui::TouchPhase::Start, from);
            let steps = (by.length() / 5.0).ceil().max(2.0);
            for step in 1..=steps as u32 {
                self.touch(egui::TouchPhase::Move, from + by * (step as f32 / steps));
            }
        }

        /// The finger of [`Self::hold`] rests, then is lifted.
        fn lift(&mut self, at: egui::Pos2) {
            self.rest(20);
            self.touch(egui::TouchPhase::End, at);
            self.rest(20);
        }

        /// A whole slow swipe along x.
        fn swipe(&mut self, from: egui::Pos2, by: f32) -> bool {
            let by = egui::vec2(by, 0.0);
            self.hold(from, by);
            self.lift(from + by);
            self.open
        }
    }

    /// Clear of the panel's edge, open or closed.
    const MIDDLE: egui::Pos2 = egui::pos2(230.0, 450.0);

    /// A swipe to the left brings the panel out and one to the right puts it
    /// back; the same way again does nothing (`layout.md`).
    #[test]
    fn a_swipe_opens_and_closes_the_right_panel() {
        for size in [UPRIGHT, UPRIGHT.yx()] {
            let mut phone = Phone::new(size, Middle::Empty);
            let from = egui::pos2(230.0, size.y / 2.0);
            assert!(!phone.swipe(from, 170.0), "nothing comes from the left");
            assert!(phone.swipe(from, -190.0), "{size:?}");
            assert!(phone.swipe(from, -190.0), "it is out");
            assert!(!phone.swipe(from, 190.0), "{size:?}");
        }
    }

    /// The panel's edge goes as far as the finger, and let go at rest the
    /// panel goes to the nearer end (`layout.md`).
    #[test]
    fn a_swiped_panel_follows_the_finger() {
        for size in [UPRIGHT, UPRIGHT.yx()] {
            let from = egui::pos2(230.0, size.y / 2.0);
            let mut phone = Phone::new(size, Middle::Empty);
            phone.hold(from, egui::vec2(-60.0, 0.0));
            let want = strip_width(size.x) + 60.0;
            assert!((phone.width - want).abs() <= START + 7.0, "{}", phone.width);
            assert!(!phone.open, "not open until the finger is lifted");
            phone.lift(from);
            assert!(!phone.open && phone.width == 0.0);
            let whole = phone.rooms[0];
            assert!(whole > 250.0, "{:?}", phone.rooms);
            let steady = phone.rooms.iter().all(|room| (room - whole).abs() <= 1.0);
            assert!(steady, "its form is laid out once: {:?}", phone.rooms);
        }
    }

    /// Let go, the panel slides the rest of its way, out or back, and never
    /// jumps (`layout.md`).
    #[test]
    fn a_panel_let_go_slides_the_rest_of_its_way() {
        for size in [UPRIGHT, UPRIGHT.yx()] {
            let mut phone = Phone::new(size, Middle::Empty);
            let from = egui::pos2(230.0, size.y / 2.0);
            let mut let_go = |by: f32| {
                let by = egui::vec2(by, 0.0);
                phone.hold(from, by);
                phone.rest(20);
                let mut seen = vec![phone.width];
                phone.touch(egui::TouchPhase::End, from + by);
                for _ in 0..30 {
                    seen.push(phone.width);
                    phone.rest(1);
                }
                seen
            };
            let back = let_go(-60.0);
            assert!(back.is_sorted_by(|a, b| a >= b), "{size:?}: {back:?}");
            assert_eq!(back[30], 0.0, "{size:?}: {back:?}");
            let out = let_go(-170.0);
            assert!(out.is_sorted(), "{size:?}: {out:?}");
            let between = |width: &f32| *width > out[0] + 1.0 && *width < out[30] - 1.0;
            assert!(out.iter().any(between), "{size:?}: {out:?}");
        }
    }

    /// A quick short swipe opens and closes the panel too (`layout.md`).
    #[test]
    fn a_flick_moves_a_panel_all_the_way() {
        let mut phone = Phone::new(UPRIGHT, Middle::Empty);
        for (by, open) in [(-50.0, true), (50.0, false)] {
            let by = egui::vec2(by, 0.0);
            phone.hold(MIDDLE, by);
            phone.touch(egui::TouchPhase::End, MIDDLE + by);
            phone.rest(20);
            assert_eq!(phone.open, open, "{by:?}");
        }
    }

    /// A tap, and a drag that goes more up or down than sideways, move no
    /// panel, whatever it does later (`layout.md`).
    #[test]
    fn a_drag_up_or_down_moves_no_panel() {
        let mut phone = Phone::new(UPRIGHT, Middle::Wide(100.0));
        phone.hold(MIDDLE, egui::vec2(-20.0, -60.0));
        phone.touch(egui::TouchPhase::Move, MIDDLE + egui::vec2(-190.0, -60.0));
        assert_eq!(phone.width, 0.0);
        phone.lift(MIDDLE);
        assert!(!phone.open);
    }

    /// What scrolls sideways does so while it has more to show that way,
    /// then a new swipe moves the panel; what has a drag of its own keeps it
    /// (`layout.md`).
    #[test]
    fn what_moves_sideways_itself_goes_before_the_panel() {
        let mut phone = Phone::new(UPRIGHT, Middle::Wide(480.0));
        assert!(!phone.swipe(MIDDLE, -190.0), "it scrolls");
        assert!(phone.swipe(MIDDLE, -190.0), "at its end");

        let mut phone = Phone::new(UPRIGHT, Middle::Wide(100.0));
        assert!(phone.swipe(MIDDLE, -190.0), "only down");
        let mut phone = Phone::new(UPRIGHT, Middle::Dragged);
        assert!(!phone.swipe(MIDDLE, -190.0), "its own drag");
    }

    /// From the strip a swipe follows the finger as from anywhere else, and
    /// a tap on it still opens the panel (`layout.md`).
    #[test]
    fn a_swipe_may_begin_on_a_closed_panel() {
        for size in [UPRIGHT, UPRIGHT.yx()] {
            for x in [5.0, 15.0, 25.0] {
                let from = egui::pos2(size.x - x, size.y / 2.0);
                let mut phone = Phone::new(size, Middle::Empty);
                phone.touch(egui::TouchPhase::Start, from);
                assert!(!phone.open, "{x}, {size:?}");
                phone.lift(from);
                let on_strip = x < strip_width(size.x);
                assert_eq!(phone.open, on_strip, "a tap, {x}, {size:?}");
                let mut phone = Phone::new(size, Middle::Empty);
                assert!(phone.swipe(from, -190.0), "{x}, {size:?}");
            }
        }
    }
}
