use crate::test_support::{action, failed, ms, Event, Harness};
use crate::ActionError;
use sqyre_domain::{
    ActionKind, FocusWindow, Key, Millis, MouseButton, Move, Press, PressInput, PressState,
};
use sqyre_ports::test_support::{window, ListedWindows, Sent};
use sqyre_ports::{Motion, Stroke};
use std::sync::Arc;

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
