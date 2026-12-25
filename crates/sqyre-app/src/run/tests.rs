//! Tests of running macros: launches, the hotkey chooser and the run Prompt.

use std::path::PathBuf;

use sqyre_domain::{
    kind, Atlas, EntityName, Item, MacroMeta, NameKey, Point, PromptQuestionKind, Resolution,
    SearchArea,
};
use sqyre_executor::Launch;
use sqyre_persist::{InProgram, Op};
use sqyre_ui::{App, Command, Intent, Path, Segment};

use crate::test_support::{app_with_macro, commit_program, fixture_app, tagged_macro};
use crate::view::overlays::{chooser_path, ChooserRow};
use crate::{env, SqyreApp};

/// Two macros on one chord are offered in one chooser;
/// picking one launches it (page-shell, overlay-buttons.md).
#[test]
fn a_shared_chord_opens_the_chooser_and_picking_launches() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    let scope = Path::root();
    let meta = MacroMeta {
        hotkey: vec![sqyre_domain::Key::F1],
        ..MacroMeta::default()
    };
    assert!(app.core.commit(
        vec![Op::create::<MacroMeta>(
            EntityName::<kind::Macro>::new("Mine"),
            meta
        )],
        &scope
    ));
    // Farm gets the same chord as Mine.
    let farm_id = app
        .core
        .library
        .handle
        .library()
        .macros()
        .id(&NameKey::of("Farm"))
        .expect("Farm");
    let farm_target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Macro>(farm_id)
        .expect("target");
    let mut farm_draft = app
        .core
        .library
        .handle
        .library()
        .draft::<MacroMeta>(farm_target)
        .expect("draft");
    farm_draft.value.hotkey = vec![sqyre_domain::Key::F1];
    assert!(app.core.commit(vec![Op::update(farm_draft)], &scope));
    app.refresh_derived();
    app.fired_queue.lock().push(EntityName::new("Farm"));
    app.fired_queue.lock().push(EntityName::new("Mine"));
    app.fired_queue.lock().push(EntityName::new("Farm"));
    app.drain_fired();
    assert!(
        app.running.is_none(),
        "a shared chord waits for the chooser, not a launch"
    );
    let headers: Vec<&str> = app
        .chooser_rows
        .iter()
        .filter_map(|row| match row {
            ChooserRow::Header(label) => Some(label.as_str()),
            ChooserRow::Macro(_) => None,
        })
        .collect();
    assert_eq!(headers.len(), 1, "one group: {:?}", app.chooser_rows);
    let macros: Vec<&str> = app
        .chooser_rows
        .iter()
        .filter_map(|row| match row {
            ChooserRow::Macro(name) => Some(name.as_str()),
            ChooserRow::Header(_) => None,
        })
        .collect();
    assert_eq!(macros, ["Farm", "Mine"], "each once, in queue order");
    let pick = app
        .chooser_rows
        .iter()
        .position(|row| matches!(row, ChooserRow::Macro(name) if name == "Mine"))
        .expect("Mine row");
    app.edited(&chooser_path().child(Segment::Index(pick)));
    assert_eq!(
        app.running_macro.as_ref().map(|name| name.as_str()),
        Some("Mine"),
        "picking launched it"
    );
}

/// A chord firing one macro launches it directly, with no
/// chooser in between (overlay-buttons.md).
#[test]
fn a_lone_chord_fire_launches_directly() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    app.fired_queue.lock().push(EntityName::new("Farm"));
    app.drain_fired();
    assert_eq!(
        app.running_macro.as_ref().map(|name| name.as_str()),
        Some("Farm")
    );
    assert!(app.chooser_rows.is_empty(), "no chooser for one macro");
}

/// A run prompt replaced by the next prompt focuses its
/// answer again (surfaces.md): the surface stays open across
/// prompts, and each fresh prompt's first text field takes
/// the keyboard without a click.
#[test]
fn a_replaced_run_prompt_focuses_its_answer_again() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let prompt = app.prompt_service.clone();
    let jobs = app.core.platform.jobs.clone();
    let text_question = |label: &str| sqyre_domain::PromptQuestion {
        label: label.into(),
        variable_name: EntityName::new(label),
        kind: PromptQuestionKind::Text,
    };
    use sqyre_ports::RunPrompt as _;
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    let shown = |harness: &mut sqyre_ui::test::Harness<SqyreApp>, needle: &str| {
        for _ in 0..20 {
            harness.run_steps(2);
            if harness.has_label_contains(needle) {
                return;
            }
        }
        panic!("prompt {needle:?} never showed");
    };
    // First prompt: its answer field takes focus on its own.
    let stop = sqyre_ports::StopSignal::never();
    let first_prompt = prompt.clone();
    let first = text_question("First");
    let job1 = jobs.spawn(move || first_prompt.ask("Pick first", &[first], &stop));
    shown(&mut harness, "Pick first");
    assert!(
        harness.label_is_focused("Answer for First"),
        "the first prompt's answer holds focus"
    );
    harness.type_into_label("Answer for First", "one");
    harness.run_steps(2);
    harness.click_label("Confirm");
    harness.run_steps(2);
    let settled = loop {
        if let Some(outcome) =
            jobs.drain::<Result<sqyre_ports::PromptOutcome, sqyre_ports::PromptError>>(job1)
        {
            break outcome.expect("first prompt asks");
        }
        harness.run_steps(1);
    };
    assert_eq!(
        settled,
        sqyre_ports::PromptOutcome::Answered(vec!["one".into()])
    );

    // The next prompt replaces it on the same surface: the
    // new answer field takes focus again, untouched.
    let stop = sqyre_ports::StopSignal::never();
    let second_prompt = prompt.clone();
    let second = text_question("Second");
    let job2 = jobs.spawn(move || second_prompt.ask("Pick second", &[second], &stop));
    shown(&mut harness, "Pick second");
    assert!(
        harness.label_is_focused("Answer for Second"),
        "the replaced prompt's answer holds focus again"
    );
    let pending_id = harness
        .state()
        .prompt_service
        .pending()
        .expect("pending")
        .id;
    harness.state_mut().prompt_service.cancel(pending_id);
    harness.run_steps(2);
    let settled = loop {
        if let Some(outcome) =
            jobs.drain::<Result<sqyre_ports::PromptOutcome, sqyre_ports::PromptError>>(job2)
        {
            break outcome.expect("second prompt asks");
        }
        harness.run_steps(1);
    };
    assert_eq!(settled, sqyre_ports::PromptOutcome::Cancelled);
}

/// A Prompt answer typed on the surface reaches the waiting
/// run (waiting-actions.md, page-shell).
#[test]
fn a_prompt_answer_reaches_the_waiting_run() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let prompt = app.prompt_service.clone();
    let jobs = app.core.platform.jobs.clone();
    let question = sqyre_domain::PromptQuestion {
        label: "Note".into(),
        variable_name: EntityName::new("Note"),
        kind: PromptQuestionKind::Text,
    };
    use sqyre_ports::RunPrompt as _;
    let stop = sqyre_ports::StopSignal::never();
    let job = jobs.spawn(move || prompt.ask("Pick a note", &[question], &stop));
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    for _ in 0..20 {
        harness.run_steps(2);
        if harness.has_label_contains("Pick a note") {
            break;
        }
    }
    assert!(
        harness.has_label_contains("Pick a note"),
        "the prompt surface shows the question"
    );
    if env::audit_requested() {
        let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
        std::fs::create_dir_all(&kept).expect("audit dir");
        harness
            .screenshot(&kept.join("run-prompt.png"))
            .expect("page renders to a screenshot");
    }
    // Confirm stays disabled while the answer is empty.
    harness.type_into_label("Answer for Note", "hello");
    harness.run_steps(2);
    harness.click_label("Confirm");
    harness.run_steps(2);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let outcome = loop {
        if let Some(outcome) =
            jobs.drain::<Result<sqyre_ports::PromptOutcome, sqyre_ports::PromptError>>(job)
        {
            break outcome.expect("prompt asks");
        }
        assert!(std::time::Instant::now() < deadline, "prompt never settled");
        harness.run_steps(1);
    };
    assert_eq!(
        outcome,
        sqyre_ports::PromptOutcome::Answered(vec!["hello".into()])
    );
}

/// One Prompt with a point, a search-area (with its cells), an
/// item list and an atlas question: each section paints its
/// picker's model, Confirm stays disabled until every answer
/// is non-empty, and each answer is one string in its kind's
/// form (waiting-actions.md). Clicks use bounded frames: the
/// four scroll sections never settle.
#[test]
fn prompt_pickers_answer_every_kind() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    let program_id = commit_program(&mut app, "Game");
    let resolution = Resolution::new(
        std::num::NonZeroU32::new(800).expect("800"),
        std::num::NonZeroU32::new(600).expect("600"),
    );
    let target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Program>(program_id)
        .expect("program target");
    let ops = vec![
        Op::create::<Point>(
            InProgram {
                program: target,
                at: resolution,
                name: EntityName::<kind::Point>::new("Close"),
            },
            Point::default(),
        ),
        Op::create::<SearchArea>(
            InProgram {
                program: target,
                at: resolution,
                name: EntityName::<kind::SearchArea>::new("Grid"),
            },
            SearchArea::default(),
        ),
        Op::create::<Item>(
            InProgram {
                program: target,
                at: (),
                name: EntityName::<kind::Item>::new("Sword"),
            },
            Item::default(),
        ),
        Op::create::<Item>(
            InProgram {
                program: target,
                at: (),
                name: EntityName::<kind::Item>::new("Gem"),
            },
            Item::default(),
        ),
        Op::create::<Atlas>(
            InProgram {
                program: target,
                at: (),
                name: EntityName::<kind::Atlas>::new("Grid"),
            },
            Atlas::default(),
        ),
    ];
    assert!(app.core.commit(ops, &Path::root()));
    app.refresh_derived();

    let prompt = app.prompt_service.clone();
    let jobs = app.core.platform.jobs.clone();
    let question =
        |label: &str, variable: &str, kind: PromptQuestionKind| sqyre_domain::PromptQuestion {
            label: label.into(),
            variable_name: EntityName::new(variable),
            kind,
        };
    let questions = vec![
        question("Where", "Spot", PromptQuestionKind::Point),
        question("Area", "Area", PromptQuestionKind::SearchArea),
        question("Loot", "Loot", PromptQuestionKind::Item),
        question("Map", "Map", PromptQuestionKind::Atlas),
    ];
    use sqyre_ports::RunPrompt as _;
    let stop = sqyre_ports::StopSignal::never();
    let job = jobs.spawn(move || prompt.ask("Pick one", &questions, &stop));
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    for _ in 0..20 {
        harness.run_steps(2);
        if harness.has_label_contains("Pick one") {
            break;
        }
    }
    assert!(harness.has_label_contains("Pick one"), "the prompt shows");
    // Confirm does nothing while any answer is empty.
    harness.click_label_after_steps("Confirm", 2);
    harness.run_steps(2);
    assert!(
        harness.has_label_contains("Pick one"),
        "Confirm stayed disabled with empty answers"
    );
    harness.click_label_after_steps("Game~Close", 2);
    harness.run_steps(2);
    harness.click_label_after_steps("Game~Grid", 2);
    harness.run_steps(2);
    harness.click_label_after_steps("Cell 1,1", 2);
    harness.run_steps(2);
    harness.click_label_after_steps("Game~Sword", 2);
    harness.run_steps(2);
    harness.click_label_after_steps("Game~Gem", 2);
    harness.run_steps(2);
    harness.click_label_after_steps("Game · Grid", 2);
    harness.run_steps(2);
    harness.click_label_after_steps("Confirm", 2);
    harness.run_steps(2);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let outcome = loop {
        if let Some(outcome) =
            jobs.drain::<Result<sqyre_ports::PromptOutcome, sqyre_ports::PromptError>>(job)
        {
            break outcome.expect("prompt asks");
        }
        assert!(std::time::Instant::now() < deadline, "prompt never settled");
        harness.run_steps(1);
    };
    assert_eq!(
        outcome,
        sqyre_ports::PromptOutcome::Answered(vec![
            "Game~Close".into(),
            "Game~Grid@1,1-1,1".into(),
            "Game~Sword\nGame~Gem".into(),
            "Game~Grid".into(),
        ])
    );
}

/// The running mark follows the run, not the selection:
/// selecting another macro mid-run keeps the mark, and Stop
/// acts on the run (S8, page-shell step 4).
#[test]
fn selecting_another_macro_mid_run_keeps_the_running_mark() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    let scope = Path::root();
    assert!(app.core.commit(
        vec![Op::create::<MacroMeta>(
            EntityName::<kind::Macro>::new("Mine"),
            MacroMeta::default(),
        )],
        &scope
    ));
    app.refresh_derived();
    let mine_id = app
        .core
        .library
        .handle
        .library()
        .macros()
        .id(&NameKey::of("Mine"))
        .expect("Mine");
    let job = app.core.platform.jobs.spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(30));
    });
    app.running = Some(job);
    app.running_macro = Some(EntityName::<kind::Macro>::new("Farm"));
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(
        harness.has_label_contains("Running Farm"),
        "the mark shows on the running macro"
    );
    assert!(harness.has_label("Stop"), "the Stop button shows");
    // Driven by intent, not click: the spinner never settles,
    // so a click's run-to-settle would exceed its step budget.
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::macro_(mine_id))]);
    harness.run_steps(2);
    assert_eq!(
        harness.state().selected_macro,
        Some(mine_id),
        "Mine is selected now"
    );
    assert!(
        harness.has_label_contains("Running Farm"),
        "selecting another macro kept the mark on the run"
    );
    harness
        .state_mut()
        .apply(vec![Intent::Run(Path::root(), Command::StopRun)]);
    harness.run_steps(2);
    assert!(
        harness
            .state()
            .core
            .platform
            .bridges
            .stop
            .signal()
            .is_stopped(),
        "Stop acted on the run, not the selection"
    );
}

/// Hotkey and toolbar launches of a macro that cannot run
/// give the same error (I4 at the app's layer, page-shell
/// step 4): one launch function, one `RunKit`.
#[test]
fn toolbar_and_hotkey_launches_of_an_invalid_macro_give_the_same_error() {
    use sqyre_domain::VariableType;
    let mut messages = Vec::new();
    for origin in [Launch::Toolbar, Launch::Hotkey] {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Bad", &[]);
        let macro_id = app.macro_names[0].0;
        assert!(
            app.macro_names[0].2,
            "Bad starts out runnable: {:?}",
            app.macro_names
        );
        let target = app
            .core
            .library
            .handle
            .library()
            .target::<kind::Macro>(macro_id)
            .expect("target");
        let decl = sqyre_domain::VariableDecl {
            type_: VariableType::Number,
            initial_value: "abc".to_string(),
            ..sqyre_domain::VariableDecl::default()
        };
        assert!(app.core.commit(
            vec![Op::create::<sqyre_domain::VariableDecl>(
                sqyre_persist::InMacro {
                    macro_: target,
                    name: EntityName::<kind::Variable>::new("count"),
                },
                decl,
            )],
            &Path::root()
        ));
        app.refresh_derived();
        assert!(
            !app.macro_names[0].2,
            "the bad Number start makes it unrunnable"
        );
        app.launch_named(&EntityName::<kind::Macro>::new("Bad"), origin);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            app.poll_jobs();
            if app.running.is_none() {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the launch job never settled"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let scope = Path::macro_(macro_id);
        let found: Vec<String> = app
            .core
            .report
            .problems
            .lock()
            .iter()
            .filter(|problem| problem.scope == scope)
            .map(|problem| problem.message.clone())
            .collect();
        assert_eq!(found.len(), 1, "one launch error at the macro: {found:?}");
        messages.push(found.into_iter().next().expect("one message"));
    }
    assert_eq!(
        messages[0], messages[1],
        "toolbar and hotkey surface the same error: {messages:?}"
    );
    assert!(
        messages[0].contains("Bad"),
        "the error names the macro: {}",
        messages[0]
    );
}

/// Every launch lets go of the pointer on the UI thread before the run's
/// thread starts, and that thread waits for it before the first action
/// (playback-input.md).
#[test]
fn a_launch_clears_the_mouse_then_settles_before_the_run() {
    use sqyre_ports::test_support::{RecordingInput, Sent};
    for origin in [Launch::Toolbar, Launch::Hotkey, Launch::Overlay] {
        let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
        let held = std::sync::Arc::new(RecordingInput::new());
        app.core.platform.adapters.held = held.clone();
        app.launch_named(&EntityName::<kind::Macro>::new("Farm"), origin);
        assert_eq!(
            held.sent().first(),
            Some(&Sent::ClearForRun),
            "cleared before the launch returns to the UI"
        );
        let job = app.running.expect("running");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !app.core.platform.jobs.is_done(job) {
            assert!(std::time::Instant::now() < deadline, "the run never ended");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let sent = held.sent();
        assert_eq!(sent[..2], [Sent::ClearForRun, Sent::SettleForRun]);
        assert!(!sent[2..].contains(&Sent::ClearForRun), "once: {sent:?}");
    }
}
