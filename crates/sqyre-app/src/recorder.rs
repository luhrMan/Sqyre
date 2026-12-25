//! Recorded input events become actions: waits between events past
//! the threshold, moves past the distance threshold (each landing on
//! a fresh point in the Temporary program), and taps vs held
//! press/release by the tap threshold, all in the order they happened.

use sqyre_bridges::RecordEvent;
use sqyre_domain::{
    Action, ActionKind, CoordRef, Millis, Press, PressInput, PressState, ScalarValue,
    TEMPORARY_PROGRAM,
};
use std::collections::HashSet;
use std::time::Instant;

/// The settings' recording thresholds.
#[derive(Debug, Clone, Copy)]
pub struct Thresholds {
    pub wait_ms: i64,
    pub move_min_px: i32,
    pub tap_max_ms: i64,
}

/// One recorded point to create in the Temporary program.
#[derive(Debug, Clone, PartialEq)]
pub struct TempPoint {
    pub name: String,
    pub x: i32,
    pub y: i32,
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

/// Convert `events` (since `started`) to actions and temp points.
/// `used_names` holds the Temporary program's existing point names;
/// new points take the next free `RecNNN` names.
pub fn events_to_actions(
    events: &[RecordEvent],
    started: Instant,
    t: &Thresholds,
    used_names: &HashSet<String>,
) -> (Vec<Action>, Vec<TempPoint>) {
    let mut written = Written {
        thresholds: *t,
        actions: Vec::new(),
        points: Vec::new(),
        taken: used_names.clone(),
        spot: None,
        until: started,
        undecided: None,
    };
    for ev in compress_events(events) {
        match ev {
            RecordEvent::Move { x, y, at } => {
                if written.spot.is_none_or(|(lx, ly)| {
                    (x - lx).abs() >= t.move_min_px || (y - ly).abs() >= t.move_min_px
                }) {
                    written.move_to(x, y, at);
                }
            }
            RecordEvent::Button {
                button,
                pressed: true,
                x,
                y,
                at,
            } => {
                written.move_to(x, y, at);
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
    written.settle();
    (written.actions, written.points)
}

/// The actions written so far, in the order their events happened.
struct Written {
    thresholds: Thresholds,
    actions: Vec<Action>,
    points: Vec<TempPoint>,
    /// Point names in use, the new points' included.
    taken: HashSet<String>,
    /// Where the last Move went.
    spot: Option<(i32, i32)>,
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

    /// Move to a new point at `x`, `y`, unless the last Move went there.
    fn move_to(&mut self, x: i32, y: i32, at: Instant) {
        if self.spot == Some((x, y)) {
            return;
        }
        self.settle();
        let name = next_name(&self.taken);
        self.taken.insert(name.clone());
        let mut move_ = match ActionKind::blank(sqyre_domain::ActionType::Move) {
            ActionKind::Move(move_) => move_,
            other => unreachable!("blank Move is a Move, got {other:?}"),
        };
        move_.point = CoordRef::parse(&format!("{TEMPORARY_PROGRAM}~{name}"));
        move_.smooth = true;
        self.points.push(TempPoint { name, x, y });
        self.write(ActionKind::Move(move_), at);
        self.spot = Some((x, y));
    }

    fn pressed(&mut self, input: PressInput, at: Instant) {
        self.settle();
        self.undecided = Some((input, at));
    }

    fn released(&mut self, input: PressInput, at: Instant) {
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

/// Consecutive moves collapse to the last; OS auto-repeat key-downs
/// (a key already down) drop.
fn compress_events(events: &[RecordEvent]) -> Vec<RecordEvent> {
    let mut out = Vec::new();
    let mut last_move: Option<(i32, i32)> = None;
    for ev in events {
        match ev {
            RecordEvent::Move { x, y, at } => {
                if last_move == Some((*x, *y)) {
                    continue;
                }
                if matches!(out.last(), Some(RecordEvent::Move { .. })) {
                    out.pop();
                }
                last_move = Some((*x, *y));
                out.push(RecordEvent::Move {
                    x: *x,
                    y: *y,
                    at: *at,
                });
            }
            RecordEvent::Key {
                key, pressed: true, ..
            } => {
                let already_down = out.iter().rev().find_map(|e| match e {
                    RecordEvent::Key {
                        key: k, pressed, ..
                    } if k == key => Some(*pressed),
                    _ => None,
                }) == Some(true);
                if already_down {
                    continue;
                }
                out.push(ev.clone());
            }
            other => out.push(other.clone()),
        }
    }
    out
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
        let (actions, points) = events_to_actions(&events, started, &T, &HashSet::new());
        let mut points = points.iter();
        let steps = actions
            .iter()
            .map(|action| match &action.kind {
                ActionKind::Move(move_) => {
                    let point = points.next().expect("each Move has its own point");
                    assert_eq!(move_.point.to_wire(), format!("temporary~{}", point.name));
                    Step::Move(point.x, point.y)
                }
                ActionKind::Press(press) => Step::Press(press.input, press.state),
                ActionKind::Wait(Wait {
                    time: Millis(ScalarValue::Int(ms)),
                    ..
                }) => Step::Wait(*ms),
                other => panic!("the recorder writes no {other:?}"),
            })
            .collect();
        assert_eq!(points.next(), None, "a point no Move goes to");
        steps
    }

    #[test]
    fn moves_past_the_threshold_make_one_temp_point() {
        // Consecutive moves compress to the last before the threshold
        // applies, so only the far move lands a point.
        assert_eq!(
            recorded(&[
                (0, Moved(10, 10)),
                (10, Moved(12, 11)),
                (20, Moved(100, 10)),
            ]),
            [Step::Move(100, 10)]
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
                Step::Move(200, 60),
                Step::Press(LEFT, Up),
            ]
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
