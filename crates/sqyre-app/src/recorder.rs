//! Recorded input events become actions: waits between events past
//! the threshold, movements past the distance threshold (each a fresh
//! mouse path and its start point in the Temporary program), and taps vs
//! held press/release by the tap threshold, all in the order they happened.

mod motion;

use sqyre_bridges::RecordEvent;
use sqyre_domain::{
    Action, ActionKind, CoordRef, FollowPath, Millis, PathStep, Press, PressInput, PressState,
    ScalarValue,
};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use crate::macros::temporary::wire_name;

/// The settings' recording thresholds.
#[derive(Debug, Clone, Copy)]
pub struct Thresholds {
    pub wait_ms: i64,
    pub move_min_px: i32,
    pub tap_max_ms: i64,
}

/// What one recorded Move or Follow Path needs created in the Temporary
/// program, all under one name.
#[derive(Debug, Clone, PartialEq)]
pub struct TempPlace {
    pub name: String,
    /// Where the point is: a Move's, or the one a path starts at.
    pub x: i32,
    pub y: i32,
    /// A Follow Path's steps.
    pub steps: Option<Arc<[PathStep]>>,
}

/// The next free `RecNNN` name (shared with screen picks, which
/// create their points and areas in the same Temporary program).
pub(super) fn next_name(taken: &HashSet<String>) -> String {
    for i in 1..10_000 {
        let name = format!("Rec{i:03}");
        if !taken.contains(&name) {
            return name;
        }
    }
    format!("Rec{}", taken.len() + 1)
}

/// Convert `events` (since `started`) to actions and the places they name:
/// one for each Move and Follow Path, in order. `used_names` holds the names
/// taken in the Temporary program; new places take the next free `RecNNN`.
pub fn events_to_actions(
    events: &[RecordEvent],
    started: Instant,
    t: &Thresholds,
    used_names: &HashSet<String>,
) -> (Vec<Action>, Vec<TempPlace>) {
    let mut written = Written {
        thresholds: *t,
        actions: Vec::new(),
        places: Vec::new(),
        taken: used_names.clone(),
        spot: None,
        movement: Vec::new(),
        until: started,
        undecided: None,
    };
    for ev in without_repeats(&motion::placed(events)) {
        match ev {
            RecordEvent::Move { x, y, at } => written.moved(Seen { x, y, at }),
            RecordEvent::Nudge { .. } => {}
            RecordEvent::Button {
                button,
                pressed: true,
                x,
                y,
                at,
            } => {
                written.moved(Seen { x, y, at });
                written.end_movement(true);
                written.pressed(PressInput::Button(button), at);
            }
            RecordEvent::Button { button, at, .. } => {
                written.released(PressInput::Button(button), at);
            }
            RecordEvent::Key {
                key,
                pressed: true,
                at,
            } => written.pressed(PressInput::Key(key), at),
            RecordEvent::Key { key, at, .. } => written.released(PressInput::Key(key), at),
        }
    }
    written.end_movement(false);
    written.settle();
    (written.actions, written.places)
}

/// One movement, whatever was pressed and however long the mouse rested.
pub(crate) struct WholePath {
    /// Where it starts.
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) steps: Arc<[PathStep]>,
}

/// `events` as one movement; `None` when the mouse did not move.
pub(crate) fn whole_path(events: &[RecordEvent]) -> Option<WholePath> {
    let seen: Vec<Seen> = motion::placed(events)
        .iter()
        .filter_map(|event| match *event {
            RecordEvent::Move { x, y, at } => Some(Seen { x, y, at }),
            RecordEvent::Nudge { .. } | RecordEvent::Button { .. } | RecordEvent::Key { .. } => {
                None
            }
        })
        .collect();
    let first = seen.first().filter(|_| seen.len() > 1)?;
    Some(WholePath {
        x: first.x,
        y: first.y,
        steps: steps_through(&seen),
    })
}

/// The steps from the first of `seen` to the last.
fn steps_through(seen: &[Seen]) -> Arc<[PathStep]> {
    let pairs = seen.windows(2).map(|pair| {
        // From the start, so that what is cut off a millisecond does not
        // add up.
        let ms = |to: &Seen| millis_between(seen[0].at, to.at);
        PathStep {
            ms: u32::try_from(ms(&pair[1]) - ms(&pair[0])).unwrap_or(u32::MAX),
            dx: pair[1].x - pair[0].x,
            dy: pair[1].y - pair[0].y,
        }
    });
    pairs.collect()
}

/// Where the mouse was seen, and when.
#[derive(Clone, Copy)]
struct Seen {
    x: i32,
    y: i32,
    at: Instant,
}

/// The actions written so far, in the order their events happened.
struct Written {
    thresholds: Thresholds,
    actions: Vec<Action>,
    places: Vec<TempPlace>,
    /// Names in use, the new places' included.
    taken: HashSet<String>,
    /// Where the last Move or Follow Path ended.
    spot: Option<(i32, i32)>,
    /// Every position seen since the last press or release.
    movement: Vec<Seen>,
    /// The time the actions cover; a later one waits from here.
    until: Instant,
    /// The newest press, while it may still be a tap: written as Down
    /// before anything else is.
    undecided: Option<(PressInput, Instant)>,
}

impl Written {
    /// Write an action that happened at `at`, after the wait up to it.
    fn write(&mut self, kind: ActionKind, at: Instant) {
        let ms = millis_between(self.until, at);
        if ms >= self.thresholds.wait_ms {
            self.actions.push(Action::new(ActionKind::timed_wait(Millis(
                ScalarValue::Int(ms),
            ))));
        }
        self.actions.push(Action::new(kind));
        self.until = at;
    }

    /// The undecided press was a hold: write its Down.
    fn settle(&mut self) {
        if let Some((input, at)) = self.undecided.take() {
            self.write(press(input, PressState::Down), at);
        }
    }

    /// The mouse was seen somewhere else than last.
    fn moved(&mut self, seen: Seen) {
        let last = self.movement.last().map(|last| (last.x, last.y));
        if last.or(self.spot) != Some((seen.x, seen.y)) {
            self.movement.push(seen);
        }
    }

    /// A press or release, or the end, follows the movement: write it, a
    /// path for each part between two pauses. One that stays nearer than the
    /// move distance is none, except that a click is where it was; a part
    /// that does stays with the one before it, its pause included.
    fn end_movement(&mut self, at_click: bool) {
        let movement = std::mem::take(&mut self.movement);
        let Some(last) = movement.last() else {
            return;
        };
        let min = self.thresholds.move_min_px;
        let far = self.spot.is_none_or(|(x, y)| {
            let is_far = |seen: &Seen| (seen.x - x).abs() >= min || (seen.y - y).abs() >= min;
            movement.iter().any(is_far)
        });
        if !far && !(at_click && self.spot != Some((last.x, last.y))) {
            return;
        }
        self.settle();
        let wait = self.thresholds.wait_ms;
        let goes_far = |part: &[Seen]| {
            part.first().is_some_and(|from| {
                let far = |to: &Seen| (to.x - from.x).abs() >= min || (to.y - from.y).abs() >= min;
                part.iter().any(far)
            })
        };
        let (mut begun, mut end) = (0, 0);
        for part in movement.chunk_by(|a, b| millis_between(a.at, b.at) < wait) {
            // From where the mouse rested, so that a leap is far too.
            let rested = end.max(1) - 1;
            if goes_far(&movement[begun..end]) && goes_far(&movement[rested..end + part.len()]) {
                self.follow(&movement[begun..end]);
                begun = end;
            }
            end += part.len();
        }
        self.follow(&movement[begun..]);
    }

    /// Write the movement through `seen`: a Follow Path that starts at the
    /// first of them, or a Move when that is the only one.
    fn follow(&mut self, seen: &[Seen]) {
        let (Some(first), Some(last)) = (seen.first(), seen.last()) else {
            return;
        };
        let name = next_name(&self.taken);
        self.taken.insert(name.clone());
        let point = CoordRef::parse(&wire_name(&name));
        let (kind, steps) = if seen.len() == 1 {
            let mut move_ = match ActionKind::blank(sqyre_domain::ActionType::Move) {
                ActionKind::Move(move_) => move_,
                other => unreachable!("blank Move is a Move, got {other:?}"),
            };
            move_.point = point;
            move_.smooth = true;
            (ActionKind::Move(move_), None)
        } else {
            let follow = FollowPath {
                path: CoordRef::parse(&wire_name(&name)),
                start: point,
            };
            (ActionKind::FollowPath(follow), Some(steps_through(seen)))
        };
        self.places.push(TempPlace {
            name,
            x: first.x,
            y: first.y,
            steps,
        });
        self.write(kind, first.at);
        self.until = last.at;
        self.spot = Some((last.x, last.y));
    }

    fn pressed(&mut self, input: PressInput, at: Instant) {
        self.end_movement(false);
        self.settle();
        self.undecided = Some((input, at));
    }

    fn released(&mut self, input: PressInput, at: Instant) {
        self.end_movement(false);
        let tap_max = self.thresholds.tap_max_ms.max(0);
        let tapped = self
            .undecided
            .take_if(|(down, down_at)| *down == input && millis_between(*down_at, at) <= tap_max);
        if let Some((_, down_at)) = tapped {
            self.write(press(input, PressState::Tap), down_at);
            self.until = at;
        } else {
            self.settle();
            self.write(press(input, PressState::Up), at);
        }
    }
}

fn press(input: PressInput, state: PressState) -> ActionKind {
    ActionKind::Press(Press::new(input, state))
}

fn millis_between(from: Instant, to: Instant) -> i64 {
    to.duration_since(from).as_millis() as i64
}

/// `events` without the OS's auto-repeat: key-downs of a key already down.
fn without_repeats(events: &[RecordEvent]) -> Vec<RecordEvent> {
    let mut down = HashSet::new();
    let kept = events.iter().filter(|event| match event {
        RecordEvent::Key {
            key, pressed: true, ..
        } => down.insert(*key),
        RecordEvent::Key { key, .. } => {
            down.remove(key);
            true
        }
        RecordEvent::Move { .. } | RecordEvent::Nudge { .. } | RecordEvent::Button { .. } => true,
    });
    kept.cloned().collect()
}

/// How often it is known where the mouse was, for the log: a path is no
/// finer than this. Of those, `reported` came from the system, and the rest
/// from raw motion.
pub(crate) fn sampling(events: &[RecordEvent]) -> String {
    let is_report = |event: &&RecordEvent| matches!(event, RecordEvent::Move { .. });
    let reported = events.iter().filter(is_report).count();
    let events = motion::placed(events);
    let times: Vec<Instant> = events
        .iter()
        .filter_map(|event| match event {
            RecordEvent::Move { at, .. } => Some(*at),
            RecordEvent::Nudge { .. } | RecordEvent::Button { .. } | RecordEvent::Key { .. } => {
                None
            }
        })
        .collect();
    let mut gaps: Vec<u128> = times
        .windows(2)
        .map(|pair| pair[1].duration_since(pair[0]).as_micros())
        .collect();
    gaps.sort_unstable();
    let at = |percent: usize| {
        let gap = gaps.get(gaps.len().saturating_sub(1) * percent / 100);
        gap.map_or("-".into(), |us| format!("{:.1}", *us as f64 / 1000.0))
    };
    format!(
        "reported={reported} positions={} gap_ms_p10={} gap_ms_p50={} gap_ms_p90={}",
        times.len(),
        at(10),
        at(50),
        at(90)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{Key, MouseButton, Wait};
    use std::time::Duration;
    use PressState::{Down, Tap, Up};

    const T: Thresholds = Thresholds {
        wait_ms: 100,
        move_min_px: 8,
        tap_max_ms: 200,
    };
    const LEFT: PressInput = PressInput::Button(MouseButton::Left);

    /// One recorded action, as a test reads it.
    #[derive(Debug, PartialEq)]
    enum Step {
        Move(i32, i32),
        /// Each position, and the ms since the one before.
        Path(Vec<(u32, i32, i32)>),
        Press(PressInput, PressState),
        Wait(i64),
    }

    fn key(key: Key, state: PressState) -> Step {
        Step::Press(PressInput::Key(key), state)
    }

    /// What happened, and how many ms into the recording.
    enum Input {
        Moved(i32, i32),
        Button(bool, i32, i32),
        Key(Key, bool),
    }
    use Input::{Button, Moved};

    /// Every action `inputs` make, in order.
    fn recorded(inputs: &[(u64, Input)]) -> Vec<Step> {
        let started = Instant::now();
        let events: Vec<RecordEvent> = inputs
            .iter()
            .map(|(ms, input)| {
                let at = started + Duration::from_millis(*ms);
                match *input {
                    Moved(x, y) => RecordEvent::Move { x, y, at },
                    Button(pressed, x, y) => RecordEvent::Button {
                        button: MouseButton::Left,
                        pressed,
                        x,
                        y,
                        at,
                    },
                    Input::Key(key, pressed) => RecordEvent::Key { key, pressed, at },
                }
            })
            .collect();
        let (actions, places) = events_to_actions(&events, started, &T, &HashSet::new());
        let mut places = places.iter();
        let steps = actions
            .iter()
            .map(|action| match &action.kind {
                ActionKind::Move(move_) => {
                    let place = places.next().expect("each Move has its own place");
                    assert_eq!(move_.point.to_wire(), format!("temporary~{}", place.name));
                    assert_eq!(place.steps, None);
                    Step::Move(place.x, place.y)
                }
                ActionKind::FollowPath(follow) => {
                    let place = places.next().expect("each path has its own place");
                    let wire = format!("temporary~{}", place.name);
                    assert_eq!(follow.path.to_wire(), wire);
                    assert_eq!(follow.start.to_wire(), wire);
                    let (mut x, mut y) = (place.x, place.y);
                    let mut seen = vec![(0, x, y)];
                    for step in place.steps.as_deref().expect("a path has steps") {
                        x += step.dx;
                        y += step.dy;
                        seen.push((step.ms, x, y));
                    }
                    Step::Path(seen)
                }
                ActionKind::Press(press) => Step::Press(press.input, press.state),
                ActionKind::Wait(Wait {
                    time: Millis(ScalarValue::Int(ms)),
                    ..
                }) => Step::Wait(*ms),
                other => panic!("the recorder writes no {other:?}"),
            })
            .collect();
        assert_eq!(places.next(), None, "a place no action names");
        steps
    }

    #[test]
    fn a_movement_keeps_every_position_and_when() {
        assert_eq!(
            recorded(&[
                (0, Moved(10, 10)),
                (10, Moved(12, 11)),
                (20, Moved(100, 10)),
            ]),
            [Step::Path(vec![(0, 10, 10), (10, 12, 11), (10, 100, 10)])]
        );
    }

    #[test]
    fn a_short_press_is_a_tap_a_long_one_is_down_up() {
        assert_eq!(
            recorded(&[
                (0, Input::Key(Key::A, true)),
                (50, Input::Key(Key::A, false)),
                (100, Input::Key(Key::B, true)),
                (500, Input::Key(Key::B, false)),
            ]),
            [
                key(Key::A, Tap),
                key(Key::B, Down),
                Step::Wait(400),
                key(Key::B, Up),
            ]
        );
    }

    #[test]
    fn a_held_press_keeps_how_long_it_was_held() {
        assert_eq!(
            recorded(&[
                (0, Input::Key(Key::W, true)),
                (2000, Input::Key(Key::W, false)),
                (2300, Button(true, 50, 60)),
                (3000, Button(false, 50, 60)),
            ]),
            [
                key(Key::W, Down),
                Step::Wait(2000),
                key(Key::W, Up),
                Step::Wait(300),
                Step::Move(50, 60),
                Step::Press(LEFT, Down),
                Step::Wait(700),
                Step::Press(LEFT, Up),
            ]
        );
    }

    #[test]
    fn a_long_gap_becomes_a_wait() {
        assert_eq!(
            recorded(&[
                (0, Input::Key(Key::A, true)),
                (10, Input::Key(Key::A, false)),
                (300, Input::Key(Key::B, true)),
                (310, Input::Key(Key::B, false)),
            ]),
            [key(Key::A, Tap), Step::Wait(290), key(Key::B, Tap)]
        );
    }

    #[test]
    fn a_click_with_shift_held_is_between_its_down_and_up() {
        assert_eq!(
            recorded(&[
                (0, Input::Key(Key::Shift, true)),
                (30, Button(true, 50, 60)),
                (60, Button(false, 50, 60)),
                (90, Input::Key(Key::Shift, false)),
            ]),
            [
                key(Key::Shift, Down),
                Step::Move(50, 60),
                Step::Press(LEFT, Tap),
                key(Key::Shift, Up),
            ]
        );
    }

    #[test]
    fn a_key_chord_holds_its_modifier_around_the_key() {
        assert_eq!(
            recorded(&[
                (0, Input::Key(Key::Ctrl, true)),
                (30, Input::Key(Key::C, true)),
                (40, Input::Key(Key::C, true)),
                (60, Input::Key(Key::C, false)),
                (90, Input::Key(Key::Ctrl, false)),
            ]),
            [key(Key::Ctrl, Down), key(Key::C, Tap), key(Key::Ctrl, Up)]
        );
    }

    #[test]
    fn rolled_keys_keep_their_order() {
        assert_eq!(
            recorded(&[
                (0, Input::Key(Key::A, true)),
                (30, Input::Key(Key::B, true)),
                (60, Input::Key(Key::A, false)),
                (90, Input::Key(Key::B, false)),
            ]),
            [
                key(Key::A, Down),
                key(Key::B, Down),
                key(Key::A, Up),
                key(Key::B, Up),
            ]
        );
    }

    #[test]
    fn a_drag_moves_while_the_button_is_down() {
        assert_eq!(
            recorded(&[
                (0, Button(true, 50, 60)),
                (30, Moved(80, 60)),
                (60, Moved(200, 60)),
                (90, Button(false, 200, 60)),
            ]),
            [
                Step::Move(50, 60),
                Step::Press(LEFT, Down),
                Step::Path(vec![(0, 80, 60), (30, 200, 60)]),
                Step::Press(LEFT, Up),
            ]
        );
    }

    #[test]
    fn a_click_ends_a_path_and_the_next_movement_starts_another() {
        assert_eq!(
            recorded(&[
                (0, Moved(10, 10)),
                (10, Moved(40, 10)),
                // The click is where it was, reported as moved to or not.
                (20, Button(true, 42, 11)),
                (60, Button(false, 42, 11)),
                (70, Moved(60, 20)),
                (80, Moved(90, 30)),
            ]),
            [
                Step::Path(vec![(0, 10, 10), (10, 40, 10), (10, 42, 11)]),
                Step::Press(LEFT, Tap),
                Step::Path(vec![(0, 60, 20), (10, 90, 30)]),
            ]
        );
    }

    #[test]
    fn a_pause_in_a_movement_is_a_wait_between_two_paths() {
        assert_eq!(
            recorded(&[
                (0, Moved(10, 10)),
                (10, Moved(40, 10)),
                (110, Moved(50, 10)),
                (120, Moved(60, 10)),
            ]),
            [
                Step::Path(vec![(0, 10, 10), (10, 40, 10)]),
                Step::Wait(100),
                Step::Path(vec![(0, 50, 10), (10, 60, 10)]),
            ]
        );
    }

    #[test]
    fn a_slow_end_of_a_movement_stays_in_its_path() {
        assert_eq!(
            recorded(&[
                (0, Moved(10, 10)),
                (10, Moved(40, 10)),
                (110, Moved(41, 10)),
                (230, Moved(42, 10)),
                (240, Button(true, 42, 10)),
                (250, Button(false, 42, 10)),
            ]),
            [
                Step::Path(vec![
                    (0, 10, 10),
                    (10, 40, 10),
                    (100, 41, 10),
                    (120, 42, 10)
                ]),
                Step::Press(LEFT, Tap),
            ]
        );
    }

    #[test]
    fn the_log_tells_how_often_the_mouse_was_seen() {
        let started = Instant::now();
        let seen = |ms| RecordEvent::Move {
            x: 0,
            y: 0,
            at: started + Duration::from_millis(ms),
        };
        assert_eq!(
            sampling(&[seen(0), seen(8), seen(16), seen(66)]),
            "reported=4 positions=4 gap_ms_p10=8.0 gap_ms_p50=8.0 gap_ms_p90=8.0"
        );
        assert_eq!(
            sampling(&[]),
            "reported=0 positions=0 gap_ms_p10=- gap_ms_p50=- gap_ms_p90=-"
        );
    }

    #[test]
    fn a_shaky_click_is_one_tap() {
        assert_eq!(
            recorded(&[
                (0, Button(true, 50, 60)),
                (30, Moved(53, 58)),
                (60, Button(false, 53, 58)),
            ]),
            [Step::Move(50, 60), Step::Press(LEFT, Tap)]
        );
    }

    #[test]
    fn a_move_with_a_key_held_is_between_its_down_and_up() {
        assert_eq!(
            recorded(&[
                (0, Moved(50, 60)),
                (10, Input::Key(Key::Shift, true)),
                (30, Moved(200, 60)),
                (60, Input::Key(Key::Shift, false)),
            ]),
            [
                Step::Move(50, 60),
                key(Key::Shift, Down),
                Step::Move(200, 60),
                key(Key::Shift, Up),
            ]
        );
    }

    #[test]
    fn waits_around_a_held_press_are_the_real_gaps() {
        assert_eq!(
            recorded(&[
                (300, Input::Key(Key::Shift, true)),
                (700, Button(true, 50, 60)),
                (750, Button(false, 50, 60)),
                (1250, Input::Key(Key::Shift, false)),
            ]),
            [
                Step::Wait(300),
                key(Key::Shift, Down),
                Step::Wait(400),
                Step::Move(50, 60),
                Step::Press(LEFT, Tap),
                Step::Wait(500),
                key(Key::Shift, Up),
            ]
        );
    }

    #[test]
    fn a_press_never_released_is_written_down_in_its_place() {
        assert_eq!(
            recorded(&[
                (0, Input::Key(Key::Shift, true)),
                (30, Button(true, 50, 60)),
            ]),
            [
                key(Key::Shift, Down),
                Step::Move(50, 60),
                Step::Press(LEFT, Down),
            ]
        );
    }
}
