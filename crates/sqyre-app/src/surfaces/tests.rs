//! Tests of what is open over the page: one surface at a time, unless
//! one was opened from inside another.

use sqyre_domain::{kind, EntityName, MacroMeta, PromptQuestionKind};
use sqyre_persist::Op;
use sqyre_ports::{PromptError, PromptOutcome, RunPrompt as _, StopSignal};
use sqyre_ui::test::{Harness, TestKey};
use sqyre_ui::{App, Command, Intent, JobId, Path, Segment};

use super::Surface;
use crate::confirms::PendingRename;
use crate::macros::key_record::{KeyField, KeyForm};
use crate::test_support::{
    app_with_macro, commit_program, edit_yaml, macros_view, select_program, set_global_delay,
    tagged_macro,
};
use crate::view::macros::{macro_settings_path, templates_path, MacroCenterKind, TreePopup};
use crate::view::overlays::palette_path;
use crate::view::PageKind;
use crate::SqyreApp;

/// Which of the app's surfaces are open.
fn open(app: &mut SqyreApp) -> Vec<Surface> {
    [
        (Surface::TreePopup, macros_view(app).popup.is_some()),
        (Surface::Submenu, app.submenu.is_some()),
        (Surface::Templates, app.macros.shows_templates()),
        (Surface::Logs, app.logs.view().is_some()),
        (Surface::Palette, app.palette.view().is_some()),
        (Surface::WindowPicker, app.data.picks_window_for().is_some()),
        (
            Surface::Chooser,
            app.run
                .view(&app.core.platform.prompts)
                .chooser_rows
                .is_some(),
        ),
        (Surface::KeyRecorder, app.macros.records_key()),
        (
            Surface::Recording,
            app.core.platform.bridges.recording.is_armed(),
        ),
        (Surface::Recorded, app.macros.asks_about_recording()),
        (Surface::DeletePrompt, app.pending_delete.is_some()),
        (Surface::ReplacePrompt, app.pending_replace.is_some()),
        (Surface::StaleYaml, app.macros.asks_which_yaml()),
        (Surface::RestorePrompt, app.backup.opened().is_some()),
        (
            Surface::RunPrompt,
            app.core.platform.prompts.pending().is_some(),
        ),
    ]
    .into_iter()
    .filter_map(|(surface, open)| open.then_some(surface))
    .collect()
}

/// Farm and Mine on one hotkey, so firing it asks which; Farm's
/// action selected.
fn shared_hotkey_app() -> (SqyreApp, tempfile::TempDir) {
    let (mut app, dir, farm, _) = app_with_macro();
    let hotkey = vec![sqyre_domain::Key::F1];
    let mine = MacroMeta {
        hotkey: hotkey.clone(),
        ..MacroMeta::default()
    };
    let target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Macro>(farm);
    let mut draft = app
        .core
        .library
        .handle
        .library()
        .draft::<MacroMeta>(target.expect("Farm"))
        .expect("draft");
    draft.value.hotkey = hotkey;
    assert!(app.core.commit(
        vec![
            Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Mine"), mine),
            Op::update(draft),
        ],
        &Path::root(),
    ));
    app.refresh_derived();
    app.sync_forms();
    (app, dir)
}

fn fire_shared_hotkey(app: &mut SqyreApp) {
    app.run.fired_sink()(vec![EntityName::new("Farm"), EntityName::new("Mine")]);
    app.drain_fired();
}

/// A run's Prompt, asked from a job as a run asks it.
fn ask_prompt(app: &mut SqyreApp) -> JobId {
    let service = app.core.platform.prompts.clone();
    let question = sqyre_domain::PromptQuestion {
        label: "Amount".into(),
        variable_name: EntityName::new("amount"),
        kind: PromptQuestionKind::Text,
        ..Default::default()
    };
    let job = app
        .core
        .platform
        .jobs
        .spawn(move || service.ask("How many", &[question], &StopSignal::never()));
    while app.core.platform.prompts.pending().is_none() {
        std::thread::yield_now();
    }
    app.sync_prompt();
    job
}

/// Wait for a cancelled Prompt to go: the run waiting on it takes it
/// down from its own thread.
fn prompt_gone(app: &SqyreApp) {
    let start = std::time::Instant::now();
    while app.core.platform.prompts.pending().is_some() {
        assert!(
            start.elapsed().as_secs() < 5,
            "the Prompt was not cancelled"
        );
        std::thread::yield_now();
    }
}

/// The app's way of opening each surface, over the Macros page.
fn open_one(app: &mut SqyreApp, surface: Surface) {
    let farm = app.macros.selected().expect("Farm");
    match surface {
        Surface::TreePopup => app.open_path(&TreePopup::Delays.path()),
        Surface::Submenu => app.open_submenu(sqyre_ui::Submenu::List),
        Surface::Templates => app.open_path(&templates_path()),
        Surface::Logs => {
            let action = app.macros.selected_action().expect("an action");
            app.open_path(&Path::action(action).child(Segment::Named("logs")));
        }
        Surface::Palette => app.open_path(&palette_path()),
        Surface::Chooser => fire_shared_hotkey(app),
        Surface::KeyRecorder => app.begin_key_record(KeyField {
            form: KeyForm::Action,
            segments: Vec::new(),
            single: false,
        }),
        Surface::Recorded => {
            let recording = app.core.platform.bridges.recording.clone();
            recording.arm();
            recording.on_button(sqyre_domain::MouseButton::Left, true);
            recording.on_escape();
            let (started, events) = recording.take_finished().expect("finished");
            app.ask_recorded(started, events);
        }
        Surface::DeletePrompt => app.run_command(&Path::macro_(farm), Command::Delete),
        Surface::StaleYaml => {
            app.select(&MacroCenterKind::YamlBuilder.path());
            app.sync_forms();
            edit_yaml(app);
            set_global_delay(app, farm, 3);
            app.save_yaml(false);
        }
        Surface::ReplacePrompt => app.request_replace(
            PendingRename::Macro {
                id: farm,
                to: EntityName::new("Mine"),
            },
            Path::macro_(farm),
        ),
        Surface::RestorePrompt => {
            let backups = sqyre_persist::Backups::new(&app.core.library.data_dir, "");
            let archive = backups
                .create(std::time::SystemTime::now())
                .expect("a backup");
            let backup = backups.open(&archive).expect("it opens");
            app.backup
                .ask_restore(crate::backups::OpenedArchive { archive, backup });
            app.opening(Surface::RestorePrompt, None);
        }
        Surface::RunPrompt => {
            ask_prompt(app);
        }
        // The Data page's own, egui's own, and the one that needs
        // the OS hooks: each has its own test or none here.
        Surface::WindowPicker | Surface::Menu | Surface::Recording => {
            unreachable!("not opened on this page")
        }
    }
}

/// What is open once `surface` is: the templates stand in the macro list's
/// submenu.
fn standing(surface: Surface) -> Vec<Surface> {
    match surface {
        Surface::Templates => vec![Surface::Submenu, surface],
        _ => vec![surface],
    }
}

const ON_THE_MACROS_PAGE: [Surface; 12] = [
    Surface::TreePopup,
    Surface::Submenu,
    Surface::Templates,
    Surface::Logs,
    Surface::Palette,
    Surface::Chooser,
    Surface::KeyRecorder,
    Surface::Recorded,
    Surface::DeletePrompt,
    Surface::ReplacePrompt,
    Surface::RestorePrompt,
    Surface::RunPrompt,
];

/// The rule has no exceptions: whichever surface is open, opening any
/// other closes it.
#[test]
fn opening_any_surface_closes_the_one_that_was_open() {
    for first in ON_THE_MACROS_PAGE {
        for second in ON_THE_MACROS_PAGE {
            if first == second {
                continue;
            }
            let (mut app, _dir) = shared_hotkey_app();
            open_one(&mut app, first);
            assert_eq!(open(&mut app), standing(first), "{first:?} opened");
            open_one(&mut app, second);
            if first == Surface::RunPrompt {
                prompt_gone(&app);
            }
            assert_eq!(
                open(&mut app),
                standing(second),
                "{second:?} over {first:?}"
            );
            assert_eq!(
                app.core.platform.bridges.chords.is_suspended(),
                second == Surface::KeyRecorder,
                "hotkeys wait only for an open recorder ({second:?} over {first:?})"
            );
            app.close_surface(Surface::RunPrompt);
        }
    }
}

#[test]
fn loading_the_library_again_closes_what_was_open() {
    for surface in ON_THE_MACROS_PAGE.into_iter().filter(|s| s.of_page()) {
        let (mut app, _dir) = shared_hotkey_app();
        open_one(&mut app, surface);
        assert_eq!(open(&mut app), standing(surface));
        app.reload_library();
        assert_eq!(open(&mut app), [], "{surface:?}");
    }
}

/// A lone Esc is every prompt's Cancel; one pressed with another key,
/// as in the failsafe chord, is not.
#[test]
fn a_lone_esc_cancels_a_prompt() {
    for surface in [
        Surface::DeletePrompt,
        Surface::ReplacePrompt,
        Surface::RestorePrompt,
        Surface::Chooser,
        Surface::RunPrompt,
    ] {
        let (mut app, _dir) = shared_hotkey_app();
        open_one(&mut app, surface);
        let mut harness = Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.press_command_test_key(TestKey::Escape);
        harness.run_steps(2);
        assert_eq!(open(harness.state_mut()), [surface], "Ctrl+Esc");
        harness.press_test_key(TestKey::Escape);
        harness.run_steps(2);
        if surface == Surface::RunPrompt {
            prompt_gone(harness.state());
        }
        assert_eq!(open(harness.state_mut()), [], "{surface:?}");
        assert_eq!(
            harness.state().core.library.handle.library().macros().len(),
            2
        );
    }
}

/// The recorder opened from inside the Hotkey popup stands over it,
/// and the popup is there when it closes.
#[test]
fn a_surface_opened_from_inside_another_keeps_it() {
    let (mut app, _dir) = shared_hotkey_app();
    app.open_path(&TreePopup::Hotkey.path());
    let record = macro_settings_path()
        .child(Segment::Named("Trigger"))
        .child(Segment::Field("hotkey"))
        .child(Segment::Field("record"));
    app.apply(vec![Intent::Edited(record)]);
    assert_eq!(open(&mut app), [Surface::TreePopup, Surface::KeyRecorder]);
    app.close_surface(Surface::KeyRecorder);
    assert_eq!(open(&mut app), [Surface::TreePopup]);
}

/// What opens by itself while a macro's name is typed leaves the submenu it is
/// typed in: the name would be lost with its field.
#[test]
fn a_name_being_typed_keeps_its_submenu() {
    let (mut app, _dir) = shared_hotkey_app();
    let farm = app.macros.selected().expect("Farm");
    crate::test_support::open_rename(&mut app, farm);
    *crate::test_support::typed_name(&mut app) = "Half".to_string();
    app.sync_forms();
    ask_prompt(&mut app);
    app.sync_forms();
    assert_eq!(open(&mut app), [Surface::Submenu, Surface::RunPrompt]);
    assert_eq!(*crate::test_support::typed_name(&mut app), "Half");
    app.close_surface(Surface::RunPrompt);
}

/// A run's Prompt is asked in the window, so the window comes to the
/// front from the tray or from behind others (waiting-actions.md).
#[test]
fn a_run_prompt_brings_the_window_to_the_front() {
    let (mut app, _dir) = shared_hotkey_app();
    app.set_tray_visible(false);
    for from in ["the tray", "behind a window"] {
        ask_prompt(&mut app);
        assert!(!app.core.cx.tray_hidden(), "from {from}");
        assert!(app.core.cx.take_focus_request(), "from {from}");
        app.sync_prompt();
        assert!(!app.core.cx.take_focus_request(), "asked for once");
        app.close_surface(Surface::RunPrompt);
        prompt_gone(&app);
        app.sync_prompt();
    }
}

/// A run that reaches a Prompt while its Logs are followed closes
/// them, and cancels a delete that was waiting.
#[test]
fn a_run_prompt_closes_logs_and_cancels_a_waiting_delete() {
    for waiting in [Surface::Logs, Surface::DeletePrompt] {
        let (mut app, _dir) = shared_hotkey_app();
        open_one(&mut app, waiting);
        let job = ask_prompt(&mut app);
        assert_eq!(open(&mut app), [Surface::RunPrompt], "over {waiting:?}");
        assert_eq!(
            app.core.library.handle.library().macros().len(),
            2,
            "nothing deleted"
        );
        app.apply(vec![
            Intent::Close(crate::view::overlays::run_prompt_path()),
        ]);
        let answer = loop {
            if let Some(answer) = app
                .core
                .platform
                .jobs
                .drain::<Result<PromptOutcome, PromptError>>(job)
            {
                break answer.expect("asked");
            }
            std::thread::yield_now();
        };
        assert_eq!(answer, PromptOutcome::Cancelled);
        assert!(open(&mut app).is_empty(), "nothing comes back");
    }
}

/// The hotkey chooser opens by itself and still closes what was open.
#[test]
fn the_hotkey_chooser_closes_a_waiting_rename() {
    let (mut app, _dir) = shared_hotkey_app();
    open_one(&mut app, Surface::ReplacePrompt);
    fire_shared_hotkey(&mut app);
    assert_eq!(open(&mut app), [Surface::Chooser]);
    let names = app.core.library.handle.library().macros().len();
    assert_eq!(names, 2, "the rename was cancelled");
}

/// A row menu is egui's to hold: opening one over the page closes
/// Logs, and opening one of the app's surfaces closes the menu.
#[test]
fn a_row_menu_and_the_apps_surfaces_close_each_other() {
    let (app, _dir) = shared_hotkey_app();
    let action = app.macros.selected_action().expect("an action");
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let logs = Path::action(action).child(Segment::Named("logs"));
    harness.state_mut().open_path(&logs);
    harness.run_steps(2);
    assert_eq!(open(harness.state_mut()), [Surface::Logs]);
    crate::test_support::show_list(&mut harness);
    harness.secondary_click_largest_label_containing("Mine");
    harness.run_steps(2);
    assert!(harness.has_label("Duplicate"), "the row menu opened");
    assert!(
        !open(harness.state_mut()).contains(&Surface::Logs),
        "opening the list closed Logs"
    );

    harness.state_mut().open_path(&logs);
    harness.run_steps(2);
    assert!(!harness.has_label("Duplicate"), "Logs closed the row menu");
    assert_eq!(open(harness.state_mut()), [Surface::Logs]);
}

/// A choice list opened from inside a tree popup is nested in it.
#[test]
fn a_choice_opened_inside_a_popup_keeps_it() {
    let (app, _dir) = shared_hotkey_app();
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Hotkey");
    harness.run_steps(3);
    assert_eq!(open(harness.state_mut()), [Surface::TreePopup]);
    harness.click_label("Trigger");
    harness.run_steps(3);
    assert_eq!(open(harness.state_mut()), [Surface::TreePopup]);
}

/// The Data page's window picker follows the rule too.
#[test]
fn the_window_picker_and_the_palette_close_each_other() {
    let (mut app, _dir, _, _) = app_with_macro();
    tagged_macro(&mut app, "Mine", &[]);
    let game = commit_program(&mut app, "Game");
    app.show_page(PageKind::Data);
    select_program(&mut app, game);
    app.open_path(&palette_path());
    app.open_path(&crate::view::data::window_picker_path(game));
    assert_eq!(open(&mut app), [Surface::WindowPicker]);
    app.open_path(&palette_path());
    assert_eq!(open(&mut app), [Surface::Palette]);
}

/// Whatever is open, leaving the page closes it first, and coming
/// back does not reopen it.
#[test]
fn leaving_a_page_closes_its_surfaces_and_coming_back_reopens_none() {
    for surface in ON_THE_MACROS_PAGE {
        if surface == Surface::RunPrompt {
            // The run's, not the page's: it waits on every page.
            continue;
        }
        let (mut app, _dir) = shared_hotkey_app();
        open_one(&mut app, surface);
        app.apply(vec![Intent::Select(PageKind::Settings.path())]);
        assert_eq!(app.page, PageKind::Settings);
        assert!(open(&mut app).is_empty(), "leaving closed {surface:?}");
        app.apply(vec![Intent::Select(PageKind::Macros.path())]);
        assert!(open(&mut app).is_empty(), "{surface:?} stays closed");
    }

    let (app, _dir) = shared_hotkey_app();
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.secondary_click_largest_label_containing("Mine");
    harness.run_steps(2);
    assert!(harness.has_label("Duplicate"), "the row menu opens");
    harness.click_label("Settings");
    harness.run_steps(2);
    harness.click_label("Macros");
    harness.run_steps(2);
    assert_eq!(harness.state().page, PageKind::Macros);
    assert!(!harness.has_label("Duplicate"), "the row menu stays closed");
}
