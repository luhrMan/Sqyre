use crate::test_support::{action, failed, macro_of, ms, Event, Harness};
use crate::{ActionError, CoordError, RunError};
use sqyre_domain::{
    Action, ActionKind, CoordRef, EntityName, FocusWindow, FollowPath, Key, Millis, MouseButton,
    MousePath, Move, NameKey, PathStep, Press, PressInput, PressState, RunMacro, Track, TrackError,
};
use sqyre_ports::test_support::{window, ListedWindows, Sent};
use sqyre_ports::{Motion, Stroke};
use sqyre_validate::RunnableMacro;
use std::sync::Arc;
use std::time::Duration;

fn focus(path: &str, title: &str, previous: bool) -> sqyre_domain::Action {
    action(ActionKind::FocusWindow(FocusWindow {
        process_path: path.into(),
        window_title: title.into(),
        previous,
    }))
}

#[test]
fn focus_window_remembers_the_window_it_left_and_previous_returns_to_it() {
    let mut h = Harness::new();
    let windows = Arc::new(ListedWindows::new(vec![
        window("Editor", "editor", "/usr/bin/editor"),
        window("Game", "game", "/games/game"),
    ]));
    h.windows = windows.clone();
    h.run(vec![
        focus("/usr/bin/editor", "Editor", false),
        focus("/games/game", "Game", false),
        focus("", "", true),
    ])
    .expect("runs");
    let titles: Vec<String> = windows.activated().into_iter().map(|w| w.title).collect();
    assert_eq!(titles, ["Editor", "Game", "Editor"]);
}

#[test]
fn focus_window_fails_when_nothing_matches_or_nothing_came_before() {
    let h = Harness::new();
    let err = h
        .run(vec![focus("/games/none", "None", false)])
        .expect_err("no window");
    assert!(matches!(failed(&err), ActionError::Focus(_)), "{err:?}");
    let err = h.run(vec![focus("", "", true)]).expect_err("no previous");
    assert!(matches!(failed(&err), ActionError::NoPreviousWindow));
}

#[test]
fn a_press_sends_down_up_or_both_and_a_smooth_move_says_so() {
    let mut h = Harness::new();
    h.program("Game", &[("Spot", 3, 4)], &[]);
    let press = |input, state| action(ActionKind::Press(Press { input, state }));
    h.run(vec![
        press(PressInput::Key(Key::Shift), PressState::Down),
        press(PressInput::Key(Key::Shift), PressState::Up),
        press(PressInput::Button(MouseButton::Right), PressState::Down),
        press(PressInput::Button(MouseButton::Right), PressState::Up),
        action(ActionKind::Move(Move {
            point: sqyre_domain::CoordRef::parse("Game~Spot"),
            smooth: true,
            smooth_low: 0.5,
            smooth_high: 0.9,
            smooth_delay_ms: Millis(3),
        })),
    ])
    .expect("runs");
    assert_eq!(
        h.timeline.sent(),
        [
            Sent::Key(Key::Shift, Stroke::Down),
            Sent::Key(Key::Shift, Stroke::Up),
            Sent::Button(MouseButton::Right, Stroke::Down),
            Sent::Button(MouseButton::Right, Stroke::Up),
            Sent::Move {
                x: 3,
                y: 4,
                motion: Motion::Smooth {
                    low: 0.5,
                    high: 0.9,
                    step_delay_ms: 3
                }
            },
            Sent::ReleaseAll,
        ]
    );
}

#[test]
fn typed_text_fills_its_variables_and_is_never_logged() {
    let h = Harness::new();
    let set = action(ActionKind::SetVariable(sqyre_domain::SetVariable {
        assignments: vec![sqyre_domain::VariableAssignment::new(
            "Name",
            sqyre_domain::ScalarValue::String("Bo".into()),
        )],
    }));
    let typed = action(ActionKind::Type(sqyre_domain::Type {
        text: "{Name}!".into(),
        delay_ms: Millis(0),
    }));
    h.run(vec![set, typed.clone()]).expect("runs");
    assert_eq!(
        h.timeline.sent(),
        [
            Sent::Char('B'),
            Sent::Char('o'),
            Sent::Char('!'),
            Sent::ReleaseAll
        ]
    );
    assert!(!h.lines(&typed).iter().any(|l| l.contains("Bo")));
}

/// playback-input.md: a Press of mouse4 clicks that side button, whether
/// it was saved as the button or as the key.
#[test]
fn a_press_of_mouse4_clicks_the_side_button() {
    let h = Harness::new();
    let press = |input| action(ActionKind::Press(Press::new(input, PressState::Tap)));
    h.run(vec![
        press(PressInput::Button(MouseButton::Mouse4)),
        press(PressInput::Key(Key::Mouse4)),
    ])
    .expect("runs");
    assert_eq!(
        h.timeline.sent(),
        [
            Sent::Button(MouseButton::Mouse4, Stroke::Down),
            Sent::Button(MouseButton::Mouse4, Stroke::Up),
            Sent::Button(MouseButton::Mouse4, Stroke::Down),
            Sent::Button(MouseButton::Mouse4, Stroke::Up),
            Sent::ReleaseAll,
        ]
    );
}

#[test]
fn a_stop_between_a_taps_down_and_up_still_lets_the_button_go() {
    for release_held_inputs in [true, false] {
        let mut h = Harness::new();
        let mut m = crate::test_support::macro_of(vec![action(ActionKind::Press(Press {
            input: PressInput::Button(MouseButton::Left),
            state: PressState::Tap,
        }))]);
        m.meta.mouse_delay = 40;
        h.options.release_held_inputs = release_held_inputs;
        h.stop_after_sleeps(1);
        h.run_macro(m).expect("a stop is not an error");
        let mut expected = vec![
            Event::Sent(Sent::Button(MouseButton::Left, Stroke::Down)),
            ms(40),
            Event::Sent(Sent::Button(MouseButton::Left, Stroke::Up)),
        ];
        if release_held_inputs {
            expected.push(Event::Sent(Sent::ReleaseAll));
        }
        assert_eq!(h.timeline.events(), expected);
    }
}

/// A harness whose program Game has the point Spot at (100, 50) and the
/// mouse path Open with `track`.
fn with_path(track: Track) -> Harness {
    let mut h = Harness::new();
    h.program("Game", &[("Spot", 100, 50)], &[]);
    let game = h.catalog.programs.get_mut(&NameKey::of("Game"));
    let paths = &mut game.expect("Game").mouse_paths;
    paths.insert(EntityName::new("Open"), MousePath { track });
    h
}

fn steps(steps: &[(u32, i32, i32)]) -> Track {
    let steps = steps.iter().map(|&(ms, dx, dy)| PathStep { ms, dx, dy });
    Ok(steps.collect())
}

fn follow(path: &str, start: &str) -> Action {
    action(ActionKind::FollowPath(FollowPath {
        path: CoordRef::parse(path),
        start: CoordRef::parse(start),
    }))
}

fn jump(x: i32, y: i32) -> Event {
    let motion = Motion::Jump;
    Event::Sent(Sent::Move { x, y, motion })
}

#[test]
fn a_path_is_followed_step_by_step_from_its_start_point() {
    let h = with_path(steps(&[(0, 1, 0), (8, 3, -2), (20, -1, 5)]));
    h.run(vec![follow("Game~Open", "Game~Spot")]).expect("runs");
    let sent: Vec<Event> = h.timeline.events();
    assert_eq!(
        sent[..7],
        [
            jump(100, 50),
            ms(0),
            jump(101, 50),
            ms(8),
            jump(104, 48),
            ms(20),
            jump(103, 53),
        ]
    );
}

#[test]
fn a_path_with_no_start_point_begins_where_the_mouse_is() {
    let mut h = with_path(steps(&[(8, 3, 1)]));
    let err = h.run(vec![follow("Game~Open", "")]).expect_err("unknown");
    assert!(matches!(failed(&err), ActionError::NoCursor), "{err:?}");
    assert_eq!(h.timeline.sent(), [Sent::ReleaseAll]);

    h.cursor = Some((10, 20));
    h.run(vec![follow("Game~Open", "")]).expect("runs");
    assert!(h.timeline.events().contains(&jump(13, 21)));
}

#[test]
fn a_late_step_does_not_delay_the_ones_after_it() {
    let mut h = with_path(steps(&[(10, 1, 0), (10, 1, 0), (50, 1, 0)]));
    h.move_takes = Duration::from_millis(15);
    h.run(vec![follow("Game~Open", "Game~Spot")]).expect("runs");
    let slept = h.timeline.events().into_iter().filter_map(|e| match e {
        Event::Slept(d) => Some(d.as_millis()),
        Event::Sent(_) => None,
    });
    // Each step takes 15 ms to send: the second is late at 25 ms, the third
    // is on time again at 70.
    assert_eq!(slept.take(3).collect::<Vec<_>>(), [10, 0, 30]);
}

#[test]
fn a_stop_ends_a_path_between_two_steps() {
    let h = with_path(steps(&[(8, 1, 0), (8, 1, 0), (8, 1, 0)]));
    h.stop_after_sleeps(2);
    h.run(vec![follow("Game~Open", "Game~Spot")])
        .expect("a stop is no error");
    let moves = h.timeline.events();
    assert!(moves.contains(&jump(101, 50)) && !moves.contains(&jump(102, 50)));
}

#[test]
fn a_run_does_not_begin_when_a_path_it_may_follow_has_no_steps() {
    let press = || {
        let input = PressInput::Key(Key::A);
        action(ActionKind::Press(Press::new(input, PressState::Tap)))
    };
    let mut h = with_path(Err(TrackError::Missing));
    let mut off = follow("Game~Open", "Game~Spot");
    off.flags.disabled = true;
    h.run(vec![press(), off])
        .expect("a disabled one is no matter");
    assert!(h.timeline.sent().contains(&Sent::Key(Key::A, Stroke::Down)));

    let inside = follow("Game~Open", "Game~Spot");
    let path = inside.id;
    let looped = action(ActionKind::Loop(sqyre_domain::Loop {
        subactions: vec![inside],
        ..Default::default()
    }));
    let sub = RunnableMacro::check(&macro_of(vec![looped])).expect("a valid macro");
    h.lookup = h.lookup.with("Sub", Ok(sub));
    let run_sub = action(ActionKind::RunMacro(RunMacro {
        macro_name: EntityName::new("Sub"),
    }));
    let before = h.timeline.sent().len();
    let err = h.run(vec![press(), run_sub]).expect_err("refused");
    assert_eq!(h.timeline.sent()[before..], [Sent::ReleaseAll]);
    let RunError::Action { macro_, action, .. } = &err else {
        panic!("{err:?}");
    };
    assert_eq!((macro_.as_str(), *action), ("Sub", path));
    let ActionError::Coord(CoordError::Track { source, .. }) = failed(&err) else {
        panic!("{err:?}");
    };
    assert_eq!(*source, TrackError::Missing);
}
