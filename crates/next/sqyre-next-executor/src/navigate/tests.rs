use crate::test_support::{action, failed, macro_of, ms, Event, Harness};
use crate::ActionError;
use sqyre_next_domain::{
    Action, ActionKind, ActionType, Atlas, AtlasMember, AtlasTarget, EntityName, Key, MouseButton,
    NameKey, NavigateKey, PressInput, PressState, ScalarValue, SetVariable, VariableAssignment,
};
use sqyre_next_ports::test_support::{ScriptedWaiter, Sent};
use sqyre_next_ports::{Stroke, WaitOutcome};
use std::sync::Arc;

/// Chord indexes, in the order Navigate Select binds them.
const UP: usize = 0;
const RIGHT: usize = 3;
const SELECT: usize = 4;
const BACK: usize = 5;
const FIRST_KEY: usize = 6;

fn harness(answers: Vec<usize>) -> Harness {
    let mut h = Harness::new();
    h.program(
        "Game",
        &[("Door", 500, 500)],
        &[("Bag", (0, 0, 40, 20), (2, 2))],
    );
    let atlas = Atlas {
        members: vec![
            AtlasMember {
                target: AtlasTarget::SearchArea(EntityName::new("Bag")),
                enabled: true,
            },
            AtlasMember {
                target: AtlasTarget::Point(EntityName::new("Door")),
                enabled: false,
            },
        ],
    };
    h.catalog
        .programs
        .get_mut(&NameKey::of("Game"))
        .expect("game")
        .atlases
        .insert(EntityName::new("Grid"), atlas);
    h.waiter = Arc::new(ScriptedWaiter::new(
        answers
            .into_iter()
            .map(|i| Ok(WaitOutcome::Done(i)))
            .collect(),
    ));
    h
}

fn nav(
    children: Vec<Action>,
    configure: impl FnOnce(&mut sqyre_next_domain::NavigateSelect),
) -> Action {
    let mut a = Action::blank(ActionType::NavigateSelect);
    let ActionKind::NavigateSelect(n) = &mut a.kind else {
        unreachable!("a Navigate Select")
    };
    n.program = EntityName::new("Game");
    n.atlas = EntityName::new("Grid");
    n.options.move_cursor_with_nav = true;
    n.options.smooth = false;
    n.subactions = children;
    configure(n);
    a
}

#[test]
fn navigate_select_steps_writes_the_position_and_presses_select() {
    let h = harness(vec![RIGHT, SELECT]);
    let mut m = macro_of(vec![nav(Vec::new(), |_| {})]);
    m.meta.mouse_delay = 7;
    h.run_macro(m).expect("runs");
    assert_eq!(h.var("NavSelRow").as_deref(), Some("1"));
    assert_eq!(h.var("NavSelCol").as_deref(), Some("2"));
    assert_eq!(h.var("NavSelRef").as_deref(), Some("Game~Bag@1,2-1,2"));
    assert_eq!(h.var("NavSelCollection").as_deref(), Some("Bag"));
    assert_eq!(h.var("NavSelAtlas").as_deref(), Some("Grid"));
    let moves: Vec<Sent> = h
        .timeline
        .sent()
        .into_iter()
        .filter(|s| matches!(s, Sent::Move { .. }))
        .collect();
    assert_eq!(moves.len(), 2, "to the start, then to the step");
    assert!(matches!(moves[1], Sent::Move { x: 30, y: 5, .. }));
    let events = h.timeline.events();
    let tail = &events[events.len() - 4..];
    assert_eq!(
        tail,
        [
            Event::Sent(Sent::Button(MouseButton::Left, Stroke::Down)),
            ms(7),
            Event::Sent(Sent::Button(MouseButton::Left, Stroke::Up)),
            Event::Sent(Sent::ReleaseAll),
        ]
    );
}

#[test]
fn navigate_select_resumes_from_its_inputs_and_back_ends_it() {
    let h = harness(vec![UP, BACK]);
    let set = |name: &str, v: ScalarValue| {
        action(ActionKind::SetVariable(SetVariable {
            assignments: vec![VariableAssignment::new(name, v)],
        }))
    };
    h.run(vec![
        set("NavSelRow", ScalarValue::Int(2)),
        set("NavSelCol", ScalarValue::Int(9)),
        nav(Vec::new(), |n| {
            n.select.input = PressInput::Key(Key::E);
            n.select.state = PressState::Tap;
        }),
    ])
    .expect("runs");
    assert_eq!(h.var("NavSelRow").as_deref(), Some("1"), "up from row 2");
    assert_eq!(
        h.var("NavSelCol").as_deref(),
        Some("2"),
        "the column kept inside the grid"
    );
    assert!(
        !h.timeline.sent().iter().any(|s| matches!(s, Sent::Key(..))),
        "back presses nothing"
    );
}

#[test]
fn a_navigate_key_runs_its_children_and_exits_when_asked() {
    let counter = |name: &str| {
        action(ActionKind::SetVariable(SetVariable {
            assignments: vec![VariableAssignment::new(name, ScalarValue::Int(1))],
        }))
    };
    let key = |chord: Key, exit: bool, set: &str| {
        action(ActionKind::NavigateKey(NavigateKey {
            name: set.into(),
            chord: vec![chord],
            exit,
            subactions: vec![counter(set)],
        }))
    };
    let h = harness(vec![FIRST_KEY, FIRST_KEY + 1]);
    h.run(vec![nav(
        vec![key(Key::F1, false, "Stay"), key(Key::F2, true, "Leave")],
        |_| {},
    )])
    .expect("runs");
    assert_eq!(h.var("Stay").as_deref(), Some("1"));
    assert_eq!(h.var("Leave").as_deref(), Some("1"));
}

#[test]
fn navigate_select_ends_with_the_run_and_refuses_an_unknown_start() {
    let h = harness(Vec::new());
    h.run(vec![nav(Vec::new(), |_| {})])
        .expect("the waiter's stop ends it");

    let h = harness(Vec::new());
    let err = h
        .run(vec![
            action(ActionKind::SetVariable(SetVariable {
                assignments: vec![VariableAssignment::new(
                    "NavSelCollection",
                    ScalarValue::String("Nowhere".into()),
                )],
            })),
            nav(Vec::new(), |_| {}),
        ])
        .expect_err("not in the atlas");
    assert!(
        matches!(failed(&err), ActionError::NotInAtlas { .. }),
        "{err:?}"
    );
    let err = h
        .run(vec![nav(Vec::new(), |n| n.atlas = EntityName::new("Gone"))])
        .expect_err("no atlas");
    assert!(err.to_string().contains("Navigate"), "{err}");
}

#[test]
fn a_navigate_key_outside_navigate_select_is_an_error() {
    let h = Harness::new();
    let mut m = macro_of(Vec::new());
    if let ActionKind::Loop(root) = &mut m.root.kind {
        root.subactions = vec![Action::blank(ActionType::NavigateKey)];
    }
    let runnable = sqyre_next_validate::RunnableMacro::check(&m);
    if let Ok(runnable) = runnable {
        let err = crate::run(&EntityName::new("T"), &runnable, &h.kit()).expect_err("outside");
        assert!(matches!(failed(&err), ActionError::NavigateKeyOutside));
    }
}
