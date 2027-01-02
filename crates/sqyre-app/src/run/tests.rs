//! Tests of running macros: launches, the hotkey chooser and the run Prompt.

use sqyre_domain::{
    kind, Action, ActionKind, Atlas, CoordRef, EntityKind, EntityName, Item, MacroMeta, NameKey,
    Point, ProgramEntityKind, PromptQuestionKind, Resolution, SearchArea,
};
use sqyre_executor::Launch;
use sqyre_persist::{InProgram, Op};
use sqyre_ui::test::{Harness, TestKey};
use sqyre_ui::{App, Command, Intent, JobId, Path, Segment};

use crate::test_support::{
    app_with_macro, commit_grid, commit_program, first_macro, fixture_app, tagged_macro,
};
use crate::view::overlays::{chooser_path, ChooserRow};
use crate::SqyreApp;

/// Have `job` stand for a run of Farm.
fn run_farm(app: &mut SqyreApp, job: JobId) {
    app.run.started(EntityName::new("Farm"), None, job);
}

fn job_of(app: &SqyreApp) -> Option<JobId> {
    app.run.now.as_ref().map(|run| run.job)
}

fn running_name(app: &SqyreApp) -> Option<&str> {
    app.run.now.as_ref().map(|run| run.name.as_str())
}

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
    app.run.fired.lock().push(EntityName::new("Farm"));
    app.run.fired.lock().push(EntityName::new("Mine"));
    app.run.fired.lock().push(EntityName::new("Farm"));
    app.drain_fired();
    assert!(
        !app.run.is_running(),
        "a shared chord waits for the chooser, not a launch"
    );
    let headers: Vec<&str> = app
        .run
        .chooser_rows
        .iter()
        .filter_map(|row| match row {
            ChooserRow::Header(label) => Some(label.as_str()),
            ChooserRow::Macro(_) => None,
        })
        .collect();
    assert_eq!(headers.len(), 1, "one group: {:?}", app.run.chooser_rows);
    let macros: Vec<&str> = app
        .run
        .chooser_rows
        .iter()
        .filter_map(|row| match row {
            ChooserRow::Macro(name) => Some(name.as_str()),
            ChooserRow::Header(_) => None,
        })
        .collect();
    assert_eq!(macros, ["Farm", "Mine"], "each once, in queue order");
    let pick = app
        .run
        .chooser_rows
        .iter()
        .position(|row| matches!(row, ChooserRow::Macro(name) if name == "Mine"))
        .expect("Mine row");
    app.edited(&chooser_path().child(Segment::Index(pick)));
    assert_eq!(running_name(&app), Some("Mine"), "picking launched it");
    assert!(app.run.queue.is_empty(), "Farm does not wait its turn");
}

/// A chord firing one macro launches it directly, with no
/// chooser in between (overlay-buttons.md).
#[test]
fn a_lone_chord_fire_launches_directly() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    app.run.fired.lock().push(EntityName::new("Farm"));
    app.drain_fired();
    assert_eq!(running_name(&app), Some("Farm"));
    assert!(app.run.chooser_rows.is_empty(), "no chooser for one macro");
}

/// A run prompt replaced by the next prompt focuses its
/// answer again (surfaces.md): the surface stays open across
/// prompts, and each fresh prompt's first text field takes
/// the keyboard without a click.
#[test]
fn a_replaced_run_prompt_focuses_its_answer_again() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let prompt = app.core.platform.prompts.clone();
    let jobs = app.core.platform.jobs.clone();
    let text_question = |label: &str| sqyre_domain::PromptQuestion {
        label: label.into(),
        variable_name: EntityName::new(label),
        kind: PromptQuestionKind::Text,
        ..Default::default()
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
        .core
        .platform
        .prompts
        .pending()
        .expect("pending")
        .id;
    harness.state_mut().core.platform.prompts.cancel(pending_id);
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
    let prompt = app.core.platform.prompts.clone();
    let jobs = app.core.platform.jobs.clone();
    let question = sqyre_domain::PromptQuestion {
        label: "Note".into(),
        variable_name: EntityName::new("Note"),
        kind: PromptQuestionKind::Text,
        ..Default::default()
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
    harness.audit_shot("run-prompt");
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

type Asked = Result<sqyre_ports::PromptOutcome, sqyre_ports::PromptError>;

/// A run's Prompt with `questions`, each its label and kind, over Game: its
/// points Close and Far, search areas Grid and Zone, items Sword and Gem and
/// atlas Grid.
fn prompt_over_game(
    questions: &[(&str, PromptQuestionKind)],
) -> (Harness<SqyreApp>, JobId, tempfile::TempDir) {
    use sqyre_ports::RunPrompt as _;
    let (mut app, dir, _macro_id, _action_id) = app_with_macro();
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
        Op::create::<Point>(
            InProgram {
                program: target,
                at: resolution,
                name: EntityName::<kind::Point>::new("Far"),
            },
            Point::default(),
        ),
        Op::create::<SearchArea>(
            InProgram {
                program: target,
                at: resolution,
                name: EntityName::<kind::SearchArea>::new("Zone"),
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

    let mut items = app
        .core
        .cx
        .ref_options(EntityKind::Of(ProgramEntityKind::Item))
        .to_vec();
    items.retain(|option| option.wire.starts_with("Game~"));
    assert_eq!(items.len(), 2);
    let questions: Vec<_> = questions
        .iter()
        .enumerate()
        .map(|(index, (label, kind))| sqyre_domain::PromptQuestion {
            label: (*label).into(),
            variable_name: EntityName::new(format!("v{index}")),
            kind: *kind,
            ..Default::default()
        })
        .collect();
    let prompt = app.core.platform.prompts.clone();
    let stop = sqyre_ports::StopSignal::never();
    let ask = move || prompt.ask("Pick one", &questions, &stop);
    let job = app.core.platform.jobs.spawn(ask);
    crate::test_support::wait_for(&mut app, "the prompt", |app| {
        app.core.platform.prompts.pending().is_some()
    });
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(4);
    assert!(harness.has_label("Pick one"), "the prompt shows");
    (harness, job, dir)
}

fn drafts(harness: &Harness<SqyreApp>) -> Vec<&str> {
    let drafts = harness.state().run.answers.drafts.iter();
    drafts.map(String::as_str).collect()
}

fn still_asked(harness: &Harness<SqyreApp>) -> bool {
    harness.state().core.platform.prompts.pending().is_some()
}

/// Open the picker of the question `label`, find `typed` and press Enter.
fn pick_by_keyboard(harness: &mut Harness<SqyreApp>, label: &str, typed: &str) {
    harness.open_picker(label);
    let search = format!("Search {label}");
    assert!(
        harness.label_is_focused(&search),
        "{label}: it has the keys"
    );
    harness.type_text(typed);
    harness.run_steps(2);
    harness.press_test_key(TestKey::Enter);
    harness.run_steps(3);
}

fn press(harness: &mut Harness<SqyreApp>, key: TestKey) {
    harness.press_test_key(key);
    harness.run_steps(3);
}

const EVERY_PICKER: [(&str, PromptQuestionKind); 4] = [
    ("Where", PromptQuestionKind::Point),
    ("Area", PromptQuestionKind::SearchArea),
    ("Loot", PromptQuestionKind::Item),
    ("Map", PromptQuestionKind::Atlas),
];

/// The answers of a question for items are items: the variables that the
/// selected macro knows are not offered (`fields.md`).
#[test]
fn a_prompt_for_items_offers_no_variables() {
    let (mut harness, _job, _dir) = prompt_over_game(&[("Loot", PromptQuestionKind::Item)]);
    let state = harness.state_mut();
    let farm = state.macros.selected().expect("the macro");
    crate::test_support::commit_variable(state, farm, "gold");
    harness.run_steps(2);
    let known = harness.state().core.cx.variable_names();
    assert!(known.contains(&"gold".to_string()), "{known:?}");
    harness.open_picker("Loot");
    assert!(harness.has_label("Game~Gem"), "the items");
    assert!(!harness.has_label("{gold}"));
}

/// Every question but a text one has its kind's searchable picker, Confirm
/// waits for every answer, and each is one string in its kind's form
/// (waiting-actions.md).
#[test]
fn prompt_pickers_answer_every_kind() {
    let (mut harness, job, _dir) = prompt_over_game(&EVERY_PICKER);
    assert!(harness.draws_text("Not set"), "nothing is picked yet");
    harness.click_label_after_steps("Confirm", 2);
    harness.run_steps(2);
    assert!(still_asked(&harness), "Confirm waits for the answers");

    pick_by_keyboard(&mut harness, "Where", "clo");
    assert!(!harness.has_label("Search Where"), "a pick closes it");
    assert_eq!(drafts(&harness), ["Game~Close", "", "", ""]);
    assert!(harness.draws_text("Game~Close"), "the button shows it");

    pick_by_keyboard(&mut harness, "Area", "grid");
    assert_eq!(drafts(&harness)[1], "Game~Grid", "the whole area");
    harness.click_label_after_steps("Every cell", 2);
    harness.run_steps(2);
    assert_eq!(drafts(&harness)[1], "Game~Grid@1,1-1,1");
    assert!(harness.draws_text("Game~Grid"), "cells keep the choice");
    pick_by_keyboard(&mut harness, "Area", "grid");
    assert_eq!(drafts(&harness)[1], "Game~Grid@1,1-1,1", "and it them");

    pick_by_keyboard(&mut harness, "Map", "grid");
    assert_eq!(drafts(&harness)[3], "Game~Grid");
    assert!(harness.draws_text("Game · Grid"), "by its label");

    // The grid of items stays open for the next one.
    pick_by_keyboard(&mut harness, "Loot", "sword");
    assert!(harness.has_label("Search Loot"), "it stays");
    assert_eq!(drafts(&harness)[2], "Game~Sword");
    harness.audit_shot("run-prompt-items");
    press(&mut harness, TestKey::Escape);
    pick_by_keyboard(&mut harness, "Loot", "gem");
    assert_eq!(drafts(&harness)[2], "Game~Sword\nGame~Gem");
    assert!(still_asked(&harness), "Enter picked and confirmed nothing");
    press(&mut harness, TestKey::Escape);

    // Those picked show in the dialog, and one's menu removes it.
    harness.audit_shot("run-prompt-answered");
    assert!(harness.has_label("Sword") && harness.has_label("Gem"));
    harness.secondary_click_label("Sword");
    harness.run_steps(2);
    harness.click_label_after_steps("Remove", 2);
    harness.run_steps(3);
    assert_eq!(drafts(&harness)[2], "Game~Gem");
    assert!(!harness.has_label("Sword"), "it left the dialog");
    pick_by_keyboard(&mut harness, "Loot", "sword");
    press(&mut harness, TestKey::Escape);

    assert!(still_asked(&harness));
    press(&mut harness, TestKey::Enter);
    let mut outcome = None;
    crate::test_support::wait_for(harness.state_mut(), "the answer", |app| {
        outcome = app.core.platform.jobs.drain::<Asked>(job);
        outcome.is_some()
    });
    assert_eq!(
        outcome.expect("it settled").expect("prompt asks"),
        sqyre_ports::PromptOutcome::Answered(vec![
            "Game~Close".into(),
            "Game~Grid@1,1-1,1".into(),
            "Game~Gem\nGame~Sword".into(),
            "Game~Grid".into(),
        ])
    );
}

/// While a picker is open over the Prompt, Enter, Esc and a click beside it
/// are the picker's; then Esc is the Prompt's again (waiting-actions.md).
#[test]
fn a_prompts_open_picker_has_the_keys_and_the_click_outside() {
    let asked = [("Where", PromptQuestionKind::Point)];
    let (mut harness, _job, _dir) = prompt_over_game(&asked);
    pick_by_keyboard(&mut harness, "Where", "close");
    // Every answer stands, so Enter would confirm the Prompt.
    pick_by_keyboard(&mut harness, "Where", "far");
    assert!(still_asked(&harness), "Enter was the picker's");
    assert_eq!(drafts(&harness), ["Game~Far"]);
    pick_by_keyboard(&mut harness, "Where", "nothing has this name");
    assert!(still_asked(&harness), "with nothing found too");

    press(&mut harness, TestKey::Escape);
    assert!(!harness.has_label("Search Where"), "Esc closes the picker");
    assert!(still_asked(&harness), "and only it");

    harness.open_picker("Where");
    for beside in [[5.0, 5.0], corner(&harness, "Pick one")] {
        harness.click_at(beside);
        harness.run_steps(3);
        assert!(!harness.has_label("Search Where"), "{beside:?} closes it");
        assert!(still_asked(&harness), "{beside:?}");
        assert_eq!(drafts(&harness), ["Game~Far"]);
        harness.open_picker("Where");
    }
    press(&mut harness, TestKey::Escape);
    press(&mut harness, TestKey::Escape);
    assert!(!still_asked(&harness), "the next Esc cancels the Prompt");
}

fn corner(harness: &Harness<SqyreApp>, label: &str) -> [f32; 2] {
    let [left, top, ..] = harness.label_rect(label).expect("it shows");
    [left + 1.0, top + 1.0]
}

/// Questions with one label are still two, each with its own picker
/// (waiting-actions.md).
#[test]
fn questions_with_the_same_label_have_a_picker_each() {
    let (mut harness, _job, _dir) = prompt_over_game(&[
        ("Where", PromptQuestionKind::Point),
        ("Where", PromptQuestionKind::Point),
    ]);
    for (nth, name) in [(1, "far"), (0, "close")] {
        harness.open_nth_picker("Where", nth);
        assert_eq!(harness.label_rects("Search Where").len(), 1, "one opens");
        harness.type_text(name);
        harness.run_steps(2);
        press(&mut harness, TestKey::Enter);
    }
    assert_eq!(drafts(&harness), ["Game~Close", "Game~Far"]);
}

/// Pointing at an option pictures its place in its tooltip and says which
/// place it is; nothing is outlined on the desktop while the macro runs
/// (`desktop-marks.md`).
#[test]
fn a_prompts_options_show_their_place() {
    let asked = [("Where", PromptQuestionKind::Point)];
    let (mut harness, _job, _dir) = prompt_over_game(&asked);
    let _running = crate::test_support::pretend_long_run(harness.state_mut());
    harness.open_picker("Where");
    harness.hover_label("Game~Far");
    harness.run_steps(4);
    let app = harness.state();
    let place = sqyre_ui::PlaceRef::parse(ProgramEntityKind::Point, "Game~Far");
    assert_eq!(app.hovered_places, Vec::from_iter(place));
    assert!(app.previewed_places().is_empty(), "a macro runs");
    harness.audit_shot("run-prompt-picker");
}

/// Every answer fills the width, a picker's as a text's (layout.md).
#[test]
fn a_prompts_answers_are_equally_wide() {
    let mut asked = vec![("Say", PromptQuestionKind::Text)];
    asked.extend(EVERY_PICKER);
    let (mut harness, _job, _dir) = prompt_over_game(&asked);
    harness.run_steps(3);
    // The question's own text has its label too: the answer is the widest.
    let edges = |label: &str| {
        let rects = harness.label_rects(label).into_iter();
        let widest = rects.max_by(|a, b| (a[2] - a[0]).total_cmp(&(b[2] - b[0])));
        let [left, _, right, _] = widest.expect("it shows");
        [left, right]
    };
    let text = edges("Answer for Say");
    for (label, _) in EVERY_PICKER {
        let shown = edges(label);
        let off = (shown[0] - text[0]).abs().max((shown[1] - text[1]).abs());
        assert!(off < 1.0, "{label}: {shown:?}, not {text:?}");
    }
    harness.audit_shot("run-prompt-answers");
}

/// The dialog sizes to its questions and does not grow from frame to
/// frame; many of them scroll above the buttons (waiting-actions.md).
#[test]
fn a_prompt_keeps_its_size_and_its_buttons_in_view() {
    use sqyre_ports::RunPrompt as _;
    for count in [4, 40] {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let questions: Vec<_> = (0..count)
            .map(|index| sqyre_domain::PromptQuestion {
                label: format!("Ask {index}"),
                variable_name: EntityName::new(format!("v{index}")),
                kind: PromptQuestionKind::Text,
                ..Default::default()
            })
            .collect();
        let prompt = app.core.platform.prompts.clone();
        app.core
            .platform
            .jobs
            .spawn(move || prompt.ask("Pick all", &questions, &sqyre_ports::StopSignal::never()));
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        crate::test_support::wait_for(harness.state_mut(), "the prompt", |app| {
            app.core.platform.prompts.pending().is_some()
        });
        harness.run_steps(5);
        let placed = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
            ["Pick all", "Confirm"].map(|label| harness.label_rect(label).expect("shows"))
        };
        let settled = placed(&harness);
        harness.run_steps(30);
        assert_eq!(placed(&harness), settled, "{count} questions");
        let [title, confirm] = settled;
        assert!(title[1] >= 0.0 && confirm[3] <= 800.0, "{settled:?}");
        let pending = harness.state().core.platform.prompts.pending();
        let id = pending.expect("still asked").id;
        harness.state().core.platform.prompts.cancel(id);
    }
}

/// A run's Prompt asking for a search area, answered Game~Grid, with its
/// cells pick open.
fn prompt_picking_cells() -> (
    sqyre_ui::test::Harness<SqyreApp>,
    tempfile::TempDir,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    use sqyre_ports::RunPrompt as _;
    let (mut app, dir, _macro_id, _action_id) = app_with_macro();
    commit_grid(&mut app);
    let stopped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop = sqyre_ports::StopSignal::of(stopped.clone());
    let question = sqyre_domain::PromptQuestion {
        label: "Where".into(),
        variable_name: EntityName::new("Area"),
        kind: PromptQuestionKind::SearchArea,
        ..Default::default()
    };
    let prompt = app.core.platform.prompts.clone();
    app.core
        .platform
        .jobs
        .spawn(move || prompt.ask("Pick cells", &[question], &stop));
    let job = app.core.platform.jobs.spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(30));
    });
    run_farm(&mut app, job);
    crate::test_support::wait_for(&mut app, "the prompt", |app| {
        app.core.platform.prompts.pending().is_some()
    });
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    pick_by_keyboard(&mut harness, "Where", "grid");
    harness.click_label_after_steps("Pick cells on screen", 2);
    harness.run_steps(2);
    let click = &harness.state().core.platform.bridges.screen_click;
    assert!(click.is_armed(), "the pick opened");
    (harness, dir, stopped)
}

/// A Prompt's cells picked on the desktop are its answer once Esc ends
/// the pick; the Prompt stays for Confirm (waiting-actions.md).
#[test]
fn a_prompts_cells_are_picked_on_the_desktop() {
    let (mut harness, _dir, _stopped) = prompt_picking_cells();
    let click = harness.state().core.platform.bridges.screen_click.clone();
    click.left_press_at(105, 105);
    click.left_release_at(145, 105);
    assert!(click.on_escape());
    harness.run_steps(2);
    let state = harness.state();
    assert_eq!(state.run.answers.drafts, ["Game~Grid@1,1-1,3"]);
    assert!(!state.macros.picks_on_screen());
    assert!(
        state.core.platform.prompts.pending().is_some(),
        "still asked"
    );
    // The grid is drawn over the screen, though a macro runs.
    let first = sqyre_domain::MonitorSlot::FIRST;
    crate::test_support::wait_for(harness.state_mut(), "the look", |app| {
        app.monitor_looks.poll(&app.core);
        app.show_looks();
        let look = app.core.cx.monitor_look(first);
        look.is_some_and(|look| look.picture.is_some())
    });
    harness.click_label_after_steps("Confirm", 2);
    harness.run_steps(2);
    let app = harness.state_mut();
    crate::test_support::wait_for(app, "the answer", |app| {
        app.core.platform.prompts.pending().is_none()
    });
}

/// A pick its Prompt asked for goes with the Prompt.
#[test]
fn a_stopped_run_ends_its_prompts_pick() {
    let (mut harness, _dir, stopped) = prompt_picking_cells();
    stopped.store(true, std::sync::atomic::Ordering::SeqCst);
    crate::test_support::wait_for(harness.state_mut(), "the stop", |app| {
        app.core.platform.prompts.pending().is_none()
    });
    harness.run_steps(2);
    let state = harness.state();
    assert!(!state.macros.picks_on_screen());
    assert!(!state.core.platform.bridges.screen_click.is_armed());
    assert!(!state.core.platform.bridges.chords.is_suspended());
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
    run_farm(&mut app, job);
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
        harness.state().macros.selected(),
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

/// While a macro runs the shield stops it, whichever macro is selected and
/// whatever page shows, and says so; it opens no palette. Ctrl/Cmd+K still
/// does (`shell.md`).
#[test]
fn the_shield_stops_the_macro_that_runs_from_every_page() {
    use crate::view::PageKind;
    for page in PageKind::LANDED {
        let (mut app, _dir, _, _) = app_with_macro();
        tagged_macro(&mut app, "Mine", &[]);
        let mine = crate::test_support::macro_named(&app, "Mine");
        app.apply(vec![
            Intent::Select(Path::macro_(mine)),
            Intent::Select(page.path()),
        ]);
        let job = app.core.platform.jobs.spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(30));
        });
        run_farm(&mut app, job);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        assert!(
            !harness.has_label("Sqyre"),
            "{page:?}: it says what it does"
        );
        let shield = harness.label_rect("Stop Farm").expect("the shield");
        assert!(shield[0] < 40.0 && shield[1] < 40.0, "{shield:?}");
        harness.press_command_test_key(sqyre_ui::test::TestKey::K);
        harness.run_steps(2);
        assert!(
            harness.has_label("Search commands"),
            "{page:?}: the keys open it"
        );
        harness.press_test_key(sqyre_ui::test::TestKey::Escape);
        harness.run_steps(2);

        harness.click_at([(shield[0] + shield[2]) / 2.0, (shield[1] + shield[3]) / 2.0]);
        harness.run_steps(2);
        assert!(!harness.has_label("Search commands"), "{page:?}");
        let stop = harness.state().core.platform.bridges.stop.signal();
        assert!(stop.is_stopped(), "{page:?}: Farm stops");
    }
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
        let macro_id = first_macro(&app);
        assert!(app.macros.selected_can_run(), "Bad starts out runnable");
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
            !app.macros.selected_can_run(),
            "the bad Number start makes it unrunnable"
        );
        app.launch(&EntityName::<kind::Macro>::new("Bad"), origin);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            app.poll_run();
            if !app.run.is_running() {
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

fn while_running(policy: sqyre_persist::HotkeyWhileRunning) -> (SqyreApp, tempfile::TempDir) {
    let (mut app, dir, _macro_id, _action_id) = app_with_macro();
    tagged_macro(&mut app, "Mine", &[]);
    app.core.settings.value.runtime.hotkey_while_running = sqyre_persist::Retained::Known(policy);
    // A job that runs until the stop is raised, in the macro's place.
    let stop = app.core.platform.bridges.stop.clone();
    let job = app.core.platform.jobs.spawn(move || {
        while !stop.is_raised() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        Ok::<(), sqyre_executor::RunError>(())
    });
    run_farm(&mut app, job);
    (app, dir)
}

fn end_run(app: &mut SqyreApp) {
    let job = job_of(app).expect("running");
    crate::test_support::wait_for(app, "the run's end", |app| {
        app.core.platform.jobs.is_done(job)
    });
    app.poll_run();
    app.drain_fired();
}

#[test]
fn a_running_macros_hotkey_follows_the_setting() {
    use sqyre_persist::HotkeyWhileRunning::{Ignore, Restart, Stop};
    for (policy, stops, runs_after) in [
        (Ignore, false, None),
        (Stop, true, None),
        (Restart, true, Some("Farm")),
    ] {
        let (mut app, _dir) = while_running(policy);
        app.run.fired.lock().push(EntityName::new("Farm"));
        app.drain_fired();
        let stop = app.core.platform.bridges.stop.clone();
        assert_eq!(stop.is_raised(), stops, "{policy:?}");
        stop.raise();
        end_run(&mut app);
        assert_eq!(running_name(&app), runs_after, "{policy:?}");
    }
}

#[test]
fn another_macros_hotkey_during_a_run_does_not_start_it_afterwards() {
    let (mut app, _dir) = while_running(sqyre_persist::HotkeyWhileRunning::Restart);
    app.run.fired.lock().push(EntityName::new("Mine"));
    app.drain_fired();
    let stop = app.core.platform.bridges.stop.clone();
    assert!(!stop.is_raised());
    stop.raise();
    end_run(&mut app);
    assert!(!app.run.is_running());
}

#[test]
fn a_run_whose_thread_panicked_ends() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    let job = app
        .core
        .platform
        .jobs
        .spawn(|| -> Result<(), sqyre_executor::RunError> { panic!("defect") });
    run_farm(&mut app, job);
    end_run(&mut app);
    assert!(!app.run.is_running());
    app.launch(&EntityName::new("Farm"), Launch::Toolbar);
    assert!(app.run.is_running(), "the next run starts");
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
        app.launch(&EntityName::<kind::Macro>::new("Farm"), origin);
        assert_eq!(
            held.sent().first(),
            Some(&Sent::ClearForRun),
            "cleared before the launch returns to the UI"
        );
        let job = job_of(&app).expect("running");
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

#[test]
fn quitting_stops_the_run_and_lets_go_for_one_that_does_not_stop() {
    use sqyre_ports::test_support::{RecordingInput, Sent};
    let (mut app, _dir) = while_running(sqyre_persist::HotkeyWhileRunning::Ignore);
    let held = std::sync::Arc::new(RecordingInput::new());
    app.core.platform.adapters.held = held.clone();
    let job = job_of(&app).expect("running");
    app.exit();
    assert!(app.core.platform.jobs.is_done(job), "waited for its end");
    assert_eq!(held.sent(), [], "a run lets go of its own");

    for (release, sent) in [(true, vec![Sent::ReleaseAll]), (false, Vec::new())] {
        let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
        let held = std::sync::Arc::new(RecordingInput::new());
        app.core.platform.adapters.held = held.clone();
        app.core.settings.value.runtime.release_held_inputs = release;
        let (end, ended) = std::sync::mpsc::channel::<()>();
        let job = app.core.platform.jobs.spawn(move || {
            let _ = ended.recv();
            Ok::<(), sqyre_executor::RunError>(())
        });
        run_farm(&mut app, job);
        app.exit();
        assert_eq!(held.sent(), sent, "release held inputs: {release}");
        drop(end);
    }
}

/// The order of the options a run Prompt and a form's picker offer. Both go
/// by program, and list items by name. They part on points and search areas
/// recorded at several resolutions: the Prompt goes resolution by resolution
/// and offers each spelling, the picker lists every name once, by name.
#[test]
fn prompt_and_picker_options_keep_their_order() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    let side = |n| std::num::NonZeroU32::new(n).expect("a side");
    let small = Resolution::new(side(800), side(600));
    let large = Resolution::new(side(1920), side(1080));
    for program in ["Zeta", "Game"] {
        let id = commit_program(&mut app, program);
        let library = app.core.library.handle.library();
        let program = library.target::<kind::Program>(id).expect("program target");
        let mut ops = Vec::new();
        for (at, name) in [
            (small, "Zoo"),
            (small, "close"),
            (large, "Close"),
            (large, "Zoo"),
            (large, "Bank"),
        ] {
            ops.push(Op::create::<Point>(
                InProgram {
                    program,
                    at,
                    name: EntityName::new(name),
                },
                Point::default(),
            ));
            ops.push(Op::create::<SearchArea>(
                InProgram {
                    program,
                    at,
                    name: EntityName::new(name),
                },
                SearchArea::default(),
            ));
        }
        for name in ["sword", "Gem"] {
            ops.push(Op::create::<Item>(
                InProgram {
                    program,
                    at: (),
                    name: EntityName::new(name),
                },
                Item::default(),
            ));
        }
        assert!(app.core.commit(ops, &Path::root()));
    }
    app.refresh_derived();

    let prompt = |kind| {
        let question = sqyre_domain::PromptQuestion {
            label: "Which".into(),
            variable_name: EntityName::new("Answer"),
            kind,
            ..Default::default()
        };
        let options = super::build_prompt_questions(&[question], &app.core)
            .remove(0)
            .options;
        assert!(options.iter().all(|option| option.label == option.wire));
        let wires = options.into_iter().map(|option| option.wire);
        wires
            .filter(|wire| !wire.starts_with("General~"))
            .collect::<Vec<_>>()
    };
    let picker = |kind| {
        let options = app.core.cx.ref_options(sqyre_domain::EntityKind::Of(kind));
        assert!(options.iter().all(|option| option.label == option.wire));
        let wires = options.iter().map(|option| option.wire.clone());
        wires
            .filter(|wire| !wire.starts_with("General~"))
            .collect::<Vec<_>>()
    };
    use sqyre_domain::ProgramEntityKind;

    let by_resolution = [
        "Game~close",
        "Game~Zoo",
        "Game~Bank",
        "Game~Close",
        "Zeta~close",
        "Zeta~Zoo",
        "Zeta~Bank",
        "Zeta~Close",
    ];
    assert_eq!(prompt(PromptQuestionKind::Point), by_resolution);
    assert_eq!(prompt(PromptQuestionKind::SearchArea), by_resolution);
    let by_name = [
        "Game~Bank",
        "Game~Close",
        "Game~Zoo",
        "Zeta~Bank",
        "Zeta~Close",
        "Zeta~Zoo",
    ];
    assert_eq!(picker(ProgramEntityKind::Point), by_name);
    assert_eq!(picker(ProgramEntityKind::SearchArea), by_name);
    let items = ["Game~Gem", "Game~sword", "Zeta~Gem", "Zeta~sword"];
    assert_eq!(prompt(PromptQuestionKind::Item), items);
    assert_eq!(picker(ProgramEntityKind::Item), items);
}

/// An overlay button tap launches through the kit snapshot
/// (the one `RunKit::launch` path, `Launch::Overlay`), the
/// next frame adopts it as the running run, and the shell's
/// Stop ends it (8a).
#[test]
fn overlay_button_launches_through_the_kit_and_stop_ends_it() {
    use sqyre_domain::{Millis, ScalarValue, Wait, WaitMode};
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Slow", &[]);
    let macro_id = app
        .core
        .library
        .handle
        .library()
        .macros()
        .id(&NameKey::of("Slow"))
        .expect("Slow");
    let root_id = app
        .core
        .library
        .handle
        .library()
        .macros()
        .by_id(macro_id)
        .expect("macro")
        .1
        .root
        .id;
    let wait = Action::new(ActionKind::Wait(Wait {
        mode: WaitMode::Timed,
        time: Millis(ScalarValue::Int(30_000)),
        ..Wait::default()
    }));
    assert!(app.core.commit(
        vec![Op::create::<Action>(
            sqyre_persist::InTree {
                parent: sqyre_domain::TreeNodeRef::Action(root_id),
                slot: sqyre_domain::InsertSlot::Last,
            },
            wait,
        )],
        &Path::root()
    ));
    app.refresh_derived();

    app.shell_events.request_overlay_run("Slow");
    let active = app.shell_events.active().expect("the tap launched a run");
    assert!(active.overlay, "the run came from an overlay button");
    app.poll();
    assert_eq!(
        job_of(&app),
        Some(active.job),
        "the frame adopted the tap's job"
    );
    assert_eq!(running_name(&app), Some("Slow"));
    assert_eq!(app.run.now.as_ref().and_then(|run| run.id), Some(macro_id));

    // A foreground launch refuses while the tap's run flies,
    // like every other origin.
    app.launch(&EntityName::<kind::Macro>::new("Slow"), Launch::Toolbar);
    assert_eq!(job_of(&app), Some(active.job), "still the tap's run");

    app.core.platform.bridges.stop.raise();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        app.poll_run();
        if !app.run.is_running() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the overlay run never settled after Stop"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!app.shell_events.is_running(), "the run deregistered");
}

/// Over another app no frame runs, so a second tap comes before the first
/// run's result was taken. Both results reach the next frame.
#[test]
fn overlay_runs_that_ended_over_another_app_all_report_on_the_next_frame() {
    let (mut app, _dir) = fixture_app();
    let scopes: Vec<Path> = ["Farm", "Mine"]
        .into_iter()
        .map(|name| {
            tagged_macro(&mut app, name, &[]);
            let macros = app.core.library.handle.library().macros();
            Path::macro_(macros.id(&NameKey::of(name)).expect("created"))
        })
        .collect();
    app.refresh_derived();
    for name in ["Farm", "Mine"] {
        let failing = EntityName::<kind::Macro>::new(name);
        let missing = failing.clone();
        let job = app
            .shell_events
            .start(failing, true, move || {
                Err(sqyre_executor::RunError::MissingMacro { name: missing })
            })
            .expect("the run before it has ended");
        crate::test_support::wait_for(&mut app, "the run's end", |app| {
            app.core.platform.jobs.is_done(job)
        });
    }
    app.poll();
    assert!(!app.run.is_running() && !app.shell_events.is_running());
    let problems = app.core.report.problems.lock();
    for scope in scopes {
        let reported = problems.iter().filter(|problem| problem.scope == scope);
        assert_eq!(reported.count(), 1, "{scope:?}");
    }
}

/// An overlay tap on a macro that cannot run surfaces the
/// same launch error as the toolbar's, at the macro's path.
#[test]
fn overlay_button_on_an_unrunnable_macro_reports_through_the_kit() {
    use sqyre_domain::VariableType;
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Bad", &[]);
    let macro_id = first_macro(&app);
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

    app.shell_events.request_overlay_run("Bad");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        app.poll();
        if !app.run.is_running() && !app.shell_events.is_running() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the overlay launch never settled"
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
    assert!(
        found[0].contains("Bad"),
        "the error names the macro: {}",
        found[0]
    );
}

/// A run over Farm that waits on a Prompt with `questions`, over Game with
/// its 3×4 area Grid at 100,100 to 180,160.
fn asked_over_grid(
    questions: Vec<sqyre_domain::PromptQuestion>,
) -> (sqyre_ui::test::Harness<SqyreApp>, JobId, tempfile::TempDir) {
    use sqyre_ports::RunPrompt as _;
    let (mut app, dir, _macro_id, _action_id) = app_with_macro();
    commit_grid(&mut app);
    let prompt = app.core.platform.prompts.clone();
    let asked = app
        .core
        .platform
        .jobs
        .spawn(move || prompt.ask("Pick", &questions, &sqyre_ports::StopSignal::never()));
    crate::test_support::wait_for(&mut app, "the prompt", |app| {
        app.core.platform.prompts.pending().is_some()
    });
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    (harness, asked, dir)
}

/// A question for an area on the desktop, with the preset `area`.
fn on_desktop(label: &str, area: &str) -> sqyre_domain::PromptQuestion {
    sqyre_domain::PromptQuestion {
        label: label.into(),
        variable_name: EntityName::new(label),
        kind: PromptQuestionKind::SearchAreaOnDesktop,
        preset_search_area: CoordRef::parse(area),
        ..Default::default()
    }
}

/// Click the Grid's cell at `x`, `y` on the desktop, then press Esc.
fn pick_a_cell(harness: &mut sqyre_ui::test::Harness<SqyreApp>, x: i32, y: i32) {
    let click = harness.state().core.platform.bridges.screen_click.clone();
    click.left_press_at(x, y);
    click.left_release_at(x, y);
    assert!(click.on_escape());
    harness.run_steps(4);
}

fn answers_of(harness: &mut sqyre_ui::test::Harness<SqyreApp>, asked: JobId) -> Vec<String> {
    use sqyre_ports::{PromptError, PromptOutcome};
    let app = harness.state_mut();
    crate::test_support::wait_for(app, "the answer", |app| {
        app.core.platform.jobs.is_done(asked)
    });
    let jobs = &app.core.platform.jobs;
    let outcome = jobs.drain::<Result<PromptOutcome, PromptError>>(asked);
    match outcome.expect("it ended").expect("it asked") {
        PromptOutcome::Answered(answers) => answers,
        other => panic!("{other:?}"),
    }
}

/// Each kind's preset is its answer from the start; what is not there any
/// more is not (waiting-actions.md).
#[test]
fn a_preset_fills_its_answer() {
    let question = |kind| sqyre_domain::PromptQuestion {
        label: "Ask".into(),
        variable_name: EntityName::new("v"),
        kind,
        preset_text: "ten".into(),
        preset_point: CoordRef::parse("Game~Gone"),
        preset_search_area: CoordRef::parse("game~grid"),
        ..Default::default()
    };
    let (harness, _asked, _dir) = asked_over_grid(vec![
        question(PromptQuestionKind::Text),
        question(PromptQuestionKind::Point),
        question(PromptQuestionKind::SearchArea),
    ]);
    let drafts = &harness.state().run.answers.drafts;
    assert_eq!(drafts[..2], ["ten", ""]);
    assert_eq!(drafts[2], "game~grid", "the whole area");
    assert!(harness.label_rect("Cell selection canvas").is_some());
}

/// Cells of a preset area are picked on the desktop at once, with the
/// window out of the way, and Esc is the Confirm (waiting-actions.md).
#[test]
fn a_preset_area_on_the_desktop_is_picked_without_the_dialog() {
    let asked = vec![on_desktop("A", "Game~Grid"), on_desktop("B", "Game~Grid")];
    let (mut harness, asked, _dir) = asked_over_grid(asked);
    assert_eq!(harness.state().macros.picked_question(), Some(0));
    assert!(harness.state().core.cx.hidden_for_recording());
    pick_a_cell(&mut harness, 105, 105);
    assert_eq!(harness.state().macros.picked_question(), Some(1));
    assert!(harness.state().core.cx.hidden_for_recording());
    pick_a_cell(&mut harness, 145, 105);
    let answers = answers_of(&mut harness, asked);
    assert_eq!(answers, ["Game~Grid@1,1-1,1", "Game~Grid@1,3-1,3"]);
    assert!(!harness.state().core.cx.hidden_for_recording());
}

/// A window that is behind another stays there for such a pick, neither
/// brought to the front nor hidden.
#[test]
fn a_window_behind_stays_there_for_a_pick_on_the_desktop() {
    let (mut harness, _asked, _dir) = asked_over_grid(vec![on_desktop("A", "")]);
    let run = &mut harness.state_mut().run;
    run.set_desktop_pick(None);
    run.picks_on_desktop(false);
    assert!(!run.hides_window());
    run.set_desktop_pick(None);
    run.picks_on_desktop(true);
    assert!(run.hides_window());
}

/// Without a preset the dialog asks for the area, whose choice opens the
/// pick; an answer still missing brings the dialog back.
#[test]
fn an_area_chosen_in_the_dialog_is_picked_on_the_desktop() {
    let note = sqyre_domain::PromptQuestion {
        label: "Note".into(),
        variable_name: EntityName::new("Note"),
        ..Default::default()
    };
    let (mut harness, asked, _dir) = asked_over_grid(vec![on_desktop("Where", ""), note]);
    assert!(!harness.state().macros.picks_on_screen());
    pick_by_keyboard(&mut harness, "Where", "grid");
    harness.run_steps(2);
    assert!(harness.state().macros.picks_on_screen());
    assert!(harness.state().core.cx.hidden_for_recording());
    pick_a_cell(&mut harness, 105, 105);
    let app = harness.state();
    assert!(!app.core.cx.hidden_for_recording(), "the dialog is back");
    assert!(app.core.platform.prompts.pending().is_some(), "still asked");
    assert_eq!(app.run.answers.drafts, ["Game~Grid@1,1-1,1", ""]);
    harness.state_mut().run.set_answer(1, "ok");
    harness.click_label_after_steps("Confirm", 2);
    harness.run_steps(2);
    let answers = answers_of(&mut harness, asked);
    assert_eq!(answers, ["Game~Grid@1,1-1,1", "ok"]);
}

/// What a run failed on is marked at the action that failed, until that
/// macro runs again.
#[test]
fn a_failed_runs_error_is_at_its_action_until_the_next_run() {
    let (mut app, _dir, macro_id, action) = app_with_macro();
    let error = sqyre_executor::RunError::Action {
        macro_: EntityName::new("Farm"),
        action,
        kind: sqyre_domain::ActionType::ImageSearch,
        source: Box::new(sqyre_executor::ActionError::NoColour),
    };
    let job = app.core.platform.jobs.spawn(move || Err::<(), _>(error));
    app.run_started(EntityName::new("Farm"), Some(macro_id), job);
    end_run(&mut app);
    let at = Path::action(action);
    assert_eq!(crate::test_support::problems_at(&app, &at).len(), 1);
    app.launch(&EntityName::new("Farm"), Launch::Toolbar);
    assert!(crate::test_support::problems_at(&app, &at).is_empty());
}
