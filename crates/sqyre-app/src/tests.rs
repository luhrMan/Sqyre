//! Tests that cross areas: startup, the shell, commands and surfaces.

use std::path::PathBuf;

use sqyre_domain::{kind, Action, ActionKind, EntityName, MacroMeta, NameKey};
use sqyre_executor::Launch;
use sqyre_persist::{DataDir, LibraryHandle, Op, Settings};
use sqyre_ports::{Tray, TrayCommand};
use sqyre_ui::{App, Command, Intent, Path, Severity, SortDir};

use crate::test_support::{app_with_macro, fixture_app, tagged_macro};
use crate::view::macros::MacroListRow;
use crate::view::PageKind;
use crate::{env, SqyreApp};

#[test]
fn load_seeds_general_through_the_door() {
    let (app, _dir) = fixture_app();
    let library = app.core.library.handle.library();
    assert!(library.program(&NameKey::of("General")).is_some());
    let general = library.program(&NameKey::of("General")).expect("General");
    let coordinates = general
        .coordinates
        .values()
        .next()
        .expect("a resolution bucket");
    assert!(coordinates
        .search_areas
        .contains(&NameKey::of(sqyre_domain::DEFAULT_SEARCH_AREA)));
}

/// The tray's Hide toggle hides and shows (each time syncing the
/// check mark), and Focus shows a hidden window: the shell's
/// tray-hidden state and the focus request follow.
#[test]
fn tray_hide_toggle_and_focus_drive_the_window_hidden_state() {
    use sqyre_ports::test_support::FakeTray;
    use sqyre_ui::ViewCx as _;

    let (mut app, _dir) = fixture_app();
    let tray = std::rc::Rc::new(FakeTray::new(true));
    assert!(tray.is_active());
    app.tray = Some(tray.clone());

    tray.queue(TrayCommand::ToggleHidden);
    app.poll_tray();
    assert!(app.tray_hidden, "the toggle hid the window");
    assert!(app.core.cx.tray_hidden(), "the shell was told");
    assert_eq!(tray.hidden_syncs(), vec![true], "the check mark synced");

    tray.queue(TrayCommand::ToggleHidden);
    app.poll_tray();
    assert!(!app.tray_hidden, "the toggle showed it again");
    assert!(!app.core.cx.tray_hidden());
    assert!(app.core.cx.take_focus_request(), "showing focuses");
    assert!(
        !app.core.cx.take_focus_request(),
        "the focus request is taken once"
    );

    tray.queue(TrayCommand::ToggleHidden);
    app.poll_tray();
    tray.queue(TrayCommand::Focus);
    app.poll_tray();
    assert!(!app.tray_hidden, "Focus showed the hidden window");
    assert_eq!(tray.hidden_syncs(), vec![true, false, true, false]);
}

/// A change made while the window hides in the tray, as from an
/// overlay button's menu, leaves it there.
#[test]
fn a_library_change_leaves_a_hidden_window_in_the_tray() {
    use sqyre_ui::ViewCx as _;

    let (mut app, _dir) = fixture_app();
    app.set_tray_visible(false);
    let refreshed = app.recomputes;
    tagged_macro(&mut app, "Farm", &[]);
    assert!(app.recomputes > refreshed, "the library changed");
    assert!(app.tray_hidden && app.core.cx.tray_hidden());
}

/// Quit from the tray asks the shell to close and leaves a
/// hidden window hidden (no show-then-teardown flash).
#[test]
fn tray_quit_requests_close_without_showing_the_window() {
    use sqyre_ports::test_support::FakeTray;
    use sqyre_ui::ViewCx as _;

    let (mut app, _dir) = fixture_app();
    let tray = std::rc::Rc::new(FakeTray::new(true));
    app.tray = Some(tray.clone());
    tray.queue(TrayCommand::ToggleHidden);
    app.poll_tray();
    assert!(app.tray_hidden);

    tray.queue(TrayCommand::Quit);
    app.poll_tray();
    assert!(app.tray_hidden, "Quit did not show the window");
    assert!(!app.core.cx.take_focus_request(), "nor raise it");
    assert!(
        app.core.cx.take_quit_request(),
        "the shell was asked to close"
    );
    assert!(
        !app.core.cx.take_quit_request(),
        "the quit request is taken once"
    );
}

#[test]
fn frame_without_a_commit_recomputes_nothing() {
    let (mut app, _dir) = fixture_app();
    let _frame = app.frame();
    let after_first = app.recomputes;
    let _frame = app.frame();
    assert_eq!(app.recomputes, after_first);
}

#[test]
fn slice_page_renders_and_save_round_trips() {
    let (mut app, _dir, macro_id, action_id) = app_with_macro();
    {
        let draft = app.draft.get_mut().expect("draft");
        if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
            search.blur = 42;
        }
    }
    app.draft.measure();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    assert!(harness.has_label_contains("Farm"), "macro list renders");
    assert!(harness.has_label_contains("Image Search"), "tree renders");
    assert!(harness.has_label("Save action"), "form renders");
    // The walk's number steppers are named by field.
    assert!(harness.has_label("Decrease Tolerance"), "stepper renders");
    assert!(harness.has_label("Increase Tolerance"), "stepper renders");
    harness.click_label("Save action");
    harness.run();
    let app = harness.state();
    assert!(
        !app.draft.is_dirty(),
        "problems: {:?}",
        app.core
            .report
            .problems
            .lock()
            .iter()
            .map(|p| p.message.clone())
            .collect::<Vec<_>>()
    );
    let saved = app
        .core
        .library
        .handle
        .library()
        .macros()
        .by_id(macro_id)
        .expect("macro")
        .1
        .root
        .find_by_id(action_id)
        .expect("saved action");
    match &saved.kind {
        ActionKind::ImageSearch(search) => assert_eq!(search.blur, 42),
        other => panic!("expected ImageSearch, got {other:?}"),
    }
}

#[test]
fn audit_scene_macros_page_screenshot() {
    let (app, _dir, _, _) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run();
    assert!(harness.has_label_contains("Farm"));
    // Rendering needs a wgpu adapter; like the old layout audit,
    // only render when asked (SQYRE_NEXT_AUDIT=1), so headless CI
    // without a GPU still runs the scene assertions above.
    if env::audit_requested() {
        let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
        std::fs::create_dir_all(&kept).expect("audit dir");
        harness
            .screenshot(&kept.join("macros-page.png"))
            .expect("page renders to a screenshot");
    }
}

/// The root audit scene: toolbar (page tab, run state, undo/redo),
/// status line, and the Macros page, every control named.
#[test]
fn audit_scene_root_with_page_tabs_screenshot() {
    let (app, _dir, _, _) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run();
    assert!(harness.has_label("Macros"), "the Macros page tab renders");
    assert!(harness.has_label("Run"), "the run button is named");
    assert!(harness.has_label("Undo"), "undo is named");
    assert!(harness.has_label("Redo"), "redo is named");
    if env::audit_requested() {
        let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
        std::fs::create_dir_all(&kept).expect("audit dir");
        harness
            .screenshot(&kept.join("root-with-page-tabs.png"))
            .expect("root renders to a screenshot");
    }
}

/// The accessible-name walk over the root and the Macros page:
/// every control a screen reader can reach has its name.
#[test]
fn accessible_names_over_the_root_and_macros_page() {
    let (app, _dir, _, _) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run();
    // `label_rects` (not `has_label`): a field label may be borne
    // by both a summary and its form, which is still named.
    for label in [
        "Macros",
        "Run",
        "Undo",
        "Redo",
        "Search macros",
        "Sorted macros A to Z",
        "New macros",
        "Macro name",
        "Blur",
        "Decrease Tolerance",
        "Increase Tolerance",
        "Search area",
        "Save action",
    ] {
        assert!(
            !harness.label_rects(label).is_empty(),
            "{label} has an accessible name"
        );
    }
    // "Name" is borne by both the icon and the text box of the
    // action form's name field; both must be named.
    assert!(
        harness.label_rects("Name").len() >= 2,
        "the Name field's icon and text box are named"
    );
    // The Macros tab is labelled and clickable; selecting it keeps
    // the Macros page showing.
    harness.click_label("Macros");
    harness.run();
    assert_eq!(harness.state().page, PageKind::Macros);
    assert!(
        harness.has_label_contains("Farm"),
        "macros page still shows"
    );
}

/// The macro's name field is one bordered pair, as a form's fields
/// are (`layout.md`): its icon, then its text box, on one row.
#[test]
fn the_macro_name_field_is_a_pair_led_by_its_icon() {
    let (app, _dir, _, _) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(!harness.has_label("Name:"), "no text label beside the box");
    let mut name = harness.label_rects("Macro name");
    name.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let [icon, editor] = name[..] else {
        panic!("an icon and a text box: {name:?}");
    };
    assert!(icon[2] < editor[0], "icon, text box: {icon:?} {editor:?}");
    let centre = |r: [f32; 4]| (r[1] + r[3]) / 2.0;
    assert!(
        (centre(icon) - centre(editor)).abs() < 1.0,
        "one vertical centre: {icon:?} vs {editor:?}"
    );
}

/// The side panels close from the toolbar and their open
/// state is saved, nothing else about them (shell.md): the
/// list and the form leave their panels, widths stay egui's.
#[test]
fn side_panels_close_and_their_open_state_is_saved() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(harness.has_label("Search macros"), "the list panel shows");
    harness.click_label("Hide left panel");
    harness.run_steps(2);
    assert!(!harness.has_label("Search macros"), "the left panel closed");
    assert!(!harness.state().core.settings.value.ui.left_panel_open);
    harness.click_label("Show left panel");
    harness.run_steps(2);
    assert!(
        harness.has_label("Search macros"),
        "the left panel reopened"
    );

    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(action_id))]);
    harness.run_steps(2);
    assert!(
        !harness.label_rects("Blur").is_empty(),
        "the action form shows on the right"
    );
    harness.click_label("Hide right panel");
    harness.run_steps(2);
    assert!(
        harness.label_rects("Blur").is_empty(),
        "the right panel closed"
    );
    assert!(!harness.state().core.settings.value.ui.right_panel_open);
    harness.state_mut().refresh_derived();
    harness.run_steps(2);
    assert!(
        harness.label_rects("Blur").is_empty(),
        "the closed panel stays closed across a derived refresh"
    );
    let loaded = sqyre_persist::Settings::load(&harness.state().core.library.data_dir)
        .expect("settings load");
    assert!(
        loaded.ui.left_panel_open && !loaded.ui.right_panel_open,
        "the open states persisted: left {} right {}",
        loaded.ui.left_panel_open,
        loaded.ui.right_panel_open
    );
}

/// A double click on a side panel's edge closes it like its toggle,
/// saved open state included (shell.md).
#[test]
fn a_double_click_on_a_side_panels_edge_closes_it() {
    let (app, _dir, _, _) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let mut edges = harness.label_rects("Resize panel");
    edges.retain(|edge| edge[3] - edge[1] > edge[2] - edge[0]);
    edges.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let [left, right] = edges[..] else {
        panic!("one edge per side panel: {edges:?}");
    };
    let middle = |r: [f32; 4]| [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
    harness.double_click_at(middle(left));
    harness.run_steps(4);
    assert!(!harness.has_label("Search macros"), "the left panel closed");
    assert!(harness.has_label("Show left panel"), "its toggle says so");
    harness.double_click_at(middle(right));
    harness.run_steps(4);
    assert!(harness.has_label("Show right panel"));
    let loaded = sqyre_persist::Settings::load(&harness.state().core.library.data_dir)
        .expect("settings load");
    assert!(!loaded.ui.left_panel_open && !loaded.ui.right_panel_open);
}

/// The toolbar is two rows: the tabs, then the commands with each
/// panel toggle at its panel's end, however long the status line's
/// text is (shell.md).
#[test]
fn each_panel_toggle_stands_at_its_panels_end_of_the_command_row() {
    let (app, _dir, _, _) = app_with_macro();
    app.core
        .report
        .problems
        .lock()
        .error(Path::root(), "too long to fit ".repeat(40));
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let rect = |label: &str| harness.label_rect(label).expect(label);
    let (left, run, right) = (
        rect("Hide left panel"),
        rect("Run"),
        rect("Hide right panel"),
    );
    assert!(left[0] < 20.0 && right[2] > 1180.0, "{left:?} {right:?}");
    assert!((left[1] - run[1]).abs() < 1.0 && (run[1] - right[1]).abs() < 1.0);
    assert!(rect("Data Editor")[3] <= run[1], "the tabs stand above");
    let status = harness.rects_containing("too long to fit");
    assert!(status[0][2] <= right[0], "{status:?} before {right:?}");
}

/// A problem at a deep action marks its tree ancestors and its
/// macro's list row; clearing it unmarks both (I17).
#[test]
fn problems_roll_up_to_tree_ancestors_and_the_list_row() {
    let (app, _dir, macro_id, action_id) = app_with_macro();
    app.core
        .report
        .problems
        .lock()
        .error(Path::action(action_id), "bad blur");
    app.core
        .report
        .problems
        .lock()
        .error(Path::macro_(macro_id), "cannot run");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let state = harness.state();
    let flagged = state
        .tree_rows
        .iter()
        .filter(|r| r.problem.is_some())
        .count();
    assert!(
        flagged >= 2,
        "the action row and its ancestors are marked ({flagged})"
    );
    assert!(
        state.macro_rows.iter().any(|row| matches!(
            row,
            MacroListRow::Macro { id, problem: Some(_), .. } if *id == macro_id
        )),
        "the macro's list row is marked"
    );
    assert!(
        harness.rects_containing("Error: bad blur").len() >= 2,
        "the marks render in the tree"
    );
    // The mark follows the row's name, not in it, and its own tip says
    // each reason.
    assert!(harness.has_label("Farm"), "the name carries no mark");
    let rows_mark = harness
        .state()
        .macro_rows
        .iter()
        .find_map(|row| match row {
            MacroListRow::Macro { problem, .. } => problem.clone(),
            MacroListRow::Group { .. } | MacroListRow::Broken { .. } => None,
        })
        .expect("the list row's mark");
    assert!(rows_mark.text().contains("Error: cannot run"));
    let before = harness.label_rects(rows_mark.text()).len();
    harness.hover_label(rows_mark.text());
    harness.run();
    assert!(
        harness.label_rects(rows_mark.text()).len() > before,
        "hovering the mark says why"
    );
    // In the action tree the mark's tip shows alone, without the row's.
    let row_tip = "Search area: ";
    harness.hover_label("Error: bad blur");
    harness.run();
    assert!(harness.label_rects("Error: bad blur").len() >= 2);
    assert!(!harness.has_label_contains(row_tip), "only the mark's tip");
    harness.hover_label("Image Search: Find");
    harness.run();
    assert!(harness.has_label_contains(row_tip), "the row's own tip");
    if env::audit_requested() {
        let kept =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
        std::fs::create_dir_all(&kept).expect("audit dir");
        harness
            .screenshot(&kept.join("problem-mark-rows.png"))
            .expect("page renders to a screenshot");
    }

    harness
        .state_mut()
        .core
        .report
        .problems
        .lock()
        .retain_not_at(&Path::action(action_id));
    harness
        .state_mut()
        .core
        .report
        .problems
        .lock()
        .retain_not_at(&Path::macro_(macro_id));
    harness.run_steps(1);
    assert!(
        harness
            .state()
            .tree_rows
            .iter()
            .all(|r| r.problem.is_none()),
        "clearing the problems unmarks the tree"
    );
}

/// Warnings dismiss from the status line; errors stay.
#[test]
fn status_dismisses_warnings_but_keeps_errors() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    app.core
        .report
        .problems
        .lock()
        .warning(Path::root(), "careful");
    app.core
        .report
        .problems
        .lock()
        .error(Path::root(), "broken");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    // With an error present the status line shows the error;
    // dismiss is offered alongside warnings only. Clear the
    // error to reach the warnings branch.
    harness
        .state_mut()
        .core
        .report
        .problems
        .lock()
        .retain_not_at(&Path::root());
    harness
        .state_mut()
        .core
        .report
        .problems
        .lock()
        .warning(Path::root(), "later");
    harness.run_steps(1);
    assert!(harness.has_label("Dismiss warnings"));
    harness.click_label("Dismiss warnings");
    harness.run_steps(1);
    let problems = harness.state().core.report.problems.lock();
    assert!(
        problems.iter().all(|p| p.severity != Severity::Warning),
        "warnings dismissed"
    );
}

/// The enablement table (`shell.md` Commands): every command,
/// every state — clean, dirty, running, read-only.
#[test]
fn command_enablement_table() {
    let (mut app, _dir, macro_id, action_id) = app_with_macro();
    let macro_path = Path::macro_(macro_id);
    let action_path = Path::action(action_id);
    // Clean draft, history present, nothing running.
    assert!(
        !app.command_enabled(&action_path, Command::Save),
        "clean-save"
    );
    assert!(app.command_enabled(&macro_path, Command::Delete), "delete");
    assert!(app.command_enabled(&macro_path, Command::Rename), "rename");
    assert!(
        app.command_enabled(&macro_path, Command::Duplicate),
        "duplicate"
    );
    assert!(app.command_enabled(&Path::root(), Command::New), "new");
    assert!(app.command_enabled(&Path::root(), Command::Undo), "undo");
    assert!(
        !app.command_enabled(&Path::root(), Command::Redo),
        "redo-empty"
    );
    assert!(
        !app.command_enabled(&Path::root(), Command::StopRun),
        "stop-idle"
    );
    assert!(
        !app.command_enabled(&Path::root(), Command::DismissWarnings),
        "no-warnings"
    );
    // Dirty draft: Save enables.
    {
        let draft = app.draft.get_mut().expect("draft");
        if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
            search.blur = 42;
        }
    }
    app.draft.measure();
    assert!(
        app.command_enabled(&action_path, Command::Save),
        "dirty-save"
    );
    // While a macro runs, every command that changes it is off.
    app.running = Some(app.core.platform.jobs.spawn(|| ()));
    assert!(
        !app.command_enabled(&action_path, Command::Save),
        "running-save"
    );
    assert!(
        !app.command_enabled(&macro_path, Command::Delete),
        "running-delete"
    );
    assert!(
        !app.command_enabled(&macro_path, Command::Rename),
        "running-rename"
    );
    assert!(
        !app.command_enabled(&Path::root(), Command::New),
        "running-new"
    );
    assert!(
        !app.command_enabled(&Path::root(), Command::Undo),
        "running-undo"
    );
    assert!(
        app.command_enabled(&Path::root(), Command::StopRun),
        "running-stop"
    );
    app.running = None;
    // A warning enables its dismiss.
    app.core
        .report
        .problems
        .lock()
        .warning(Path::root(), "careful");
    assert!(
        app.command_enabled(&Path::root(), Command::DismissWarnings),
        "warnings-dismiss"
    );
}

/// A read-only library (db.yaml did not load) enables no change.
#[test]
fn command_enablement_on_a_readonly_library() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    data.create().expect("data dir");
    std::fs::write(data.db_file(), "this is not a db\n").expect("bad db");
    let app = SqyreApp::load_headless(&data).expect("app opens read-only");
    assert!(!app.gate().writable, "no writer");
    assert!(
        !app.command_enabled(&Path::root(), Command::New),
        "readonly-new"
    );
    assert!(
        !app.command_enabled(&Path::root(), Command::Undo),
        "readonly-undo"
    );
}

/// Loading the library again clears undo (shell.md): a reload is a
/// new library handle whose history starts empty.
#[test]
fn reload_clears_undo() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    assert!(app.gate().undo.can_undo, "the create is one undo step");
    app.reload_library();
    assert!(
        !app.gate().undo.can_undo,
        "a reload starts with empty history"
    );
    assert!(
        app.core
            .library
            .handle
            .library()
            .macro_(&NameKey::of("Farm"))
            .is_some(),
        "the macro survives the reload"
    );
}

/// Startup prunes trash past the keep window and keeps the
/// recent (page-shell Startup).
#[test]
fn load_prunes_old_trash_and_keeps_recent() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    let now = std::time::SystemTime::now();
    let now_secs = now
        .duration_since(std::time::UNIX_EPOCH)
        .expect("now")
        .as_secs();
    let old = data
        .path()
        .join("trash/1-11111111-2222-3333-4444-555555555555");
    let recent = data.path().join(format!(
        "trash/{now_secs}-11111111-2222-3333-4444-555555555555"
    ));
    std::fs::create_dir_all(&old).expect("old trash");
    std::fs::create_dir_all(&recent).expect("recent trash");
    let _app = SqyreApp::load_headless(&data).expect("app loads");
    assert!(!old.exists(), "the old entry was pruned");
    assert!(recent.exists(), "the recent entry stayed");
}

/// Esc on a page with nothing open returns to the macro page:
/// the last step of the cascade (surfaces.md).
#[test]
fn esc_on_a_page_with_nothing_open_returns_to_the_macros_page() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Settings");
    harness.run_steps(2);
    assert_eq!(harness.state().page, PageKind::Settings);
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);
    assert_eq!(
        harness.state().page,
        PageKind::Macros,
        "Esc went back to the macro page"
    );
}

/// Esc clears a typed list query before leaving the page
/// (surfaces.md): on Macros the filter empties and the rows
/// return; on Settings and the Data Editor the same press
/// stays put, and only the next Esc (query empty) goes back.
#[test]
fn esc_clears_the_page_list_query_before_leaving_the_page() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Barley", &[]);
    tagged_macro(&mut app, "Wheat", &[]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.type_into_label("Search macros", "wheat");
    harness.run_steps(2);
    assert!(
        harness.rects_containing("Barley").is_empty()
            && !harness.rects_containing("Wheat").is_empty()
            && harness.state().macro_query == "wheat",
        "the filter holds Barley back"
    );
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);
    let state = harness.state();
    assert_eq!(state.macro_query, "", "Esc cleared the macro query");
    assert_eq!(state.page, PageKind::Macros, "and stayed on the page");

    harness.click_label("Settings");
    harness.run_steps(2);
    harness.type_into_label("Search settings", "panic");
    harness.run_steps(2);
    assert_eq!(harness.state().settings_query, "panic");
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);
    let state = harness.state();
    assert_eq!(state.settings_query, "", "Esc cleared the settings query");
    assert_eq!(
        state.page,
        PageKind::Settings,
        "and did not leave the page yet"
    );
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);
    assert_eq!(
        harness.state().page,
        PageKind::Macros,
        "the next Esc, query empty, goes back"
    );

    harness.click_label("Data Editor");
    harness.run_steps(2);
    harness.type_into_label("Search programs", "zzz");
    harness.run_steps(2);
    assert_eq!(harness.state().program_query, "zzz");
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);
    let state = harness.state();
    assert_eq!(state.program_query, "", "Esc cleared the program query");
    assert_eq!(state.page, PageKind::Data, "and stayed on the page");
}

/// A shell shortcut does nothing while a text field holds
/// focus (surfaces.md): undo and Delete wait for the field;
/// the palette toggle does not.
#[test]
fn shell_shortcuts_wait_behind_a_focused_field_but_the_palette_toggle_does_not() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    let barn =
        Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Barn"), MacroMeta::default());
    assert!(app.core.commit(vec![barn], &Path::root()));
    app.refresh_derived();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.type_into_label("Search macros", "x");
    harness.run_steps(2);
    harness.press_command_test_key(sqyre_ui::test::TestKey::Z);
    harness.run_steps(2);
    assert!(
        harness
            .state()
            .core
            .library
            .handle
            .library()
            .macros()
            .id(&NameKey::of("Barn"))
            .is_some(),
        "undo did not act behind the focused field"
    );
    harness.press_test_key(sqyre_ui::test::TestKey::Delete);
    harness.run_steps(2);
    assert!(
        harness.state().pending_delete.is_none(),
        "Delete did not act behind the focused field"
    );
    // The palette toggle is the exception to the focus gate
    // (surfaces.md): it acts behind the focused field, and
    // again from its own search field to close.
    harness.press_command_test_key(sqyre_ui::test::TestKey::K);
    harness.run_steps(2);
    assert!(
        harness.state_mut().palette.view().is_some(),
        "Ctrl+K opened the palette behind the focused field"
    );
    harness.press_command_test_key(sqyre_ui::test::TestKey::K);
    harness.run_steps(2);
    assert!(
        harness.state_mut().palette.view().is_none(),
        "Ctrl+K closed the palette from its own search field"
    );
}

/// An empty list says what it would hold; a filter that
/// matches nothing says so (lists.md).
#[test]
fn empty_and_no_match_states_say_so() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(harness.has_label("No macros yet"), "the empty list says so");
    harness.type_into_label("Search macros", "farm");
    harness.run_steps(2);
    assert!(
        harness.has_label_contains("No match for"),
        "the filter that matches nothing says so"
    );
}

/// The toolbar's page tabs stand in page order on one row,
/// and the status line in the row under them shows the newest problem
/// (shell.md).
#[test]
fn toolbar_tabs_are_in_page_order_and_the_status_line_shows() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    app.core
        .report
        .problems
        .lock()
        .error(Path::action(action_id), "bad blur");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let topmost = |label: &str| {
        harness
            .label_rects(label)
            .into_iter()
            .min_by(|a, b| a[1].total_cmp(&b[1]))
            .unwrap_or_else(|| panic!("{label} tab renders"))
    };
    let macros = topmost("Macros");
    let data = topmost("Data Editor");
    let settings = topmost("Settings");
    assert!(
        (macros[1] - data[1]).abs() < 2.0 && (data[1] - settings[1]).abs() < 2.0,
        "the tabs share one toolbar row ({macros:?} {data:?} {settings:?})"
    );
    assert!(
        macros[0] < data[0] && data[0] < settings[0],
        "Macros, Data Editor, Settings in that order"
    );
    let status = harness.rects_containing("problem(s): bad blur");
    assert_eq!(status.len(), 1, "the status line shows the newest problem");
    assert!(
        status[0][1] > macros[3],
        "the status line sits under the tabs"
    );
    assert!(
        status[0][3] < macros[3] + 40.0,
        "the status line is in the row directly under the tabs, \
         not a bottom panel ({status:?} vs tabs bottom {})",
        macros[3]
    );
}

/// Leaving a page closes its Logs window first, and settings
/// saving keeps running on other pages (shell.md).
#[test]
fn leaving_a_page_closes_its_logs_and_polling_keeps_running() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.state_mut().logs.open(action_id);
    harness.click_label("Settings");
    harness.run_steps(2);
    assert_eq!(harness.state().page, PageKind::Settings);
    assert!(
        harness.state_mut().logs.view().is_none(),
        "leaving the page closed its Logs window"
    );
    harness.click_label("Data Editor");
    harness.run_steps(2);
    assert_eq!(harness.state().page, PageKind::Data);
    let state = harness.state_mut();
    state.core.settings.value.runtime.panic_key =
        Some(sqyre_persist::PanicKey::Unknown("xyz".into()));
    state.apply(vec![]);
    let loaded = Settings::load(&state.core.library.data_dir).expect("settings load");
    assert!(
        matches!(
            &loaded.runtime.panic_key,
            Some(sqyre_persist::PanicKey::Unknown(name)) if name == "xyz"
        ),
        "the setting saved while the Data Editor page shows: {:?}",
        loaded.runtime.panic_key
    );
}

/// While macro recording captures, the hub fan snaps shut
/// (recording-input.md); the buttons themselves clear through
/// the empty snapshot sync (overlay crate test).
#[test]
fn capturing_snaps_the_hub_fan_shut() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let state = harness.state_mut();
    state.hub_fan_expanded = true;
    state.core.platform.bridges.recording.arm();
    assert!(
        state.core.platform.bridges.recording.is_armed(),
        "recording is armed"
    );
    harness.run_steps(2);
    assert!(
        !harness.state().hub_fan_expanded,
        "the fan snapped shut while capturing"
    );
    assert!(
        harness.state().core.platform.bridges.recording.is_armed(),
        "the frame did not consume the recording"
    );
}

/// Shell shortcuts: Delete asks before deleting the
/// selection, and Ctrl/Cmd+Z undoes (surfaces.md, shell.md).
#[test]
fn shell_shortcuts_delete_and_undo() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.press_test_key(sqyre_ui::test::TestKey::Delete);
    harness.run_steps(2);
    assert!(
        harness.state().pending_delete.is_some(),
        "Delete asked before deleting the selected action"
    );
    harness.click_label("Cancel");
    harness.run_steps(2);
    assert!(
        harness.state().pending_delete.is_none(),
        "Cancel dismissed the confirm"
    );
    harness.press_command_test_key(sqyre_ui::test::TestKey::Z);
    harness.run_steps(2);
    assert_eq!(
        harness.state().macro_names.len(),
        1,
        "Ctrl+Z undid the insert, not the macro"
    );
}

/// The Android kit is rebuilt only on a commit or a settled
/// settings change — never per frame (8a: no frame without a
/// change rebuilds the kit).
#[test]
fn android_kit_rebuilds_only_on_commit_or_settings_change() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    let built = harness
        .state()
        .shell_events
        .kit_generation()
        .expect("a kit was built at load");
    harness.run_steps(3);
    assert_eq!(
        harness.state().shell_events.kit_generation(),
        Some(built),
        "frames without a change rebuild nothing"
    );
    tagged_macro(harness.state_mut(), "Kit", &[]);
    assert_eq!(
        harness.state().shell_events.kit_generation(),
        Some(built + 1),
        "a commit rebuilds the kit once"
    );
    harness.state_mut().macro_sort = SortDir::Descending;
    harness.state_mut().apply(vec![]);
    assert_eq!(
        harness.state().shell_events.kit_generation(),
        Some(built + 2),
        "a settled settings change rebuilds the kit once"
    );
    harness.run_steps(2);
    assert_eq!(
        harness.state().shell_events.kit_generation(),
        Some(built + 2),
        "and frames after that rebuild nothing"
    );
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
        app.running,
        Some(active.job),
        "the frame adopted the tap's job"
    );
    assert_eq!(
        app.running_macro.as_ref().map(|name| name.as_str()),
        Some("Slow")
    );
    assert_eq!(app.running_macro_id, Some(macro_id));

    // A foreground launch refuses while the tap's run flies,
    // like every other origin.
    app.launch_named(&EntityName::<kind::Macro>::new("Slow"), Launch::Toolbar);
    assert_eq!(app.running, Some(active.job), "still the tap's run");

    app.shell_events.request_stop();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        app.poll_jobs();
        if app.running.is_none() {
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

/// An overlay tap on a macro that cannot run surfaces the
/// same launch error as the toolbar's, at the macro's path.
#[test]
fn overlay_button_on_an_unrunnable_macro_reports_through_the_kit() {
    use sqyre_domain::VariableType;
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Bad", &[]);
    let macro_id = app.macro_names[0].0;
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
        if app.running.is_none() && !app.shell_events.is_running() {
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

#[test]
fn owner_copy_broken_count() {
    let Some(path) = env::owner_data_copy() else {
        return;
    };
    let handle = LibraryHandle::load(&DataDir::at(&path));
    let library = handle.library();
    println!(
        "owner copy: {} macros, {} broken macros, {} programs, {} broken programs",
        library.macros().len(),
        library.broken_macros().len(),
        library.programs().len(),
        library.broken_programs().len()
    );
    for broken in library.broken_macros() {
        println!("broken macro: {} ({})", broken.name(), broken.error());
    }
    for broken in library.broken_programs() {
        println!("broken program: {}", broken.name());
    }
}

/// Any change to the library may have replaced an image the running
/// search holds decoded (`search-detection.md`).
#[test]
fn a_library_change_forgets_the_searched_templates() {
    let (mut app, _dir) = fixture_app();
    let templates = std::sync::Arc::new(sqyre_ports::test_support::ScriptedSearch::new(vec![]));
    app.core.platform.adapters.templates = templates.clone();
    tagged_macro(&mut app, "Farm", &[]);
    app.refresh_if_changed();
    let after = templates.forgotten();
    assert!(after > 0);
    app.refresh_if_changed();
    assert_eq!(templates.forgotten(), after, "nothing changed");
}
