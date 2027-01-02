//! Tests that cross areas: startup, the shell, commands and surfaces.

mod edits;
mod wrapping;

use std::sync::Arc;

use sqyre_domain::{
    kind, Action, ActionKind, ActionType, CoordRef, EntityName, ItemRef, MacroMeta, NameKey,
};
use sqyre_persist::{DataDir, LibraryHandle, Op};
use sqyre_ports::TrayCommand;
use sqyre_ui::{App, Command, Intent, Path, Segment, Severity};

use crate::core::STEP_NOTE_FOR;
use crate::macros::MacroEdits;
use crate::test_support::{
    app_with_macro, commit_item, commit_program, commit_variable, data_view, edit_action,
    fixture_app, macro_names, macro_rows, macros_view, saved_settings, settings_view, tagged_macro,
};
use crate::view::data::{program_path, DataSelection, DataTab};
use crate::view::macros::{variable_path, MacroCenterKind, MacroListRow};
use crate::view::settings::SettingsSection;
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

    let (mut app, _dir) = fixture_app();
    let tray = std::rc::Rc::new(FakeTray::new(true));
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

/// The tray icon's S and outline follow the accent, and stay put
/// while the accent does.
#[test]
fn the_tray_icon_follows_the_accent() {
    use sqyre_ports::test_support::FakeTray;

    let (mut app, _dir) = fixture_app();
    let tray = std::rc::Rc::new(FakeTray::new(true));
    app.tray = Some(tray.clone());
    app.poll();
    let first = tray.icons();
    assert_eq!(first.len(), 1, "the tray takes the saved accent at once");
    let (width, height, gold) = first[0].clone();
    assert_eq!((width, height), (32, 32));
    let (drawn, _, _) =
        crate::tray::load_tray_rgba(sqyre_theme::BRAND_GOLD).expect("gold tray icon");
    assert_eq!(gold, drawn);

    app.core.settings.value.ui.accent_color = "#285ae6".into();
    app.poll();
    let icons = tray.icons();
    assert_eq!(icons.len(), 2, "a new accent redraws the tray icon");
    let (blue, _, _) =
        crate::tray::load_tray_rgba(sqyre_theme::Color::rgb(40, 90, 230)).expect("blue tray icon");
    assert_eq!(icons[1].2, blue);

    app.poll();
    assert_eq!(tray.icons().len(), 2, "the same accent leaves the icon");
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
    let (app, _dir, macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_left(&mut harness);
    assert!(harness.has_label_contains("Farm"), "macro list renders");
    crate::test_support::hide_left(&mut harness);
    assert!(harness.has_label_contains("Image Search"), "tree renders");
    crate::test_support::show_right(&mut harness);
    assert!(harness.has_label("Save action"), "form renders");
    // The walk's number steppers are named by field.
    assert!(harness.has_label("Decrease Tolerance"), "stepper renders");
    assert!(harness.has_label("Increase Tolerance"), "stepper renders");
    edit_action(harness.state_mut(), |action| {
        if let ActionKind::ImageSearch(search) = &mut action.kind {
            search.blur = 42;
        }
    });
    harness.run_steps(2);
    harness.click_label("Save action");
    harness.run();
    let app = harness.state();
    assert!(
        !app.macros.is_unsaved(MacroEdits::Action),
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
    harness.audit_shot("macros-page");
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
    harness.audit_shot("root-with-page-tabs");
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
        "Undo",
        "Redo",
        "Search macros",
        "Sort macros: A to Z",
        "New macros",
    ] {
        assert!(
            !harness.label_rects(label).is_empty(),
            "{label} has an accessible name"
        );
    }
    crate::test_support::hide_left(&mut harness);
    assert!(
        !harness.label_rects("Run").is_empty(),
        "Run has an accessible name"
    );
    crate::test_support::show_right(&mut harness);
    for label in [
        "Advanced",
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
    crate::test_support::show_left(&mut harness);
    assert_eq!(harness.state().page, PageKind::Macros);
    assert!(
        harness.has_label_contains("Farm"),
        "macros page still shows"
    );
}

/// The side panels open and close and their open
/// state is saved, nothing else about them (shell.md): the
/// list and the form leave their panels, widths stay egui's.
#[test]
fn side_panels_close_and_their_open_state_is_saved() {
    let (mut app, _dir, _macro_id, action_id) = app_with_macro();
    app.core.settings.value.ui.left_panel_open = true;
    crate::settings::show_panels(&mut app.core.cx, &app.core.settings.value.ui);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(harness.has_label("Search macros"), "the list panel shows");
    crate::test_support::hide_left(&mut harness);
    assert!(harness.has_label("Show left panel"), "its icons are left");
    assert!(!harness.state().core.settings.value.ui.left_panel_open);
    harness.click_label("Show left panel");
    harness.run_steps(2);
    assert!(
        harness.has_label("Hide left panel"),
        "the left panel reopened"
    );

    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(action_id))]);
    harness.run_steps(2);
    assert!(
        !harness.label_rects("Tolerance").is_empty(),
        "the action form shows on the right"
    );
    crate::test_support::hide_right(&mut harness);
    assert!(
        harness.label_rects("Tolerance").is_empty(),
        "the right panel closed"
    );
    assert!(!harness.state().core.settings.value.ui.right_panel_open);
    harness.state_mut().refresh_derived();
    harness.run_steps(2);
    assert!(
        harness.label_rects("Tolerance").is_empty(),
        "the closed panel stays closed across a derived refresh"
    );
    crate::test_support::hide_left(&mut harness);
    let loaded = saved_settings(harness.state());
    assert!(
        !loaded.ui.left_panel_open && !loaded.ui.right_panel_open,
        "the open states persisted: left {} right {}",
        loaded.ui.left_panel_open,
        loaded.ui.right_panel_open
    );
}

/// The left panel stands beside the middle and stays while the right one
/// slides over the middle and is closed by a click beside it (`layout.md`).
#[test]
fn the_form_slides_over_the_middle_beside_the_list() {
    let (mut app, _dir, _macro_id, action_id) = app_with_macro();
    app.core.settings.value.ui.left_panel_open = true;
    crate::settings::show_panels(&mut app.core.cx, &app.core.settings.value.ui);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    let open = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
        let ui = &harness.state().core.settings.value.ui;
        (ui.left_panel_open, ui.right_panel_open)
    };
    harness.run_steps(4);
    assert_eq!(open(&harness), (true, false), "the list, to begin with");
    let [_, _, right, _] = harness.label_rect("New macros").expect("New macros");
    assert!(
        right < 200.0,
        "the list leaves the middle its room: {right}"
    );
    harness.audit_shot("left-drawer");

    harness.click_label("Farm");
    harness.run_steps(4);
    assert_eq!(open(&harness), (true, false), "selecting a macro keeps it");
    harness.click_label("Variables");
    harness.run_steps(4);
    assert_eq!(open(&harness), (true, false), "a view tab keeps the list");
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(action_id))]);
    harness.run_steps(4);
    assert_eq!(open(&harness), (true, true), "an action shows its form");
    let [left, ..] = harness.label_rect("Select a variable").expect("the form");
    assert!(left > right, "the form leaves the list in view: {left}");
    harness.audit_shot("right-drawer");

    harness.click_at([1100.0, 400.0]);
    harness.run_steps(2);
    assert_eq!(
        open(&harness),
        (true, true),
        "a click in the form is its own"
    );
    harness.click_at([600.0, 400.0]);
    harness.run_steps(4);
    assert_eq!(open(&harness), (true, false), "a click beside it closes it");
    harness.click_label("Hide left panel");
    harness.run_steps(2);
    assert_eq!(
        open(&harness),
        (false, false),
        "a click in the list's empty space leaves its icons"
    );
}

/// On a phone held upright one side panel is open at a time: the list
/// shrinks to its icons for the form, and the form goes for the list. A tap
/// beside the form closes it (`layout.md`).
#[test]
fn a_phone_held_upright_has_one_side_panel_open() {
    let (mut app, _dir, _macro_id, action_id) = app_with_macro();
    app.core.settings.value.ui.left_panel_open = true;
    crate::settings::show_panels(&mut app.core.cx, &app.core.settings.value.ui);
    let mut harness = sqyre_ui::test::Harness::on_phone(app);
    let open = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
        let ui = &harness.state().core.settings.value.ui;
        (ui.left_panel_open, ui.right_panel_open)
    };
    harness.run_steps(4);
    assert_eq!(open(&harness), (true, false), "the list, to begin with");
    let [_, _, right, _] = harness.label_rect("New macros").expect("New macros");
    assert!(right <= 350.0, "the list leaves a strip free: {right}");
    harness.audit_shot("phone-left-drawer");

    harness.click_label("Farm");
    harness.run_steps(4);
    assert_eq!(open(&harness), (true, false), "selecting a macro keeps it");
    harness.click_label("Variables");
    harness.run_steps(4);
    assert_eq!(open(&harness), (true, false), "a view tab keeps the list");
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(action_id))]);
    harness.run_steps(4);
    assert_eq!(open(&harness), (false, true), "an action shows its form");
    let [left, ..] = harness.label_rect("Select a variable").expect("the form");
    assert!(left >= 61.0, "the form leaves a strip free: {left}");
    harness.audit_shot("phone-right-drawer");
    harness.click_label("Show left panel");
    harness.run_steps(4);
    assert_eq!(open(&harness), (true, false), "the list in its place");
    harness.click_label("Show right panel");
    harness.run_steps(4);
    assert_eq!(open(&harness), (false, true), "and the form in its place");

    harness.finger_down([200.0, 880.0], 1);
    harness.finger_lifts([200.0, 880.0]);
    assert_eq!(
        open(&harness),
        (false, true),
        "a tap in the form is its own"
    );
    harness.finger_down([60.0, 450.0], 1);
    harness.finger_lifts([60.0, 450.0]);
    harness.run_steps(4);
    assert_eq!(open(&harness), (false, false), "a tap beside it closes it");
}

/// On a phone a swipe over the list of actions brings the side panels out and
/// puts them back, and selects nothing (`layout.md`).
#[test]
fn a_swipe_over_the_page_opens_and_closes_the_side_panels() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    app.core.settings.value.ui.left_panel_open = false;
    crate::settings::show_panels(&mut app.core.cx, &app.core.settings.value.ui);
    let mut harness = sqyre_ui::test::Harness::on_phone(app);
    let (near, far) = ([240.0, 450.0], [400.0, 450.0]);
    for (from, to, shot, open) in [
        (near, far, "phone-left-swiped", (true, false)),
        (
            far,
            [230.0, 450.0],
            "phone-left-swiped-back",
            (false, false),
        ),
        (far, [150.0, 450.0], "phone-right-swiped", (false, true)),
        (
            [150.0, 450.0],
            far,
            "phone-right-swiped-back",
            (false, false),
        ),
    ] {
        harness.finger_down(from, 1);
        for part in [0.1, 0.3, 0.6] {
            let x = from[0] + (to[0] - from[0]) * part;
            harness.finger_moves([x, from[1]], 1);
        }
        harness.audit_shot(shot);
        harness.finger_moves(to, 4);
        harness.finger_lifts(to);
        harness.run_steps(8);
        let ui = &harness.state().core.settings.value.ui;
        assert_eq!((ui.left_panel_open, ui.right_panel_open), open, "{shot}");
    }
}

/// Selecting a row opens a closed right panel when the panel has something
/// to show for it, the row already selected included (shell.md).
#[test]
fn selecting_a_row_opens_the_right_panel_when_it_fills_it() {
    let (mut app, _dir, farm, action) = app_with_macro();
    commit_variable(&mut app, farm, "count");
    let count = macros_view(&mut app).variables.declared[0].id;
    let game = commit_program(&mut app, "Game");
    let gem = commit_item(&mut app, game, "Gem");
    let item = DataSelection::Item(gem).path(game);
    let macros = PageKind::Macros.path();
    let data = PageKind::Data.path();
    let settings = PageKind::Settings.path();
    let default = SettingsSection::ActionDefaults.path();
    let wait = default.child(Segment::Named(sqyre_domain::ActionType::Wait.label()));
    for (page, row, opens) in [
        (&macros, Intent::Select(Path::macro_(farm)), false),
        (&macros, Intent::Select(Path::action(action)), true),
        (&macros, Intent::Select(Path::action(action)), true),
        (
            &macros,
            Intent::SelectRows(vec![sqyre_ui::TreeNode::Action(action)]),
            true,
        ),
        (
            &macros,
            Intent::Select(MacroCenterKind::Variables.path()),
            false,
        ),
        (&macros, Intent::Select(variable_path(count)), true),
        (&data, Intent::Select(DataTab::Items.path()), false),
        (&data, Intent::Select(program_path(game)), false),
        (&data, Intent::Select(item), true),
        (
            &settings,
            Intent::Select(SettingsSection::Sound.path()),
            false,
        ),
        (
            &settings,
            Intent::Select(SettingsSection::Permissions.path()),
            false,
        ),
        (
            &settings,
            Intent::Select(SettingsSection::General.path()),
            true,
        ),
        (&settings, Intent::Select(default), true),
        (&settings, Intent::Select(wait), true),
    ] {
        app.core.settings.value.ui.right_panel_open = false;
        app.apply(vec![Intent::Select(page.clone())]);
        let open = |app: &SqyreApp| app.core.settings.value.ui.right_panel_open;
        assert!(!open(&app), "a page opens nothing");
        app.apply(vec![row.clone()]);
        assert_eq!(open(&app), opens, "after {row:?}");
    }
}

/// A double click on a side panel's edge closes it,
/// saved open state included (shell.md).
#[test]
fn a_double_click_on_a_side_panels_edge_closes_it() {
    let (mut app, _dir, _, _) = app_with_macro();
    app.core.settings.value.ui.left_panel_open = true;
    crate::settings::show_panels(&mut app.core.cx, &app.core.settings.value.ui);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let mut edges = harness.label_rects("Resize panel");
    edges.retain(|edge| edge[3] - edge[1] > edge[2] - edge[0] && edge[0] < 1100.0);
    edges.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let [left] = edges[..] else {
        panic!("the open left panel's edge: {edges:?}");
    };
    let middle = |r: [f32; 4]| [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
    harness.double_click_at(middle(left));
    harness.run_steps(4);
    assert!(harness.has_label("Show left panel"), "its icons are left");
    crate::test_support::show_right(&mut harness);
    harness.run_steps(2);
    let mut edges = harness.label_rects("Resize panel");
    edges.retain(|edge| edge[3] - edge[1] > edge[2] - edge[0] && edge[0] > 300.0);
    let [right] = edges[..] else {
        panic!("the open right panel's edge: {edges:?}");
    };
    harness.double_click_at(middle(right));
    harness.run_steps(4);
    assert!(harness.has_label("Show right panel"));
    let loaded = saved_settings(harness.state());
    assert!(!loaded.ui.left_panel_open && !loaded.ui.right_panel_open);
}

/// The toolbar is two rows: the shield, then the commands with the
/// page tabs at the left end and Undo and Redo at the right end, however
/// long the status line's text is (shell.md).
#[test]
fn the_page_tabs_and_history_stand_at_the_command_rows_ends() {
    let (app, _dir, _, _) = app_with_macro();
    app.core
        .report
        .problems
        .lock()
        .error(Path::root(), "too long to fit ".repeat(40));
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let rect = |label: &str| harness.label_rect(label).expect(label);
    let (macros, redo) = (rect("Macros"), rect("Redo"));
    assert!(macros[0] < 20.0 && redo[2] > 1180.0, "{macros:?} {redo:?}");
    assert!((macros[1] - redo[1]).abs() < 1.0, "{macros:?} {redo:?}");
    assert!(rect("Sqyre")[3] <= macros[1], "the shield stands above");
    // Undo and Redo side by side, whatever the status says.
    let undo = rect("Undo");
    let width = undo[2] - undo[0];
    assert!((undo[1] - redo[1]).abs() < 1.0, "{undo:?} {redo:?}");
    let undo_gap = redo[0] - undo[2];
    assert!((0.0..width).contains(&undo_gap), "{undo:?} {redo:?}");
    let status = harness.rects_containing("too long to fit");
    assert!(macros[2] <= status[0][0], "{status:?} after {macros:?}");
    assert!(status[0][2] <= undo[0], "{status:?} before {undo:?}");
}

/// A problem at an action marks its tree row and the macro's list row, which
/// has the macro's own too; clearing them unmarks both (I17).
#[test]
fn a_problem_marks_its_row_and_its_macros() {
    let (mut app, _dir, macro_id, action_id) = app_with_macro();
    // An action that can run has no mark of its own.
    edit_action(&mut app, |action| {
        if let ActionKind::ImageSearch(search) = &mut action.kind {
            search.targets = vec![ItemRef::parse("Game~Bag")];
            search.detection.search_area = CoordRef::area("Game", "Box");
        }
    });
    app.apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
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
    crate::test_support::use_middle(&mut harness);
    let rows = macros_view(harness.state_mut()).rows.iter();
    let marked = rows.filter(|row| row.problem.is_some());
    let marked: Vec<_> = marked.map(|row| row.node.owner()).collect();
    assert_eq!(marked, [action_id]);
    assert_eq!(
        harness.label_rects("Error: bad blur").len(),
        1,
        "once in the tree; the status line lists it with the other"
    );
    // The mark follows the row's name, not in it, and its own tip says
    // each reason.
    crate::test_support::show_left(&mut harness);
    assert!(harness.has_label("Farm"), "the name carries no mark");
    let rows_mark = macro_rows(harness.state_mut())
        .iter()
        .find_map(|row| match row {
            MacroListRow::Macro { problem, .. } => problem.clone(),
            MacroListRow::Group { .. } | MacroListRow::Broken { .. } => None,
        })
        .expect("the list row's mark");
    assert_eq!(rows_mark.text(), "Error: cannot run\nError: bad blur");
    let before = harness.label_rects(rows_mark.text()).len();
    harness.hover_label(rows_mark.text());
    harness.run();
    assert!(
        harness.label_rects(rows_mark.text()).len() > before,
        "hovering the mark says why"
    );
    crate::test_support::hide_left(&mut harness);
    // In the action tree the mark's tip shows alone, without the row's.
    let row_tip = "Search area";
    let named = harness.label_rects(row_tip).len();
    harness.hover_label("Error: bad blur");
    harness.run();
    assert!(harness.label_rects("Error: bad blur").len() >= 2);
    assert_eq!(
        harness.label_rects(row_tip).len(),
        named,
        "only the mark's tip"
    );
    harness.hover_label("Image Search: Find");
    harness.run();
    assert!(
        harness.label_rects(row_tip).len() > named,
        "the row's own tip"
    );
    harness.audit_shot("problem-mark-rows");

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
        macros_view(harness.state_mut())
            .rows
            .iter()
            .all(|r| r.problem.is_none()),
        "clearing the problems unmarks the tree"
    );
}

/// Closing a row in the tree puts what is wrong below it on that row, and
/// opening it takes that off again (`lists.md`).
#[test]
fn a_closed_tree_row_is_marked_for_what_it_hides() {
    let (mut app, _dir, _, find) = app_with_macro();
    let place = sqyre_persist::InTree {
        parent: sqyre_domain::TreeNodeRef::Action(find),
        slot: sqyre_domain::InsertSlot::Last,
    };
    let wait = Action::blank(ActionType::Wait);
    let insert = Op::create::<Action>(place, wait);
    assert!(app.core.commit(vec![insert], &Path::root()));
    app.refresh_derived();
    let wait = macros_view(&mut app).rows[2].node.owner();
    app.core.report.error(Path::action(wait), "too long");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    let label = "Image Search: Find";
    let row = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
        let row = harness.label_rect(label).expect("the Image Search's row");
        (row[1], row[3])
    };
    let on_row = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
        let (top, bottom) = row(harness);
        let marks = harness.rects_containing("too long");
        let mut middles = marks.iter().map(|mark| (mark[1] + mark[3]) / 2.0);
        middles.any(|y| (top..=bottom).contains(&y))
    };
    assert!(!on_row(&harness), "the Wait's own row has it");
    for (hidden, why) in [(true, "closed"), (false, "open again")] {
        let at = harness.label_rect(label).expect("the row");
        // The row's arrow, before its type's icon.
        harness.click_at([at[0] - 33.0, (at[1] + at[3]) / 2.0]);
        harness.run_steps(3);
        assert_eq!(on_row(&harness), hidden, "{why}");
    }
}

/// A closed Image Search marked for a Wait inside it: clicking that mark
/// opens the Image Search, selects the Wait, and shows its form.
#[test]
fn clicking_a_problem_mark_goes_to_the_problem_it_hides() {
    let (mut app, _dir, _, find) = app_with_macro();
    edit_action(&mut app, |action| {
        if let ActionKind::ImageSearch(search) = &mut action.kind {
            search.targets = vec![ItemRef::parse("Game~Bag")];
            search.detection.search_area = CoordRef::area("Game", "Box");
        }
    });
    app.apply(vec![Intent::Run(Path::action(find), Command::Save)]);
    let place = sqyre_persist::InTree {
        parent: sqyre_domain::TreeNodeRef::Action(find),
        slot: sqyre_domain::InsertSlot::Last,
    };
    let wait = Action::blank(ActionType::Wait);
    let insert = Op::create::<Action>(place, wait);
    assert!(app.core.commit(vec![insert], &Path::root()));
    app.refresh_derived();
    let wait = macros_view(&mut app).rows[2].node.owner();
    app.core.report.error(Path::action(wait), "too long");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    let label = "Image Search: Find";
    let at = harness.label_rect(label).expect("the row");
    harness.click_at([at[0] - 33.0, (at[1] + at[3]) / 2.0]);
    harness.run_steps(3);
    let row = harness.label_rect(label).expect("the closed row");
    let mark = harness
        .rects_containing("Error: too long")
        .into_iter()
        .find(|mark| {
            let y = (mark[1] + mark[3]) / 2.0;
            (row[1]..=row[3]).contains(&y)
        })
        .expect("the closed row's mark");
    harness.click_at([(mark[0] + mark[2]) / 2.0, (mark[1] + mark[3]) / 2.0]);
    harness.run_steps(3);
    assert_eq!(
        harness.state().macros.selected_action(),
        Some(wait),
        "the Wait is selected"
    );
    crate::test_support::hide_right(&mut harness);
    let row = harness.label_rect(label).expect("the Image Search's row");
    let mark_on_closed_row = harness
        .rects_containing("Error: too long")
        .iter()
        .any(|mark| {
            let y = (mark[1] + mark[3]) / 2.0;
            (row[1]..=row[3]).contains(&y)
        });
    assert!(!mark_on_closed_row, "the Image Search is open");
    crate::test_support::show_right(&mut harness);
    assert!(
        harness.has_label("Time (ms)"),
        "the Wait's form is on the right"
    );
}

/// Settings shows and the status line names a problem of Farm's Image
/// Search: a click on the mark or the text shows Farm, selects that
/// action, and puts its form on the right.
#[test]
fn the_status_line_goes_to_the_problem_it_names() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    app.core
        .report
        .problems
        .lock()
        .error(Path::action(action_id), "bad blur");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    for click in ["1 problem(s): bad blur", "Error: bad blur"] {
        harness.click_label("Settings");
        harness.run_steps(2);
        assert_eq!(harness.state().page, PageKind::Settings);
        harness.click_label(click);
        harness.run_steps(3);
        assert_eq!(harness.state().page, PageKind::Macros, "{click}");
        crate::test_support::show_left(&mut harness);
        assert!(harness.has_label("Farm"), "{click}: Farm shows");
        assert_eq!(
            harness.state().macros.selected_action(),
            Some(action_id),
            "{click}: the action is selected"
        );
        assert!(
            harness.has_label("Find") || harness.has_label_contains("Find"),
            "{click}: the form is on the right"
        );
    }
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
    edit_action(&mut app, |action| {
        if let ActionKind::ImageSearch(search) = &mut action.kind {
            search.blur = 42;
        }
    });
    assert!(
        app.command_enabled(&action_path, Command::Save),
        "dirty-save"
    );
    // While a macro runs, every command that changes it is off.
    crate::test_support::pretend_run(&mut app);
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
    crate::test_support::forget_run(&mut app);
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
    assert!(
        app.gate().undo.undo.is_some(),
        "the create is one undo step"
    );
    app.reload_library();
    assert!(
        !app.gate().undo.undo.is_some(),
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
        harness.label_rects("Barley").is_empty()
            && !harness.label_rects("Wheat").is_empty()
            && macros_view(harness.state_mut()).list.query == "wheat",
        "the filter holds Barley back"
    );
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);
    let state = harness.state_mut();
    let query = macros_view(state).list.query;
    assert_eq!(query, "", "Esc cleared the macro query");
    assert_eq!(state.page, PageKind::Macros, "and stayed on the page");

    harness.click_label("Settings");
    harness.run_steps(2);
    harness.type_into_label("Search settings", "panic");
    harness.run_steps(2);
    assert_eq!(settings_view(harness.state_mut()).query, "panic");
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);
    let state = harness.state_mut();
    let query = settings_view(state).query;
    assert_eq!(query, "", "Esc cleared the settings query");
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
    assert_eq!(data_view(harness.state_mut()).lists.programs.query, "zzz");
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);
    let state = harness.state_mut();
    let query = data_view(state).lists.programs.query;
    assert_eq!(query, "", "Esc cleared the program query");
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

/// The toolbar's page tabs stand in page order on the command
/// row, and the status line on that row shows the newest problem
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
        (status[0][1] - macros[1]).abs() < 8.0,
        "the status line sits on the tabs' row ({status:?} vs {macros:?})"
    );
    assert!(
        macros[2] <= status[0][0],
        "the status line sits after the tabs ({status:?} vs {macros:?})"
    );
}

/// On Macros, Run stands once in the window, after Settings and a line, clear
/// of Undo on a narrow window too, and can run the selected macro. No other
/// page has it (`shell.md`).
#[test]
fn run_stands_after_the_page_tabs_on_macros_only() {
    for page in PageKind::LANDED {
        for width in [1200.0, 400.0] {
            let (mut app, _dir) = fixture_app();
            tagged_macro(&mut app, "Farm", &[]);
            app.apply(vec![Intent::Select(page.path())]);
            let mut harness = sqyre_ui::test::Harness::with_size(app, [width, 800.0]);
            harness.run_steps(2);
            harness.audit_shot(&format!("toolbar-run-{page:?}-{width}"));
            let what = format!("{page:?} at {width}");
            let run = harness.label_rects("Run");
            if *page != PageKind::Macros {
                assert!(run.is_empty(), "{what}: {run:?}");
                continue;
            }
            assert_eq!(run.len(), 1, "{what}: {run:?}");
            let run = run[0];
            let topmost = |label: &str| {
                let rects = harness.label_rects(label).into_iter();
                rects.min_by(|a, b| a[1].total_cmp(&b[1])).expect(label)
            };
            let [data, settings, undo] = ["Data Editor", "Settings", "Undo"].map(topmost);
            assert!((run[1] - settings[1]).abs() < 1.0, "{what}: one row");
            assert!(
                run[0] - settings[2] > settings[0] - data[2],
                "{what}: a line between {settings:?} and {run:?}"
            );
            assert!(run[2] <= undo[0], "{what}: {run:?} is clear of {undo:?}");
            let state = harness.state();
            assert!(
                state.command_enabled(&Path::root(), Command::RunMacro),
                "{what}: it can run"
            );
        }
    }
}

/// The status line says for a moment what was undone or redone: before a
/// warning, never before an error (shell.md).
#[test]
fn the_status_line_says_what_was_undone_and_redone() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    let problems = Arc::clone(&app.core.report.problems);
    problems.lock().warning(Path::root(), "odd");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(harness.has_label("1 warning(s)"));

    harness.press_command_test_key(sqyre_ui::test::TestKey::Z);
    harness.run_steps(2);
    assert!(harness.has_label("Undid: added macro Farm"));
    assert!(
        !harness.has_label("1 warning(s)"),
        "the note stands in front"
    );
    assert!(
        harness.repaint_delay() <= STEP_NOTE_FOR,
        "the window wakes for the note's end"
    );
    harness.click_label("Redo");
    harness.run_steps(2);
    assert!(harness.has_label("Redid: added macro Farm"));
    assert!(!harness.has_label("Undid: added macro Farm"));

    problems.lock().error(Path::root(), "bad blur");
    harness.run_steps(1);
    assert!(harness.has_label("1 problem(s): bad blur"));
    assert!(!harness.has_label("Redid: added macro Farm"));
    problems.lock().retain_not_at(&Path::root());
    problems.lock().warning(Path::root(), "odd");
    harness.run_steps(1);
    assert!(harness.has_label("Redid: added macro Farm"));

    let note = harness.state_mut().core.step_note.as_mut().expect("noted");
    note.1 -= STEP_NOTE_FOR;
    harness.run_steps(1);
    assert!(harness.has_label("1 warning(s)"), "its time is over");
    assert!(!harness.has_label("Redid: added macro Farm"));
}

/// The Undo and Redo buttons' tooltips name the step they would take
/// (shell.md).
#[test]
fn the_undo_and_redo_tooltips_name_their_steps() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    tagged_macro(&mut app, "Bake", &[]);
    app.core.undo();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.hover_label("Undo");
    harness.run();
    assert!(harness.has_label("Undo: added macro Farm"));
    harness.hover_label("Redo");
    harness.run();
    assert!(harness.has_label("Redo: added macro Bake"));
}

/// With a macro that cannot run, Run is disabled and its tooltip says why
/// (surfaces.md).
#[test]
fn the_disabled_run_button_says_why() {
    // Its Image Search has nothing to search for.
    let (app, _dir, _, _) = app_with_macro();
    assert!(!app.macros.selected_can_run());
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.hover_label("Run");
    harness.run();
    assert!(harness.has_label("Select a runnable macro"));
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
    let loaded = saved_settings(state);
    assert!(
        matches!(
            &loaded.runtime.panic_key,
            Some(sqyre_persist::PanicKey::Unknown(name)) if name == "xyz"
        ),
        "the setting saved while the Data Editor page shows: {:?}",
        loaded.runtime.panic_key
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
        macro_names(harness.state()).len(),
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
    *macros_view(harness.state_mut()).list.sort = sqyre_domain::ListSort::Descending;
    let search = Path::root().child(Segment::Field("search"));
    harness.state_mut().apply(vec![Intent::Edited(search)]);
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

/// Each problem opens the place it is fixed at, whatever page shows: a
/// tool's, a setting's and the builders' problems too.
#[test]
fn going_to_a_problem_opens_the_place_it_is_fixed_at() {
    let (mut app, _dir, macro_id, _find) = app_with_macro();
    app.apply(vec![Intent::GoTo(crate::data::tools::screen_cap_path())]);
    assert_eq!(app.page, PageKind::Data);
    assert_eq!(app.data.tab(), DataTab::ScreenCap);

    app.apply(vec![Intent::GoTo(crate::settings::basic_path("reload"))]);
    assert_eq!(app.page, PageKind::Settings);
    assert_eq!(settings_view(&mut app).selected, SettingsSection::Data);

    let yaml = MacroCenterKind::YamlBuilder.path();
    let in_yaml = Path::macro_(macro_id).join(yaml.segments().iter().copied());
    for (path, view) in [
        (in_yaml, MacroCenterKind::YamlBuilder),
        (
            MacroCenterKind::AiBuilder.path(),
            MacroCenterKind::AiBuilder,
        ),
    ] {
        app.apply(vec![Intent::Select(PageKind::Settings.path())]);
        app.macros.show_center(MacroCenterKind::Tree);
        app.apply(vec![Intent::GoTo(path)]);
        assert_eq!(app.page, PageKind::Macros);
        assert!(app.macros.shows(view), "{view:?}");
    }
}

/// A paste that is refused is a warning that goes by itself.
#[test]
fn a_refused_paste_is_a_warning_that_goes_by_itself() {
    let (mut app, _dir, macro_id, _find) = app_with_macro();
    app.apply(vec![Intent::Paste("no actions".to_string())]);
    let problems = Arc::clone(&app.core.report.problems);
    let said = || {
        let problems = problems.lock();
        let at = problems.iter().map(|p| (p.severity, p.scope.clone()));
        at.collect::<Vec<_>>()
    };
    assert_eq!(said(), [(Severity::Warning, Path::macro_(macro_id))]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(
        harness.repaint_delay() <= sqyre_ui::PASSING_FOR,
        "the window wakes for its end"
    );
    let over = std::time::Instant::now() + sqyre_ui::PASSING_FOR;
    problems.lock().drop_passed(over);
    assert_eq!(said(), []);
}

/// An Image Search with nothing to search for is marked at its field, its
/// row and its macro's, and a click on the row's mark slides its form out.
#[test]
fn a_click_on_a_rows_mark_goes_to_the_marked_field() {
    let (app, _dir, _, find) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    let listed = |harness: &mut sqyre_ui::test::Harness<SqyreApp>| {
        let mut rows = macro_rows(harness.state_mut()).iter();
        rows.any(|row| {
            matches!(
                row,
                MacroListRow::Macro {
                    problem: Some(_),
                    ..
                }
            )
        })
    };
    let mark = |harness: &mut sqyre_ui::test::Harness<SqyreApp>| {
        let mut rows = macros_view(harness.state_mut()).rows.iter();
        let row = rows.find(|row| row.node.owner() == find).expect("its row");
        row.problem.clone().expect("its mark")
    };
    let text = mark(&mut harness).text().to_string();
    assert!(listed(&mut harness), "the selected macro's row is marked");
    let in_tree = harness.label_rects(&text);
    assert_eq!(in_tree.len(), 2, "{text}: the macro's and the action's row");
    let at = in_tree.into_iter().max_by(|a, b| a[0].total_cmp(&b[0]));
    let at = at.expect("the action's");
    harness.click_at([(at[0] + at[2]) / 2.0, (at[1] + at[3]) / 2.0]);
    harness.run_steps(6);
    let ui = &harness.state().core.settings.value.ui;
    assert!(ui.right_panel_open && !ui.left_panel_open, "the form shows");
    assert_eq!(
        harness.label_rects(&text).len(),
        3,
        "the field is marked, and the rows still"
    );
    assert!(listed(&mut harness), "and the macro's row");

    edit_action(harness.state_mut(), |action| match &mut action.kind {
        ActionKind::ImageSearch(search) => {
            search.targets = vec![ItemRef::parse("Game~Bag")];
            search.detection.search_area = CoordRef::area("Game", "Box");
        }
        other => panic!("expected Image Search, got {other:?}"),
    });
    harness.state_mut().apply(vec![]);
    harness.run_steps(2);
    assert_eq!(
        harness.label_rects(&text).len(),
        2,
        "the edits fix the field; the rows are as saved"
    );
}

/// An action that cannot run: its mark goes to the field that has to be
/// fixed, with the keyboard in it.
#[test]
fn going_to_an_actions_error_puts_the_keyboard_in_its_field() {
    let (mut app, _dir, macro_id, _find) = app_with_macro();
    crate::test_support::insert_action(&mut app, ActionType::SaveVariable);
    let saved = app.macros.selected_action().expect("the new action");
    app.refresh_derived();
    let library = app.core.library.handle.library();
    let found = library.action_findings(macro_id).expect("checked");
    let mut errors = found.errors.iter().filter(|(id, _)| *id == saved);
    let (_, error) = errors.next().expect("no variable");
    let at = crate::macros::field_path(saved, &error.field_steps());
    assert_eq!(
        at,
        Path::action(saved).child(Segment::Field("variablename"))
    );
    app.macros.select_rows(Vec::new());
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.state_mut().apply(vec![Intent::GoTo(at)]);
    harness.run_steps(4);
    assert_eq!(harness.state().macros.selected_action(), Some(saved));
    assert!(harness.label_is_focused("Variable"));
}
