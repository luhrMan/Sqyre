use crate::test_support::{action, macro_of, ms, nz, with_general, Event, FlakyCapturer, Harness};
use crate::{Launch, RunError};
use sqyre_domain::{
    Action, ActionKind, Condition, ConditionClause, ConditionOperator, Conditional, Count,
    EntityName, FocusWindow, Key, Loop, LoopJump, LoopJumpMode, MatchMode, Millis, MouseButton,
    Move, Press, PressInput, PressState, Prompt, PromptQuestion, RunMacro, ScalarValue, Scroll,
    ScrollDirection, SetVariable, Type, VariableAssignment, Wait, WaitMode,
};
use sqyre_ports::test_support::{window, Sent};
use sqyre_ports::{
    FocusError, LookupError, Motion, PromptOutcome, Stroke, WaitOutcome, WindowFocuser, WindowInfo,
};
use sqyre_validate::{RunnableMacro, ValidateError};
use std::num::NonZeroU32;
use std::sync::atomic::Ordering;
use std::sync::Arc;

fn set(name: &str, value: ScalarValue) -> Action {
    action(ActionKind::SetVariable(SetVariable {
        assignments: vec![VariableAssignment::new(name, value)],
    }))
}

fn run_macro(name: &str) -> Action {
    action(ActionKind::RunMacro(RunMacro {
        macro_name: EntityName::new(name),
    }))
}

fn timed(ms: i64) -> Action {
    action(ActionKind::Wait(Wait {
        mode: WaitMode::Timed,
        time: Millis(ScalarValue::Int(ms)),
        message: String::new(),
        continue_key: Vec::new(),
    }))
}

fn looped(count: Option<Count>, condition: Option<Condition>, subactions: Vec<Action>) -> Action {
    action(ActionKind::Loop(Loop {
        count,
        name: "loop".into(),
        condition,
        subactions,
    }))
}

fn jump(mode: LoopJumpMode) -> Action {
    action(ActionKind::LoopJump(LoopJump { mode }))
}

fn when(left: &str, op: ConditionOperator, right: &str) -> Condition {
    Condition {
        match_mode: MatchMode::All,
        clauses: vec![ConditionClause {
            left: ScalarValue::String(left.into()),
            operator: op,
            right: ScalarValue::String(right.into()),
        }],
    }
}

fn checked(actions: Vec<Action>) -> RunnableMacro {
    RunnableMacro::check(&macro_of(actions)).expect("valid")
}

fn invalid() -> LookupError {
    LookupError::Invalid {
        name: EntityName::new("Broken"),
        source: Arc::new(ValidateError::EmptyName),
    }
}

#[test]
fn every_launch_gives_the_same_error_for_a_macro_that_cannot_run() {
    let mut h = Harness::new();
    h.lookup = h
        .lookup
        .clone()
        .with("Broken", Err(invalid()))
        .with("Caller", Ok(checked(vec![run_macro("Broken")])));
    let kit = h.kit();
    let name = EntityName::new("Broken");
    for launch in [
        Launch::Hotkey,
        Launch::Toolbar,
        Launch::Overlay,
        Launch::RunMacro,
    ] {
        let err = kit.launch(launch, &name).expect_err("cannot run");
        assert!(
            matches!(&err, RunError::InvalidMacro { name, .. } if name.as_str() == "Broken"),
            "{launch}: {err:?}"
        );
    }
    let err = kit
        .launch(Launch::Toolbar, &EntityName::new("Caller"))
        .expect_err("its sub-macro cannot run");
    assert!(
        matches!(&err, RunError::InvalidMacro { name, .. } if name.as_str() == "Broken"),
        "Run Macro names the sub-macro: {err:?}"
    );
    let err = kit
        .launch(Launch::Hotkey, &EntityName::new("Gone"))
        .expect_err("missing");
    assert!(matches!(&err, RunError::MissingMacro { name } if name.as_str() == "Gone"));
    assert!(err.to_string().contains("Gone"));
}

#[test]
fn run_macro_refuses_a_cycle_and_names_the_stack() {
    let mut h = Harness::new();
    h.lookup = h
        .lookup
        .clone()
        .with("A", Ok(checked(vec![run_macro("B")])))
        .with("B", Ok(checked(vec![run_macro("a")])));
    let err = h
        .kit()
        .launch(Launch::Hotkey, &EntityName::new("A"))
        .expect_err("a cycle");
    let RunError::Cycle { stack } = &err else {
        panic!("{err:?}");
    };
    let names: Vec<&str> = stack.iter().map(|n| n.as_str()).collect();
    assert_eq!(names, ["A", "B", "a"]);
    assert!(err.to_string().contains("again"));
}

#[test]
fn run_macro_stops_at_the_depth_limit() {
    let mut h = Harness::new();
    h.options.run_macro_depth = NonZeroU32::new(3).expect("3");
    let mut lookup = h.lookup.clone();
    for i in 0..5 {
        lookup = lookup.with(
            &format!("M{i}"),
            Ok(checked(vec![run_macro(&format!("M{}", i + 1))])),
        );
    }
    h.lookup = lookup.with("M5", Ok(checked(Vec::new())));
    let err = h
        .kit()
        .launch(Launch::Toolbar, &EntityName::new("M0"))
        .expect_err("too deep");
    assert!(
        matches!(err, RunError::DepthExceeded { max } if max.get() == 3),
        "{err:?}"
    );

    h.options.run_macro_depth = NonZeroU32::new(6).expect("6");
    h.kit()
        .launch(Launch::Toolbar, &EntityName::new("M0"))
        .expect("six deep is allowed");
}

#[test]
fn a_sub_macro_runs_with_its_own_variables() {
    let mut h = Harness::new();
    h.lookup = h.lookup.clone().with(
        "Inner",
        Ok(checked(vec![set("Inner", ScalarValue::Int(2))])),
    );
    h.run(vec![
        set("Outer", ScalarValue::Int(1)),
        run_macro("Inner"),
        set("After", ScalarValue::String("{Outer}".into())),
    ])
    .expect("runs");
    assert_eq!(h.var("After").as_deref(), Some("1"));
}

#[test]
fn run_macro_finds_its_macro_by_name_key() {
    let mut h = Harness::new();
    h.lookup = h.lookup.clone().with(
        "Straße",
        Ok(checked(vec![action(ActionKind::Type(Type {
            text: "hi".into(),
            delay_ms: Millis(0),
        }))])),
    );
    h.run(vec![run_macro("STRASSE")]).expect("runs");
    let typed = Event::Sent(Sent::Char('h'));
    assert!(h.timeline.events().contains(&typed), "Straße's action ran");
}

#[test]
fn the_delays_follow_each_action_by_its_kind() {
    let h = Harness::new();
    let mut m = macro_of(vec![
        action(ActionKind::Move(Move {
            point: sqyre_domain::CoordRef::parse("Game~Spot"),
            smooth: false,
            smooth_low: 0.0,
            smooth_high: 0.0,
            smooth_delay_ms: Millis(0),
        })),
        action(ActionKind::Press(Press {
            input: PressInput::Button(MouseButton::Left),
            state: PressState::Tap,
        })),
        action(ActionKind::Scroll(Scroll {
            direction: ScrollDirection::Down,
        })),
        action(ActionKind::Press(Press {
            input: PressInput::Key(Key::A),
            state: PressState::Tap,
        })),
        action(ActionKind::Type(Type {
            text: "hi".into(),
            delay_ms: Millis(5),
        })),
        timed(50),
    ]);
    m.meta.global_delay = 1;
    m.meta.mouse_delay = 20;
    m.meta.keyboard_delay = 30;
    let mut h = h;
    h.program("Game", &[("Spot", 10, 20)], &[]);
    h.run_macro(m).expect("runs");
    let down = |b| Event::Sent(Sent::Button(b, Stroke::Down));
    let up = |b| Event::Sent(Sent::Button(b, Stroke::Up));
    let scroll = Event::Sent(Sent::Scroll(ScrollDirection::Down));
    assert_eq!(
        h.timeline.events(),
        [
            Event::Sent(Sent::Move {
                x: 10,
                y: 20,
                motion: Motion::Jump
            }),
            ms(1),
            ms(20),
            down(MouseButton::Left),
            ms(20),
            up(MouseButton::Left),
            ms(1),
            ms(20),
            scroll,
            ms(1),
            ms(20),
            Event::Sent(Sent::Key(Key::A, Stroke::Down)),
            Event::Sent(Sent::Key(Key::A, Stroke::Up)),
            ms(1),
            ms(30),
            Event::Sent(Sent::Char('h')),
            ms(5),
            Event::Sent(Sent::Char('i')),
            ms(1),
            ms(30),
            ms(50),
            ms(1),
            Event::Sent(Sent::ReleaseAll),
        ]
    );
}

#[test]
fn a_loop_runs_its_count_and_break_and_continue_end_a_pass_or_the_loop() {
    let h = Harness::new();
    h.run(vec![
        set("N", ScalarValue::Int(0)),
        set("Seen", ScalarValue::String(String::new())),
        looped(
            Some(Count::Times(5)),
            None,
            vec![
                set("N", ScalarValue::String("{N} + 1".into())),
                action(ActionKind::Conditional(Conditional {
                    name: "skip 2".into(),
                    condition: when("{N}", ConditionOperator::Equals, "2"),
                    subactions: vec![jump(LoopJumpMode::Continue)],
                    else_actions: Vec::new(),
                })),
                action(ActionKind::Conditional(Conditional {
                    name: "stop at 4".into(),
                    condition: when("{N}", ConditionOperator::Equals, "4"),
                    subactions: vec![jump(LoopJumpMode::Break)],
                    else_actions: Vec::new(),
                })),
                set("Seen", ScalarValue::String("{Seen}{N}".into())),
            ],
        ),
    ])
    .expect("runs");
    assert_eq!(h.var("Seen").as_deref(), Some("13"));
    assert_eq!(h.var("N").as_deref(), Some("4"));
}

#[test]
fn an_empty_count_runs_to_the_loop_limit_and_a_condition_ends_it_early() {
    let mut h = Harness::new();
    h.options.loop_limit = NonZeroU32::new(7).expect("7");
    h.run(vec![
        set("N", ScalarValue::Int(0)),
        looped(
            None,
            None,
            vec![set("N", ScalarValue::String("{N} + 1".into()))],
        ),
        set("M", ScalarValue::Int(0)),
        looped(
            None,
            Some(when("{M}", ConditionOperator::LessThan, "3")),
            vec![set("M", ScalarValue::String("{M} + 1".into()))],
        ),
    ])
    .expect("runs");
    assert_eq!(h.var("N").as_deref(), Some("7"));
    assert_eq!(h.var("M").as_deref(), Some("3"));
}

#[test]
fn a_loop_count_of_zero_runs_nothing_and_an_expression_evaluates_at_the_start() {
    let h = Harness::new();
    h.run(vec![
        set("N", ScalarValue::Int(0)),
        looped(
            Some(Count::Times(0)),
            None,
            vec![set("N", ScalarValue::String("{N} + 1".into()))],
        ),
        set("M", ScalarValue::Int(2)),
        looped(
            Some(Count::Expr("{M}*2".into())),
            None,
            vec![set("M", ScalarValue::String("{M} + 1".into()))],
        ),
    ])
    .expect("runs");
    assert_eq!(h.var("N").as_deref(), Some("0"), "zero passes ran");
    // {M}*2 is evaluated once when the loop starts (M = 2, so 4 passes);
    // re-evaluating per pass would grow without bound to the loop limit.
    assert_eq!(h.var("M").as_deref(), Some("6"), "four passes ran");
}

#[test]
fn a_conditional_runs_else_only_when_else_is_on() {
    let h = Harness::new();
    let mut cond = action(ActionKind::Conditional(Conditional {
        name: "c".into(),
        condition: when("a", ConditionOperator::Equals, "b"),
        subactions: vec![set("Then", ScalarValue::Int(1))],
        else_actions: vec![set("Else", ScalarValue::Int(1))],
    }));
    cond.flags.else_enabled = Some(false);
    h.run(vec![cond.clone()]).expect("runs");
    assert_eq!(h.var("Else"), None, "else is off");
    cond.flags.else_enabled = Some(true);
    h.run(vec![cond]).expect("runs");
    assert_eq!(h.var("Else").as_deref(), Some("1"));
    assert_eq!(h.var("Then"), None);
}

#[test]
fn a_disabled_action_is_skipped() {
    let h = Harness::new();
    let mut off = set("Off", ScalarValue::Int(1));
    off.flags.disabled = true;
    h.run(vec![off.clone(), set("On", ScalarValue::Int(1))])
        .expect("runs");
    assert_eq!(h.var("Off"), None);
    assert_eq!(h.var("On").as_deref(), Some("1"));
    assert!(h.lines(&off).iter().any(|l| l.contains("skipped")));
}

#[test]
fn a_stop_during_a_timed_wait_ends_the_run_without_an_error() {
    let h = Harness::new();
    h.stop_after_sleeps(1);
    h.run(vec![timed(10_000), set("After", ScalarValue::Int(1))])
        .expect("a stop is not an error");
    assert_eq!(h.var("After"), None);
    assert_eq!(
        h.timeline.sent(),
        [Sent::ReleaseAll],
        "held inputs are let go"
    );
}

#[test]
fn a_stop_during_a_continue_key_wait_ends_the_run() {
    let mut h = Harness::new();
    h.waiter = Arc::new(sqyre_ports::test_support::ScriptedWaiter::new(vec![
        Ok(WaitOutcome::Done(0)),
        Ok(WaitOutcome::Stopped),
    ]));
    let wait = action(ActionKind::Wait(Wait {
        mode: WaitMode::ContinueKey,
        time: Millis(ScalarValue::Int(0)),
        message: "Ready {Who}".into(),
        continue_key: vec![Key::F2],
    }));
    h.run(vec![
        wait.clone(),
        set("Once", ScalarValue::Int(1)),
        wait.clone(),
        set("Twice", ScalarValue::Int(1)),
    ])
    .expect("a stop is not an error");
    assert_eq!(h.var("Once").as_deref(), Some("1"));
    assert_eq!(h.var("Twice"), None);
    assert!(h
        .lines(&wait)
        .iter()
        .any(|l| l.contains("f2") && l.contains("Ready {Who}")));
}

#[test]
fn a_stop_raised_while_a_chord_is_awaited_ends_the_run() {
    let mut h = Harness::new();
    h.waiter = Arc::new(sqyre_ports::test_support::ScriptedWaiter::new(vec![Ok(
        WaitOutcome::Done(0),
    )]));
    h.stop.store(true, Ordering::SeqCst);
    h.run(vec![set("Never", ScalarValue::Int(1))])
        .expect("stopped");
    assert_eq!(h.var("Never"), None);
}

fn prompt() -> Action {
    action(ActionKind::Prompt(Prompt {
        message: "Pick".into(),
        questions: vec![PromptQuestion {
            label: "Where".into(),
            variable_name: EntityName::new("Spot"),
            kind: Default::default(),
            ..Default::default()
        }],
    }))
}

#[test]
fn a_prompt_writes_its_answers_and_cancel_stops_the_run() {
    let mut h = Harness::new();
    h.prompt = Arc::new(sqyre_ports::test_support::ScriptedPrompt::new(vec![
        Ok(PromptOutcome::Answered(vec!["Game~Spot".into()])),
        Ok(PromptOutcome::Cancelled),
    ]));
    let p = prompt();
    h.run(vec![p.clone(), set("After", ScalarValue::Int(1))])
        .expect("answered");
    assert_eq!(h.var("Spot").as_deref(), Some("Game~Spot"));
    assert!(
        !h.lines(&p).iter().any(|l| l.contains("Game~Spot")),
        "an answer is typed text: never logged"
    );
    h.run(vec![p, set("Cancelled", ScalarValue::Int(1))])
        .expect("cancel is a stop");
    assert_eq!(h.var("Cancelled"), None);
}

/// Cancel writes nothing (waiting-actions.md): a variable the prompt
/// would have answered keeps the value it already held.
#[test]
fn a_cancelled_prompt_writes_nothing() {
    let mut h = Harness::new();
    h.prompt = Arc::new(sqyre_ports::test_support::ScriptedPrompt::new(vec![Ok(
        PromptOutcome::Cancelled,
    )]));
    h.run(vec![
        set("Spot", ScalarValue::String("old".into())),
        prompt(),
    ])
    .expect("cancel is a stop");
    assert_eq!(
        h.var("Spot").as_deref(),
        Some("old"),
        "the prompt's variable is untouched"
    );
}

#[test]
fn a_prompt_stopped_or_answered_short_does_not_write() {
    let mut h = Harness::new();
    h.prompt = Arc::new(sqyre_ports::test_support::ScriptedPrompt::new(vec![
        Ok(PromptOutcome::Answered(Vec::new())),
        Ok(PromptOutcome::Stopped),
    ]));
    let err = h.run(vec![prompt()]).expect_err("short");
    assert!(err.to_string().contains("Prompt"), "{err}");
    h.run(vec![prompt(), set("After", ScalarValue::Int(1))])
        .expect("stopped");
    assert_eq!(h.var("After"), None);
}

/// For a [`Desk`]: every window closes once one is asked to the front.
const CLOSES: usize = usize::MAX;

/// More looks than a run makes in three seconds.
const LONG: usize = 200;

/// A desktop where Sqyre comes to the front to ask, and a window asked
/// to the front gets there `after` that many looks, or [`CLOSES`] first.
struct Desk {
    front: parking_lot::Mutex<WindowInfo>,
    coming: parking_lot::Mutex<Option<(WindowInfo, usize)>>,
    after: usize,
    refuses: bool,
    answer: PromptOutcome,
}

impl WindowFocuser for Desk {
    fn list(&self) -> Result<Vec<WindowInfo>, FocusError> {
        if self.after == CLOSES && self.coming.lock().is_some() {
            return Ok(Vec::new());
        }
        Ok(vec![
            window("Game", "game", "/games/game"),
            window("Sqyre", "sqyre", "/opt/sqyre"),
        ])
    }

    fn active(&self) -> Result<Option<WindowInfo>, FocusError> {
        let mut coming = self.coming.lock();
        match coming.take() {
            Some((window, 0)) => *self.front.lock() = window,
            Some((window, looks)) => *coming = Some((window, looks - 1)),
            None => {}
        }
        Ok(Some(self.front.lock().clone()))
    }

    fn activate(&self, window: &WindowInfo) -> Result<(), FocusError> {
        if self.refuses {
            return Err(FocusError::Unsupported);
        }
        *self.coming.lock() = Some((window.clone(), self.after));
        Ok(())
    }
}

impl sqyre_ports::RunPrompt for Desk {
    fn ask(
        &self,
        _message: &str,
        _questions: &[PromptQuestion],
        _stop: &sqyre_ports::StopSignal,
    ) -> Result<PromptOutcome, sqyre_ports::PromptError> {
        *self.front.lock() = window("Sqyre", "sqyre", "/opt/sqyre");
        Ok(self.answer.clone())
    }
}

/// Run a Prompt, then set After, with the game in front of `desk`: the
/// window in front at the end, and what the Prompt logged.
fn asked_over_a_game(h: &Harness, after: usize, refuses: bool, cancel: bool) -> (String, String) {
    let answer = if cancel {
        PromptOutcome::Cancelled
    } else {
        PromptOutcome::Answered(vec!["Game~Spot".into()])
    };
    on_a_desk(h, after, refuses, answer, &[prompt()])
}

/// Run `actions`, then set After, with the game in front of a [`Desk`]:
/// the window in front at the end, and what the last of them logged.
fn on_a_desk(
    h: &Harness,
    after: usize,
    refuses: bool,
    answer: PromptOutcome,
    actions: &[Action],
) -> (String, String) {
    let desk = Arc::new(Desk {
        front: parking_lot::Mutex::new(window("Game", "game", "/games/game")),
        coming: parking_lot::Mutex::default(),
        after,
        refuses,
        answer,
    });
    let mut kit = h.kit();
    kit.services.windows = desk.clone();
    kit.services.prompt = desk.clone();
    let mut all = actions.to_vec();
    all.push(set("After", ScalarValue::Int(1)));
    crate::run(&EntityName::new("Test"), &checked(all), &kit).expect("runs");
    let front = desk.front.lock().title.clone();
    (front, h.lines(actions.last().expect("one")).join("; "))
}

/// Focus Window, by name and back to the one before, goes on once its
/// window is in front, however long that takes, or cannot be any more
/// (window-focus.md).
#[test]
fn a_focused_window_is_in_front_before_the_next_action() {
    let to = |title: &str, path: &str, previous| {
        action(ActionKind::FocusWindow(FocusWindow {
            process_path: path.into(),
            window_title: title.into(),
            previous,
        }))
    };
    let there = [to("Sqyre", "/opt/sqyre", false)];
    let back = [there[0].clone(), to("", "", true)];
    for (actions, front) in [(&there[..], "Sqyre"), (&back[..], "Game")] {
        let h = Harness::new();
        let (now, log) = on_a_desk(&h, LONG, false, PromptOutcome::Stopped, actions);
        assert_eq!(now, front, "waited for");
        assert_eq!(log.matches("Waiting for").count(), 1, "{log}");
        assert!(!log.contains("did not come"), "{log}");
        assert_eq!(h.var("After").as_deref(), Some("1"));
    }
    let h = Harness::new();
    let (_, log) = on_a_desk(&h, CLOSES, false, PromptOutcome::Stopped, &there);
    assert!(log.contains("did not come to the front"), "{log}");
    assert_eq!(h.var("After").as_deref(), Some("1"), "it goes on");
    let h = Harness::new();
    h.stop_after_sleeps(2);
    on_a_desk(&h, LONG, false, PromptOutcome::Stopped, &there);
    assert_eq!(h.var("After"), None, "a stop ends the wait");
}

/// The window a Prompt took the front from is there again before the next
/// action (waiting-actions.md), and stays behind when it is cancelled.
#[test]
fn an_answered_prompt_returns_to_the_window_before_it() {
    let h = Harness::new();
    let (front, log) = asked_over_a_game(&h, LONG, false, false);
    assert_eq!(front, "Game", "waited for");
    assert!(log.contains("Returned to Game"), "{log}");
    assert_eq!(h.var("After").as_deref(), Some("1"));

    let h = Harness::new();
    let (front, _) = asked_over_a_game(&h, 0, false, true);
    assert_eq!(front, "Sqyre", "cancelled");
    assert_eq!(h.var("After"), None);
}

#[test]
fn a_window_that_does_not_return_is_logged_and_the_run_goes_on() {
    for (after, refuses, says) in [
        (CLOSES, false, "did not come to the front"),
        (0, true, "Could not return to Game"),
    ] {
        let h = Harness::new();
        let (_, log) = asked_over_a_game(&h, after, refuses, false);
        assert!(log.contains(says), "{log}");
        assert_eq!(h.var("After").as_deref(), Some("1"));
    }
    let h = Harness::new();
    h.stop_after_sleeps(2);
    asked_over_a_game(&h, LONG, false, false);
    assert_eq!(h.var("After"), None, "a stop ends the wait");
}

#[test]
fn an_action_error_names_the_macro_and_the_action() {
    let h = Harness::new();
    let bad = set("X", ScalarValue::String("{Missing}".into()));
    let err = h.run(vec![bad.clone()]).expect_err("unresolved");
    let RunError::Action { macro_, action, .. } = &err else {
        panic!("{err:?}");
    };
    assert_eq!((macro_.as_str(), *action), ("Test", bad.id));
    assert!(std::error::Error::source(&err).is_some());
}

#[test]
fn the_run_shows_its_variables_and_the_monitor_sizes() {
    let h = Harness::new();
    h.run(Vec::new()).expect("runs");
    assert_eq!(h.var("monitor1Width").as_deref(), Some("1000"));
    assert_eq!(h.var("monitor1Height").as_deref(), Some("800"));
}

#[test]
fn held_inputs_stay_down_when_release_is_off() {
    let mut h = Harness::new();
    h.options.release_held_inputs = false;
    h.run(Vec::new()).expect("runs");
    assert!(h.timeline.sent().is_empty());
}

#[test]
fn the_cursor_goes_back_after_a_run_when_asked_to() {
    let back = Sent::Move {
        x: 7,
        y: 9,
        motion: Motion::Jump,
    };
    for (restore, sent) in [
        (true, vec![Sent::ReleaseAll, back]),
        (false, vec![Sent::ReleaseAll]),
    ] {
        let mut h = Harness::new();
        h.cursor = Some((7, 9));
        h.options.restore_cursor = restore;
        h.run(Vec::new()).expect("runs");
        assert_eq!(h.timeline.sent(), sent);
    }
}

#[test]
fn a_run_that_cannot_let_go_or_put_the_cursor_back_says_so_in_its_log() {
    let mut h = Harness::new();
    h.cursor = Some((7, 9));
    h.broken_input = true;
    h.options.restore_cursor = true;
    let farm = checked(Vec::new());
    let root = farm.root.id;
    h.lookup = h.lookup.clone().with("Farm", Ok(farm));
    h.kit()
        .launch(Launch::Toolbar, &EntityName::new("Farm"))
        .expect("the macro itself ran");
    let lines: Vec<String> = h
        .log
        .entries_for(root)
        .iter()
        .flat_map(sqyre_ports::LogEntry::lines)
        .collect();
    for said in [
        "Could not let go of held inputs: ",
        "Could not put the cursor back: ",
    ] {
        assert!(lines.iter().any(|l| l.starts_with(said)), "{lines:?}");
    }
}

#[test]
fn a_launch_runs_the_macro_as_the_library_spells_it_and_logs_where_it_started() {
    let mut h = Harness::new();
    let farm = checked(vec![set("Ran", ScalarValue::Int(1))]);
    let root = farm.root.id;
    h.lookup = h.lookup.clone().with("Farm", Ok(farm));
    let kit = h.kit();
    assert_eq!(kit.options().loop_limit, h.options.loop_limit);
    for (launch, said) in [
        (Launch::Hotkey, "its hotkey"),
        (Launch::Toolbar, "the toolbar"),
        (Launch::Overlay, "an overlay button"),
        (Launch::RunMacro, "Run Macro"),
    ] {
        h.log.clear();
        kit.launch(launch, &EntityName::new("FARM")).expect("runs");
        let lines: Vec<String> = h
            .log
            .entries_for(root)
            .iter()
            .flat_map(sqyre_ports::LogEntry::lines)
            .collect();
        assert!(lines.contains(&format!("Started from {said}")), "{lines:?}");
    }
    assert_eq!(h.var("Ran").as_deref(), Some("1"));
}

/// A prompt whose dialog code has a defect.
struct PanickingPrompt;

impl sqyre_ports::RunPrompt for PanickingPrompt {
    fn ask(
        &self,
        _message: &str,
        _questions: &[PromptQuestion],
        _stop: &sqyre_ports::StopSignal,
    ) -> Result<PromptOutcome, sqyre_ports::PromptError> {
        panic!("dialog broke")
    }
}

#[test]
fn a_run_that_panics_ends_with_an_error_and_lets_its_inputs_go() {
    let mut h = Harness::new();
    h.lookup = h.lookup.clone().with("Farm", Ok(checked(vec![prompt()])));
    let mut kit = h.kit();
    kit.services.prompt = Arc::new(PanickingPrompt);
    let err = kit
        .launch(Launch::Toolbar, &EntityName::new("Farm"))
        .expect_err("the run panicked");
    assert_eq!(
        err.to_string(),
        "Sqyre failed while running Farm: dialog broke"
    );
    assert_eq!(h.timeline.sent(), [Sent::ReleaseAll]);
}

/// A capturer that says whether the screen is held.
struct HeldCapturer(Arc<sqyre_ports::SpanCounter>);

impl sqyre_ports::ScreenCapturer for HeldCapturer {
    fn hold(&self) -> sqyre_ports::HeldSpan {
        sqyre_ports::OverlayDetection::enter(&self.0)
    }

    fn virtual_bounds(&self) -> Result<sqyre_ports::DesktopRect, sqyre_ports::CaptureError> {
        Err(sqyre_ports::CaptureError::Unsupported)
    }

    fn capture(
        &self,
        _: sqyre_ports::DesktopRect,
        _: sqyre_ports::Freshness,
    ) -> Result<sqyre_ports::Capture, sqyre_ports::CaptureError> {
        Err(sqyre_ports::CaptureError::Unsupported)
    }

    fn set_buttons_in_detection(&self, _include: bool) {}
}

/// Notes whether the screen is held when it asks, then breaks the run off.
struct HoldAsked(
    Arc<sqyre_ports::SpanCounter>,
    Arc<parking_lot::Mutex<Vec<bool>>>,
);

impl sqyre_ports::RunPrompt for HoldAsked {
    fn ask(
        &self,
        _message: &str,
        _questions: &[PromptQuestion],
        _stop: &sqyre_ports::StopSignal,
    ) -> Result<PromptOutcome, sqyre_ports::PromptError> {
        self.1.lock().push(self.0.held());
        panic!("dialog broke")
    }
}

#[test]
fn a_run_holds_the_screen_until_it_ends_however_it_ends() {
    let mut h = Harness::new();
    h.lookup = h.lookup.clone().with("Farm", Ok(checked(vec![prompt()])));
    let holds = sqyre_ports::SpanCounter::new(|| {}, || {});
    let asked = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let mut kit = h.kit();
    kit.services.capturer = Arc::new(HeldCapturer(Arc::clone(&holds)));
    kit.services.prompt = Arc::new(HoldAsked(Arc::clone(&holds), Arc::clone(&asked)));
    assert!(!holds.held());
    kit.launch(Launch::Toolbar, &EntityName::new("Farm"))
        .expect_err("the run panicked");
    assert_eq!(*asked.lock(), [true]);
    assert!(!holds.held());
}

#[test]
fn a_run_starts_with_an_empty_log_and_no_variables_and_forgets_its_templates() {
    let mut h = Harness::new();
    let first = checked(vec![set("Old", ScalarValue::Int(1))]);
    let first_root = first.root.id;
    h.lookup = h
        .lookup
        .clone()
        .with("First", Ok(first))
        .with("Second", Ok(checked(Vec::new())));
    let kit = h.kit();
    kit.launch(Launch::Toolbar, &EntityName::new("First"))
        .expect("runs");
    assert!(!h.log.entries_for(first_root).is_empty());
    assert_eq!(h.var("Old").as_deref(), Some("1"));
    assert_eq!(h.templates.forgotten(), 1);

    kit.launch(Launch::Toolbar, &EntityName::new("Second"))
        .expect("runs");
    assert!(h.log.entries_for(first_root).is_empty());
    assert_eq!(h.var("Old"), None);
}

/// Before a run starts, capture is told how close together its looks can be,
/// so it can pick a way that keeps up; it is told nothing once the run ends.
#[test]
fn a_run_says_how_close_together_its_looks_can_be() {
    use sqyre_domain::{ActionType, RepeatMode};
    let look = |mode, interval: Option<u32>| {
        let mut a = Action::blank(ActionType::FindPixel);
        let wait = &mut a.kind.detection_mut().expect("a detection").wait;
        wait.repeat_mode = mode;
        wait.wait_til_found_interval_ms = Millis(interval.map(nz));
        wait.max_iterations = Some(nz(1));
        a
    };
    let once = || look(RepeatMode::Once, Some(20));
    let repeat = |interval| look(RepeatMode::RepeatUntilFound, interval);
    let off = |mut a: Action| {
        a.flags.disabled = true;
        a
    };
    for (what, actions, closest) in [
        ("one look", vec![once()], None),
        (
            "its own interval",
            vec![once(), repeat(Some(400))],
            Some(400),
        ),
        (
            "the platform's interval",
            vec![once(), repeat(None)],
            Some(100),
        ),
        (
            "the closest of several",
            vec![
                once(),
                repeat(Some(400)),
                looped(Some(Count::Times(1)), None, vec![repeat(Some(200))]),
            ],
            Some(200),
        ),
        ("one that is off", vec![once(), off(repeat(Some(20)))], None),
        (
            "macros it runs, one that runs it again included",
            vec![once(), run_macro("Quick")],
            Some(50),
        ),
    ] {
        let mut h = Harness::new();
        with_general(&mut h);
        let again = off(run_macro("Farm"));
        h.lookup = h
            .lookup
            .clone()
            .with("Farm", Ok(checked(actions)))
            .with("Quick", Ok(checked(vec![repeat(Some(50)), again])));
        let capturer = Arc::new(FlakyCapturer::new(0));
        h.capturer = Arc::clone(&capturer) as _;
        h.kit()
            .launch(Launch::Toolbar, &EntityName::new("Farm"))
            .unwrap_or_else(|e| panic!("{what}: {e}"));
        let closest = closest.map(std::time::Duration::from_millis);
        assert_eq!(
            capturer.paced.lock().first(),
            Some(&Some(closest)),
            "{what}"
        );
        assert_eq!(*capturer.pace.lock(), None, "{what}: the run is over");
    }
}

/// A Prompt's preset reads its variables when the Prompt is reached; an
/// unknown one leaves the answer empty (waiting-actions.md).
#[test]
fn a_presets_variables_are_read_when_asked() {
    let mut vars = sqyre_domain::VariableStore::default();
    let area = ScalarValue::String("Game~Grid@1,1-1,1".into());
    vars.set(EntityName::new("last"), area);
    let question = |area: &str| PromptQuestion {
        kind: sqyre_domain::PromptQuestionKind::SearchAreaOnDesktop,
        preset_search_area: sqyre_domain::CoordRef::parse(area),
        ..Default::default()
    };
    let asked = |area| super::preset_now(&question(area), &vars).preset();
    assert_eq!(asked("{last}"), "Game~Grid@1,1-1,1");
    assert_eq!(asked("Game~Grid"), "Game~Grid");
    assert_eq!(asked("{gone}"), "");
    assert_eq!(
        asked("Game~{last}"),
        "",
        "a variable is the whole reference"
    );
}
