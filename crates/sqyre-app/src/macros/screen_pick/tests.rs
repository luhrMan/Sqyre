//! Tests of picks made on the desktop.

use sqyre_domain::{ActionKind, ActionType, CoordRef, ForEachCell};
use sqyre_ports::DesktopRect;
use sqyre_ui::{App, Command, Intent, Path, Segment};

use crate::test_support::{
    app_with_macro, commit_grid, edit_action, fixture_app, form_action, tagged_macro,
};
use crate::view::settings::SettingsSection;
use crate::view::PageKind;
use crate::SqyreApp;

/// A place's picker has the `+` that picks one on the screen after its
/// search, its form has none, and a click on it closes the picker
/// (`lists.md`).
#[test]
fn a_places_picker_adds_one_from_the_screen_at_its_top_right() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(action_id))]);
    harness.run_steps(2);
    let add = "Pick Search area on screen";
    assert!(!harness.has_label(add), "none beside the field");
    harness.click_button_label("Search area");
    harness.run_steps(3);
    harness.audit_shot("picker-add-place");
    let search = harness.text_box_rect("Search Search area");
    let button = harness.label_rect(add).expect("in the picker");
    assert!(button[0] >= search[2], "right of the search");
    let middle = |rect: [f32; 4]| (rect[1] + rect[3]) / 2.0;
    assert!((middle(button) - middle(search)).abs() < 1.0, "on its row");
    harness.click_button_label(add);
    harness.run_steps(3);
    assert!(!harness.has_label(add), "the picker closed");
    assert!(harness.state().macros.picks_on_screen(), "the pick armed");
}

/// A search-area field's pick button arms a screen pick;
/// two clicks write a Temporary search area into the field
/// (`recording-input.md`).
#[test]
fn screen_pick_area_writes_a_temporary_search_area() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(action_id))]);
    harness.run_steps(2);
    harness.click_button_label("Search area");
    harness.run_steps(3);
    harness.click_button_label("Pick Search area on screen");
    harness.run_steps(2);
    assert!(
        harness
            .state()
            .core
            .platform
            .bridges
            .screen_click
            .is_armed(),
        "the pick armed"
    );
    assert!(
        harness.state().core.platform.bridges.chords.is_suspended(),
        "hotkeys suspend while armed"
    );
    {
        let state = harness.state_mut();
        state
            .core
            .platform
            .bridges
            .screen_click
            .left_press_at(10, 20);
        state
            .core
            .platform
            .bridges
            .screen_click
            .left_press_at(110, 70);
    }
    harness.run_steps(2);
    assert!(
        !harness
            .state()
            .core
            .platform
            .bridges
            .screen_click
            .is_armed(),
        "the pick disarmed"
    );
    assert!(
        !harness.state().core.platform.bridges.chords.is_suspended(),
        "hotkeys resumed"
    );
    let state = harness.state();
    match &form_action(state).kind {
        ActionKind::ImageSearch(search) => assert_eq!(
            search.detection.search_area.to_wire(),
            "temporary~Rec001",
            "the picked area went into the field"
        ),
        other => panic!("expected Image Search, got {other:?}"),
    }
    harness
        .state_mut()
        .apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
    harness.run_steps(2);
    let state = harness.state();
    let saved = state
        .core
        .library
        .handle
        .library()
        .macros()
        .by_id(state.macros.selection.loaded.expect("macro"))
        .and_then(|(_, macro_)| macro_.root.find_by_id(action_id).cloned())
        .expect("saved action");
    match &saved.kind {
        ActionKind::ImageSearch(search) => assert_eq!(
            search.detection.search_area.to_wire(),
            "temporary~Rec001",
            "and saved"
        ),
        other => panic!("expected Image Search, got {other:?}"),
    }
}

/// A point field's pick button arms a point pick; the click
/// writes a Temporary point into the field
/// (`recording-input.md`).
#[test]
fn screen_pick_point_writes_a_temporary_point() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    tagged_macro(harness.state_mut(), "Farm", &[]);
    harness.run_steps(2);
    harness.click_label("Add action");
    harness.run_steps(1);
    harness.click_label("Mouse Move");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    harness.click_button_label("Point");
    harness.run_steps(3);
    harness.click_button_label("Pick Point on screen");
    harness.run_steps(2);
    assert!(
        harness
            .state()
            .core
            .platform
            .bridges
            .screen_click
            .is_armed(),
        "the pick armed"
    );
    {
        let state = harness.state_mut();
        state.core.platform.bridges.screen_click.left_press_at(5, 6);
    }
    harness.run_steps(2);
    assert!(
        !harness
            .state()
            .core
            .platform
            .bridges
            .screen_click
            .is_armed(),
        "the pick disarmed"
    );
    let state = harness.state();
    match &form_action(state).kind {
        ActionKind::Move(move_) => assert_eq!(
            move_.point.to_wire(),
            "temporary~Rec001",
            "the picked point went into the field"
        ),
        other => panic!("expected Move, got {other:?}"),
    }
}

/// The harness over a For Each Cell form holding `cells`, its cells pick
/// open.
fn cells_pick(cells: &str) -> (sqyre_ui::test::Harness<SqyreApp>, tempfile::TempDir) {
    let (mut app, dir, _macro_id, _action_id) = app_with_macro();
    commit_grid(&mut app);
    edit_action(&mut app, |action| {
        action.kind = ActionKind::ForEachCell(ForEachCell {
            cells: CoordRef::parse(cells),
            ..ForEachCell::default()
        });
    });
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    // The pin lies over the grid's preview, which the whole area has not.
    if !cells.contains('@') {
        harness.click_label("Cells grid");
        harness.run_steps(2);
    }
    harness.click_button_label("Pick cells on screen");
    harness.run_steps(2);
    (harness, dir)
}

fn form_cells(app: &SqyreApp) -> String {
    match &form_action(app).kind {
        ActionKind::ForEachCell(each) => each.cells.to_wire(),
        other => panic!("expected For Each Cell, got {other:?}"),
    }
}

/// Drags on the desktop pick and unpick a search area's cells, straight
/// into the field, until Esc (`recording-input.md`).
#[test]
fn cells_picked_on_screen_go_into_the_field_until_esc() {
    let (mut harness, _dir) = cells_pick("Game~Grid");
    let bridges = harness.state().core.platform.bridges.clone();
    let mut drag = |from: (i32, i32), to: (i32, i32)| {
        bridges.screen_click.left_press_at(from.0, from.1);
        bridges.screen_click.left_release_at(to.0, to.1);
        harness.run_steps(1);
        form_cells(harness.state())
    };
    assert_eq!(drag((105, 105), (125, 125)), "Game~Grid@1,1-2,2");
    // Past the last cell: the drag stops at the grid's edge.
    assert_eq!(
        drag((165, 145), (900, 900)),
        "Game~Grid@1,1+1,2+2,1+2,2+3,4"
    );
    assert_eq!(drag((105, 105), (105, 105)), "Game~Grid@1,2+2,1+2,2+3,4");
    assert_eq!(drag((50, 50), (125, 125)), "Game~Grid@1,2+2,1+2,2+3,4");
    assert!(bridges.screen_click.is_armed() && bridges.chords.is_suspended());
    assert!(bridges.screen_click.on_escape());
    harness.run_steps(1);
    assert!(!harness.state().macros.picks_on_screen() && !bridges.chords.is_suspended());
    assert_eq!(form_cells(harness.state()), "Game~Grid@1,2+2,1+2,2+3,4");

    let (mut harness, _dir) = cells_pick("Game~Grid@1,1-1,1");
    let click = harness.state().core.platform.bridges.screen_click.clone();
    click.left_press_at(105, 105);
    click.left_release_at(105, 105);
    harness.run_steps(1);
    assert_eq!(form_cells(harness.state()), "Game~Grid", "none is left");
}

/// The outline goes around the block under the drag, else the whole
/// area, and the picked cells are filled, a run of them as one block (`desktop-marks.md`).
#[test]
fn a_cells_pick_outlines_the_block_and_fills_the_picked() {
    // Cell 9,9 is not in the 3×4 grid.
    let (harness, _dir) = cells_pick("Game~Grid@1,2+1,3+3,4+9,9");
    let app = harness.state();
    let click = &app.core.platform.bridges.screen_click;
    let picked = vec![
        DesktopRect::from_corners(120, 100, 160, 120),
        DesktopRect::from_corners(160, 140, 180, 160),
    ];
    let whole = DesktopRect::from_corners(100, 100, 180, 160);
    assert_eq!(app.cell_pick_marks(), Some((whole, picked.clone())));
    click.left_press_at(125, 105);
    click.pointer_at(145, 105);
    let block = DesktopRect::from_corners(120, 100, 160, 120);
    assert_eq!(app.cell_pick_marks(), Some((block, picked)));
    assert!(click.on_escape());
    assert_eq!(app.cell_pick_marks(), None);
}

/// A color sample that fails is reported on the form that
/// asked (recording-input.md): the pick finishes, hotkeys
/// resume, the field keeps its value, and the error lands at
/// the asking field's path (at a spot no capture can read).
#[test]
fn a_failed_color_sample_is_reported_on_its_form() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    let find = sqyre_domain::FindPixel::default();
    let before = find.target_color.clone();
    edit_action(&mut app, |action| {
        action.kind = ActionKind::FindPixel(Box::new(find));
    });
    let path = Path::root()
        .child(Segment::Named("page"))
        .child(Segment::Named("form"))
        .child(Segment::Field("targetcolor"))
        .child(Segment::Field("pick-screen"));
    app.macros.pick_on_screen(&app.core, None, &path);
    assert!(
        app.core.platform.bridges.screen_click.is_armed(),
        "the color pick armed"
    );
    app.core
        .platform
        .bridges
        .screen_click
        .left_press_at(2_000_000, 2_000_000);
    app.poll_screen_pick();
    assert!(!app.macros.picks_on_screen(), "the pick finished");
    assert!(
        !app.core.platform.bridges.chords.is_suspended(),
        "hotkeys resumed after the failure"
    );
    {
        let problems = app.core.report.problems.lock();
        let reported = problems
            .iter()
            .find(|problem| problem.message.contains("Could not sample the color"))
            .expect("the failed sample is reported");
        assert_eq!(reported.scope, path, "reported on the asking form's field");
    }
    match &form_action(&app).kind {
        ActionKind::FindPixel(find) => {
            assert_eq!(find.target_color, before, "the field kept its color")
        }
        other => panic!("expected Find Pixel, got {other:?}"),
    }
}

/// A pick whose form's panel closed in the meantime changes nothing, and
/// leaves no edits in the form that waits there.
#[test]
fn a_pick_for_a_form_in_a_closed_panel_changes_nothing() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let select = Intent::Select(Path::action(action_id));
    harness.state_mut().apply(vec![select]);
    harness.run_steps(2);
    harness.click_button_label("Search area");
    harness.run_steps(3);
    harness.click_button_label("Pick Search area on screen");
    harness.run_steps(2);
    assert!(harness.state().macros.picks_on_screen(), "the pick armed");
    crate::test_support::hide_right(&mut harness);
    let before = form_action(harness.state()).clone();
    let clicks = &harness.state().core.platform.bridges.screen_click;
    clicks.left_press_at(10, 20);
    clicks.left_press_at(110, 70);
    harness.run_steps(2);
    let app = harness.state();
    assert!(!app.macros.picks_on_screen(), "the pick finished");
    assert_eq!(*form_action(app), before);
    assert!(!app.any_unsaved() && app.unsaved_prompt().is_none());
}

/// Capture polling keeps running on every page (shell.md): a
/// screen pick armed on Macros finishes while Settings shows —
/// the pick finishes, hotkeys resume, and with its form gone it
/// changes nothing.
#[test]
fn capture_polling_keeps_running_on_another_page() {
    let (app, _dir, macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(action_id))]);
    harness.run_steps(2);
    harness.click_button_label("Search area");
    harness.run_steps(3);
    harness.click_button_label("Pick Search area on screen");
    harness.run_steps(2);
    assert!(
        harness
            .state()
            .core
            .platform
            .bridges
            .screen_click
            .is_armed(),
        "the pick armed on the Macros page"
    );
    // The window is hidden while the capture is armed, so the
    // tab cannot be clicked; show the other page as it would.
    let state = harness.state_mut();
    let section = SettingsSection::ActionDefaults.path();
    let row = section.child(Segment::Named(ActionType::ImageSearch.label()));
    for path in [section, row] {
        assert!(state.settings.select(&state.core.platform, &path));
    }
    state.show_page(PageKind::Settings);
    harness.run_steps(2);
    assert_eq!(harness.state().page, PageKind::Settings);
    let saved_kind = |state: &SqyreApp| {
        let library = state.core.library.handle.library();
        let (_, macro_) = library.macros().by_id(macro_id).expect("Farm");
        let action = macro_.root.find_by_id(action_id).expect("the action");
        action.kind.clone()
    };
    {
        let state = harness.state_mut();
        state
            .core
            .platform
            .bridges
            .screen_click
            .left_press_at(10, 20);
        state
            .core
            .platform
            .bridges
            .screen_click
            .left_press_at(110, 70);
    }
    harness.run_steps(2);
    let state = harness.state();
    assert!(
        !state.core.platform.bridges.screen_click.is_armed(),
        "the pick finished while Settings showed"
    );
    assert!(
        !state.core.platform.bridges.chords.is_suspended(),
        "hotkeys resumed"
    );
    let default = state.settings.open_default().expect("the default's form");
    for kind in [saved_kind(state), default.kind.clone()] {
        match kind {
            ActionKind::ImageSearch(search) => assert_ne!(
                search.detection.search_area.to_wire(),
                "temporary~Rec001",
                "the pick's form is gone, and no other takes it"
            ),
            other => panic!("expected Image Search, got {other:?}"),
        }
    }
}
