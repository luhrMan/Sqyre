//! Tests of raw motion placed between reported positions.

use super::*;
use sqyre_domain::MouseButton;

enum Input {
    Nudge(i32, i32),
    Seen(i32, i32),
    Press(i32, i32),
}
use Input::{Nudge, Press, Seen};

/// Each position `inputs` end up with, and when; a press too.
fn spots_of(inputs: &[(u64, Input)]) -> Vec<(u64, i32, i32)> {
    let started = Instant::now();
    let events: Vec<RecordEvent> = inputs
        .iter()
        .map(|(ms, input)| {
            let at = started + Duration::from_millis(*ms);
            match *input {
                Nudge(dx, dy) => RecordEvent::Nudge { dx, dy, at },
                Seen(x, y) => RecordEvent::Move { x, y, at },
                Press(x, y) => RecordEvent::Button {
                    button: MouseButton::Left,
                    pressed: true,
                    x,
                    y,
                    at,
                },
            }
        })
        .collect();
    let spots = placed(&events).into_iter().map(|event| match event {
        RecordEvent::Move { x, y, at } | RecordEvent::Button { x, y, at, .. } => {
            (at.duration_since(started).as_millis() as u64, x, y)
        }
        other => panic!("no {other:?} was put in"),
    });
    spots.collect()
}

#[test]
fn raw_motion_fills_in_between_reported_positions() {
    // Two pixels for each count, and the corner between the two reports.
    assert_eq!(
        spots_of(&[
            (0, Seen(100, 100)),
            (10, Nudge(5, 0)),
            (20, Nudge(5, 0)),
            (30, Nudge(0, 10)),
            (35, Seen(120, 120)),
            (40, Nudge(10, 0)),
            (50, Nudge(0, 10)),
            (55, Seen(140, 140)),
        ])
        .into_iter()
        .map(|(ms, x, y)| (ms, (x - 100) / 2, (y - 100) / 2))
        .collect::<Vec<_>>(),
        [
            (10, 5, 0),
            (20, 10, 0),
            (30, 10, 10),
            (40, 20, 10),
            (50, 20, 20)
        ]
    );
}

#[test]
fn what_the_speed_gets_wrong_is_spread_over_the_way() {
    let spots = spots_of(&[
        (0, Seen(0, 0)),
        (10, Nudge(10, 0)),
        (20, Nudge(10, 0)),
        (25, Seen(20, 0)),
        (30, Nudge(10, 0)),
        (40, Nudge(10, 0)),
        (45, Seen(60, 0)),
    ]);
    // Each report is reached exactly, at the time of the motion before it.
    assert_eq!(spots, [(10, 10, 0), (20, 20, 0), (30, 40, 0), (40, 60, 0)]);
}

#[test]
fn a_click_is_where_the_mouse_had_gone_when_the_report_comes_later() {
    assert_eq!(
        spots_of(&[
            (0, Seen(0, 0)),
            (10, Nudge(30, 0)),
            (12, Seen(18, 0)),
            (40, Press(18, 0)),
            (110, Seen(30, 0)),
        ]),
        [(10, 30, 0), (40, 30, 0)]
    );
}

#[test]
fn a_position_with_no_raw_motion_is_a_move_of_its_own() {
    assert_eq!(
        spots_of(&[
            (0, Seen(0, 0)),
            (10, Nudge(10, 0)),
            (20, Seen(10, 0)),
            (900, Seen(500, 400)),
            (950, Press(500, 400)),
        ]),
        [(10, 10, 0), (900, 500, 400), (950, 500, 400)]
    );
    // And with none at all, each is as it was reported.
    assert_eq!(
        spots_of(&[(0, Seen(1, 2)), (30, Seen(3, 4))]),
        [(0, 1, 2), (30, 3, 4)]
    );
}

#[test]
fn raw_motion_with_no_position_at_all_is_left_out() {
    assert_eq!(
        spots_of(&[(0, Nudge(5, 5)), (10, Press(7, 7))]),
        [(10, 7, 7)]
    );
}
