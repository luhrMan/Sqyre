//! Recorded input events become actions: waits between events past
//! the threshold, moves past the distance threshold (each landing on
//! a fresh point in the Temporary program), and taps vs held
//! press/release by the tap threshold — the old recorder's conversion
//! rules, over the bridges' events.

use sqyre_next_bridges::RecordEvent;
use sqyre_next_domain::{
    Action, ActionKind, CoordRef, Key, Millis, MouseButton, Press, PressInput, PressState,
    ScalarValue, TEMPORARY_PROGRAM,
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
    let compressed = compress_events(events);
    let mut actions = Vec::new();
    let mut points = Vec::new();
    let mut taken: HashSet<String> = used_names.clone();
    let mut last_t = started;
    let mut last_move: Option<(i32, i32)> = None;
    let mut pending_key: Option<(Key, Instant)> = None;
    let mut pending_btn: Option<(MouseButton, Instant)> = None;

    fn flush_wait(actions: &mut Vec<Action>, last_t: &mut Instant, at: Instant, wait_ms: i64) {
        let ms = at.duration_since(*last_t).as_millis() as i64;
        if ms >= wait_ms {
            actions.push(Action::new(ActionKind::timed_wait(Millis(
                ScalarValue::Int(ms),
            ))));
        }
        *last_t = at;
    }
    fn press_action(input: PressInput, state: PressState) -> Action {
        Action::new(ActionKind::Press(Press::new(input, state)))
    }
    macro_rules! ensure_move {
        ($x:expr, $y:expr, $at:expr) => {{
            let (x, y, at) = ($x, $y, $at);
            if last_move != Some((x, y)) {
                flush_wait(&mut actions, &mut last_t, at, t.wait_ms);
                let name = next_name(&taken);
                taken.insert(name.clone());
                points.push(TempPoint {
                    name: name.clone(),
                    x,
                    y,
                });
                let mut move_ = match ActionKind::blank(sqyre_next_domain::ActionType::Move) {
                    ActionKind::Move(move_) => move_,
                    other => unreachable!("blank Move is a Move, got {other:?}"),
                };
                move_.point = CoordRef::parse(&format!("{TEMPORARY_PROGRAM}~{name}"));
                move_.smooth = true;
                actions.push(Action::new(ActionKind::Move(move_)));
                last_move = Some((x, y));
                last_t = at;
            }
        }};
    }

    for ev in &compressed {
        match ev {
            RecordEvent::Move { x, y, at } => {
                if last_move.is_none_or(|(lx, ly)| {
                    (x - lx).abs() >= t.move_min_px || (y - ly).abs() >= t.move_min_px
                }) {
                    ensure_move!(*x, *y, *at);
                }
            }
            RecordEvent::Button {
                button,
                pressed,
                x,
                y,
                at,
            } => {
                if *pressed {
                    if let Some((prev_btn, prev_at)) = pending_btn.take() {
                        flush_wait(&mut actions, &mut last_t, prev_at, t.wait_ms);
                        actions.push(press_action(PressInput::Button(prev_btn), PressState::Down));
                        last_t = prev_at;
                    }
                    ensure_move!(*x, *y, *at);
                    pending_btn = Some((*button, *at));
                } else if let Some((prev_btn, prev_at)) = pending_btn.take() {
                    if prev_btn == *button {
                        let held = at.duration_since(prev_at).as_millis();
                        flush_wait(&mut actions, &mut last_t, prev_at, t.wait_ms);
                        if held <= u128::try_from(t.tap_max_ms.max(0)).unwrap_or(0) {
                            actions
                                .push(press_action(PressInput::Button(*button), PressState::Tap));
                        } else {
                            actions
                                .push(press_action(PressInput::Button(*button), PressState::Down));
                            actions.push(press_action(PressInput::Button(*button), PressState::Up));
                        }
                        last_t = *at;
                    } else {
                        flush_wait(&mut actions, &mut last_t, prev_at, t.wait_ms);
                        actions.push(press_action(PressInput::Button(prev_btn), PressState::Down));
                        flush_wait(&mut actions, &mut last_t, *at, t.wait_ms);
                        actions.push(press_action(PressInput::Button(*button), PressState::Up));
                        last_t = *at;
                    }
                } else {
                    flush_wait(&mut actions, &mut last_t, *at, t.wait_ms);
                    actions.push(press_action(PressInput::Button(*button), PressState::Up));
                    last_t = *at;
                }
            }
            RecordEvent::Key { key, pressed, at } => {
                if *pressed {
                    if let Some((prev, _)) = pending_key.as_ref() {
                        if prev == key {
                            continue;
                        }
                        let (prev, prev_at) = pending_key.take().expect("pending key");
                        flush_wait(&mut actions, &mut last_t, prev_at, t.wait_ms);
                        actions.push(press_action(PressInput::Key(prev), PressState::Down));
                        last_t = prev_at;
                    }
                    pending_key = Some((*key, *at));
                } else if let Some((prev, prev_at)) = pending_key.take() {
                    if prev == *key {
                        let held = at.duration_since(prev_at).as_millis();
                        flush_wait(&mut actions, &mut last_t, prev_at, t.wait_ms);
                        if held <= u128::try_from(t.tap_max_ms.max(0)).unwrap_or(0) {
                            actions.push(press_action(PressInput::Key(*key), PressState::Tap));
                        } else {
                            actions.push(press_action(PressInput::Key(*key), PressState::Down));
                            actions.push(press_action(PressInput::Key(*key), PressState::Up));
                        }
                        last_t = *at;
                    } else {
                        flush_wait(&mut actions, &mut last_t, prev_at, t.wait_ms);
                        actions.push(press_action(PressInput::Key(prev), PressState::Down));
                        flush_wait(&mut actions, &mut last_t, *at, t.wait_ms);
                        actions.push(press_action(PressInput::Key(*key), PressState::Up));
                        last_t = *at;
                    }
                } else {
                    flush_wait(&mut actions, &mut last_t, *at, t.wait_ms);
                    actions.push(press_action(PressInput::Key(*key), PressState::Up));
                    last_t = *at;
                }
            }
        }
    }
    if let Some((btn, at)) = pending_btn.take() {
        flush_wait(&mut actions, &mut last_t, at, t.wait_ms);
        actions.push(press_action(PressInput::Button(btn), PressState::Down));
    }
    if let Some((key, at)) = pending_key.take() {
        flush_wait(&mut actions, &mut last_t, at, t.wait_ms);
        actions.push(press_action(PressInput::Key(key), PressState::Down));
    }
    (actions, points)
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
    use sqyre_next_domain::{ActionKind, PressInput, PressState};
    use std::time::Duration;

    fn at(started: Instant, ms: u64) -> Instant {
        started + Duration::from_millis(ms)
    }

    #[test]
    fn moves_past_the_threshold_make_one_temp_point() {
        let started = Instant::now();
        let t = Thresholds {
            wait_ms: 40,
            move_min_px: 8,
            tap_max_ms: 200,
        };
        let events = vec![
            RecordEvent::Move {
                x: 10,
                y: 10,
                at: at(started, 0),
            },
            RecordEvent::Move {
                x: 12,
                y: 11,
                at: at(started, 10),
            },
            RecordEvent::Move {
                x: 100,
                y: 10,
                at: at(started, 20),
            },
        ];
        let (actions, points) = events_to_actions(&events, started, &t, &HashSet::new());
        // Consecutive moves compress to the last before the threshold
        // applies, so only the far move lands a point.
        assert_eq!(points.len(), 1, "{points:?}");
        assert_eq!(points[0].x, 100);
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert!(matches!(
            &actions[0].kind,
            ActionKind::Move(move_) if move_.point.to_wire() == "temporary~Rec001"
        ));
    }

    #[test]
    fn a_short_press_is_a_tap_a_long_one_is_down_up() {
        let started = Instant::now();
        let t = Thresholds {
            wait_ms: 40,
            move_min_px: 8,
            tap_max_ms: 200,
        };
        let events = vec![
            RecordEvent::Key {
                key: Key::A,
                pressed: true,
                at: at(started, 0),
            },
            RecordEvent::Key {
                key: Key::A,
                pressed: false,
                at: at(started, 50),
            },
            RecordEvent::Key {
                key: Key::B,
                pressed: true,
                at: at(started, 100),
            },
            RecordEvent::Key {
                key: Key::B,
                pressed: false,
                at: at(started, 500),
            },
        ];
        let (actions, _) = events_to_actions(&events, started, &t, &HashSet::new());
        let presses: Vec<(PressInput, PressState)> = actions
            .iter()
            .filter_map(|a| match &a.kind {
                ActionKind::Press(p) => Some((p.input, p.state)),
                _ => None,
            })
            .collect();
        assert_eq!(
            presses,
            vec![
                (PressInput::Key(Key::A), PressState::Tap),
                (PressInput::Key(Key::B), PressState::Down),
                (PressInput::Key(Key::B), PressState::Up),
            ]
        );
    }

    #[test]
    fn a_long_gap_becomes_a_wait() {
        let started = Instant::now();
        let t = Thresholds {
            wait_ms: 40,
            move_min_px: 8,
            tap_max_ms: 200,
        };
        let events = vec![
            RecordEvent::Key {
                key: Key::A,
                pressed: true,
                at: at(started, 0),
            },
            RecordEvent::Key {
                key: Key::A,
                pressed: false,
                at: at(started, 10),
            },
            RecordEvent::Key {
                key: Key::B,
                pressed: true,
                at: at(started, 300),
            },
            RecordEvent::Key {
                key: Key::B,
                pressed: false,
                at: at(started, 310),
            },
        ];
        let (actions, _) = events_to_actions(&events, started, &t, &HashSet::new());
        assert!(
            actions
                .iter()
                .any(|a| matches!(a.kind, ActionKind::Wait(_))),
            "{actions:?}"
        );
    }
}
