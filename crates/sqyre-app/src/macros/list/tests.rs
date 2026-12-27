//! Tests of the macro list: its rows and groups, and new and duplicated macros.

use std::path::PathBuf;
use std::sync::Arc;

use sqyre_domain::{
    kind, ActionKind, ActionType, EntityName, MacroMeta, NameKey, ProgramMeta, TagName,
};
use sqyre_persist::{DataDir, ListSort, Op, Retained};
use sqyre_ui::{App, Command, Intent, Path, Segment};

use crate::test_support::{
    app_with_macro, commit_bound_program, edit_action, first_macro, fixture_app, form_action,
    insert_action, macro_named, macro_names, macro_rows, macros_view, saved_settings, tagged_macro,
    ONE_PIXEL_PNG,
};
use crate::view::macros::{broken_path, variable_path, MacroCenterKind, MacroListRow, TreePopup};
use crate::{env, view, SqyreApp};

#[test]
fn sort_toggle_persists_the_choice() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Sorted macros A to Z");
    harness.run_steps(2);
    let state = harness.state();
    let loaded = saved_settings(state);
    assert_eq!(loaded.ui.macro_sort, Retained::Known(ListSort::Descending));
}

/// Every macro is marked with its unknown variables whichever is selected,
/// and stays so when another is or the warnings are dismissed; a save
/// changes the marks, an edit not yet saved does not (`lists.md`).
#[test]
fn every_macro_is_marked_with_its_unknown_variables_whichever_is_selected() {
    let (mut app, _dir) = fixture_app();
    for name in ["Farm", "Barn"] {
        tagged_macro(&mut app, name, &[]);
        let id = macro_named(&app, name);
        app.macros.select_macro(&app.core, id);
        insert_action(&mut app, ActionType::Type);
        app.refresh_derived();
    }
    let text = |app: &mut SqyreApp, text: &str| {
        app.sync_forms();
        edit_action(app, |action| match &mut action.kind {
            ActionKind::Type(typed) => typed.text = text.to_string(),
            other => panic!("expected Type, got {other:?}"),
        });
        app.apply(vec![]);
        app.frame();
    };
    let save = |app: &mut SqyreApp| {
        let id = form_action(app).id;
        app.apply(vec![Intent::Run(Path::action(id), Command::Save)]);
        app.frame();
    };
    let marks = |app: &mut SqyreApp| -> Vec<(String, String)> {
        let rows = macro_rows(app).iter();
        rows.filter_map(|row| match row {
            MacroListRow::Macro {
                name,
                problem: Some(mark),
                ..
            } => Some((name.clone(), mark.text().to_string())),
            _ => None,
        })
        .collect()
    };
    let barn = (
        "Barn".to_string(),
        "Warning: unknown variable \"gone\"".to_string(),
    );

    text(&mut app, "{gone}");
    assert_eq!(marks(&mut app), [], "not saved yet");
    save(&mut app);
    assert_eq!(marks(&mut app), std::slice::from_ref(&barn));

    let farm = macro_named(&app, "Farm");
    app.macros.select_macro(&app.core, farm);
    app.apply(vec![]);
    app.frame();
    assert_eq!(
        marks(&mut app),
        std::slice::from_ref(&barn),
        "Farm is selected"
    );
    assert!(
        app.core.report.problems.lock().is_empty(),
        "the status line has only the open macro's"
    );

    let id = macro_named(&app, "Barn");
    app.macros.select_macro(&app.core, id);
    app.apply(vec![]);
    app.core.report.problems.lock().dismiss_warnings();
    app.frame();
    assert_eq!(marks(&mut app), [barn]);
    let tree = macros_view(&mut app).rows;
    assert!(tree.iter().all(|row| row.problem.is_some()), "as the list");

    let typed = tree[1].node;
    app.macros.select_rows(vec![typed]);
    text(&mut app, "plain");
    save(&mut app);
    assert_eq!(marks(&mut app), []);
}

/// Empty the search, as its clear button does.
fn clear_search(app: &mut SqyreApp) {
    app.macros.list.query.clear();
    app.macros.rebuild_list(&app.core.library);
}

/// The macro list's search row filters (subsequence) and its
/// sort reverses the rows; the selection stays the same macro.
#[test]
fn macro_list_search_filters_and_sort_reverses() {
    let (mut app, _dir, macro_id, _action_id) = app_with_macro();
    let scope = Path::root();
    let barn =
        Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Barn"), MacroMeta::default());
    assert!(app.core.commit(vec![barn], &scope));
    app.refresh_derived();
    app.macros.selection.loaded = Some(macro_id);

    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    // Farm's list label carries its unrunnable marker, so rows
    // are found by containment.
    let barn_first = harness.rects_containing("Barn");
    let farm_first = harness.rects_containing("Farm");
    assert_eq!(barn_first.len(), 1, "Barn row renders");
    assert_eq!(farm_first.len(), 1, "Farm row renders");
    assert!(barn_first[0][1] < farm_first[0][1], "A-Z: Barn above Farm");

    harness.type_into_label("Search macros", "far");
    harness.run_steps(2);
    assert_eq!(harness.rects_containing("Farm").len(), 1);
    assert!(
        harness.rects_containing("Barn").is_empty(),
        "the filter hides Barn"
    );

    clear_search(harness.state_mut());
    harness.run_steps(1);
    harness.click_label("Sorted macros A to Z");
    harness.run_steps(2);
    let state = harness.state();
    assert_eq!(
        state.macros.selection.loaded,
        Some(macro_id),
        "reversing keeps the selection on the same macro"
    );
    let barn_after = harness.rects_containing("Barn");
    let farm_after = harness.rects_containing("Farm");
    assert_eq!(barn_after.len(), 1);
    assert_eq!(farm_after.len(), 1);
    assert!(
        farm_after[0][1] < barn_after[0][1],
        "Z-A: Farm above Barn (farm {farm_after:?}, barn {barn_after:?})"
    );
}

/// A list row whose name does not fit is cut short in its
/// panel, keeps its whole name as its accessible name, and
/// hovering it shows the whole name (surfaces.md).
#[test]
fn a_long_list_row_is_cut_short_and_hover_shows_it_whole() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [900.0, 700.0]);
    harness.run_steps(2);
    let long = "A very long macro name that does not fit the list panel";
    {
        let state = harness.state_mut();
        tagged_macro(state, long, &[]);
    }
    harness.run_steps(2);
    let before = harness.label_rects(long).len();
    assert_eq!(before, 1, "the row alone bears the whole name");
    harness.hover_label(long);
    harness.run();
    assert!(
        harness.label_rects(long).len() > before,
        "hovering the cut row shows its whole name in a tooltip"
    );
}

/// The left panel's view-switch tabs are its pinned foot
/// (`layout.md`): with a list far taller than the panel,
/// the tabs still stand at the panel's bottom.
#[test]
fn panel_foot_tabs_stay_visible_with_a_long_list() {
    let (mut app, _dir) = fixture_app();
    for index in 0..40 {
        tagged_macro(&mut app, &format!("Macro{index}"), &[]);
    }
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let tab = harness
        .label_rect("Macro tree")
        .expect("the foot tab renders");
    let window_bottom = 800.0;
    assert!(
        tab[3] > window_bottom - 80.0,
        "foot tab sits at the panel bottom: {tab:?}"
    );
    assert!(tab[1] < tab[3], "foot tab has height: {tab:?}");
}

/// The macro list groups by tag path, nested, with counts; a
/// header click collapses its subtree for the session.
#[test]
fn macro_list_groups_by_tag_path_and_collapses() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Barley", &["Farm"]);
    tagged_macro(&mut app, "Wheat", &["Farm/Wheat"]);
    tagged_macro(&mut app, "Solo", &[]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let farm = harness.rects_containing("Farm (2)");
    let barley = harness.rects_containing("Barley");
    let wheat_header = harness.rects_containing("Wheat (1)");
    let wheat = harness.rects_containing("Wheat");
    let untagged = harness.rects_containing("Untagged (");
    let solo = harness.rects_containing("Solo");
    assert_eq!(farm.len(), 1, "Farm header renders once");
    assert_eq!(barley.len(), 1, "Barley renders");
    assert_eq!(wheat_header.len(), 1, "Wheat subgroup header renders");
    assert_eq!(untagged.len(), 1, "Untagged header renders");
    assert_eq!(solo.len(), 1, "Solo renders");
    assert!(farm[0][1] < barley[0][1], "header above its rows");
    assert!(
        barley[0][1] < wheat[0][1],
        "direct row above the subgroup's row"
    );
    assert!(
        wheat_header[0][0] > farm[0][0],
        "the subgroup header indents past its group"
    );
    assert!(
        wheat[0][0] > barley[0][0],
        "the subgroup's rows indent past the group's direct rows"
    );
    assert!(untagged[0][1] < solo[0][1], "Untagged above its rows");
    assert!(solo[0][1] > wheat[0][1], "Untagged group is trailing");
    harness.click_label("Farm (2)");
    harness.run_steps(2);
    assert!(
        harness.rects_containing("Wheat").is_empty(),
        "collapsed group hides its rows"
    );
    assert!(
        harness.rects_containing("Barley").is_empty(),
        "collapse covers direct rows too"
    );
    assert_eq!(
        harness.rects_containing("Solo").len(),
        1,
        "other groups stay"
    );
}

/// List keys (lists.md): with a row focused, ↑/↓ move the
/// selection over the selectable rows in the order shown,
/// wrapping at both ends and skipping group headers; Enter
/// opens the focused row.
#[test]
fn list_arrows_wrap_and_enter_opens_the_focused_row() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Barley", &["Farm"]);
    tagged_macro(&mut app, "Wheat", &["Farm/Wheat"]);
    tagged_macro(&mut app, "Solo", &[]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let selected_name = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
        let state = harness.state();
        state
            .macros
            .selection
            .loaded
            .and_then(|id| state.core.library.handle.library().macros().by_id(id))
            .map(|(name, _)| name.as_str().to_string())
    };
    harness.click_label("Barley");
    harness.run_steps(2);
    assert_eq!(selected_name(&harness).as_deref(), Some("Barley"));
    // Enter opens the focused row, not the selected one:
    // select Wheat, focus Barley, press Enter.
    harness.click_label("Wheat");
    harness.run_steps(2);
    assert_eq!(selected_name(&harness).as_deref(), Some("Wheat"));
    harness.focus_label("Barley");
    harness.run_steps(1);
    assert!(
        harness.label_is_focused("Barley"),
        "the row holds the keyboard"
    );
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    assert_eq!(
        selected_name(&harness).as_deref(),
        Some("Barley"),
        "Enter opened the focused row"
    );
    let arrow = |harness: &mut sqyre_ui::test::Harness<SqyreApp>, key: sqyre_ui::test::TestKey| {
        harness.press_test_key(key);
        harness.run_steps(2);
    };
    arrow(&mut harness, sqyre_ui::test::TestKey::ArrowDown);
    assert_eq!(
        selected_name(&harness).as_deref(),
        Some("Wheat"),
        "down skips the subgroup header"
    );
    arrow(&mut harness, sqyre_ui::test::TestKey::ArrowDown);
    assert_eq!(
        selected_name(&harness).as_deref(),
        Some("Solo"),
        "down skips the Untagged header"
    );
    arrow(&mut harness, sqyre_ui::test::TestKey::ArrowDown);
    assert_eq!(
        selected_name(&harness).as_deref(),
        Some("Barley"),
        "down wraps to the first row"
    );
    arrow(&mut harness, sqyre_ui::test::TestKey::ArrowUp);
    assert_eq!(
        selected_name(&harness).as_deref(),
        Some("Solo"),
        "up wraps to the last row"
    );
}

/// A selection made from outside the list scrolls it into
/// view once (lists.md): selecting the last of forty macros
/// by command brings its row into the painted window.
#[test]
fn an_outside_selection_scrolls_into_view() {
    let (mut app, _dir) = fixture_app();
    for index in 0..40 {
        tagged_macro(&mut app, &format!("M{index:02}"), &[]);
    }
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(
        harness.rects_containing("M39").is_empty(),
        "the last row starts below the fold"
    );
    let last_id = macro_named(harness.state(), "M39");
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::macro_(last_id))]);
    harness.run_steps(3);
    let rects = harness.rects_containing("M39");
    assert_eq!(rects.len(), 1, "the selected row painted");
    assert!(
        rects[0][1] >= 0.0 && rects[0][1] < 800.0,
        "and stands in the window: {rects:?}"
    );
    assert_eq!(
        harness.state().macros.selection.loaded,
        Some(last_id),
        "the outside selection stands"
    );
}

/// A finger or the mouse drawn along the macro list scrolls it and
/// selects nothing (lists.md); a tap selects.
#[test]
fn a_drag_scrolls_the_macro_list() {
    for finger in [true, false] {
        let (mut app, _dir) = fixture_app();
        for index in 0..40 {
            tagged_macro(&mut app, &format!("M{index:02}"), &[]);
        }
        // One is selected, and the list does not go back to it.
        let first = macro_named(&app, "M00");
        app.macros.select_macro(&app.core, first);
        let mut harness = sqyre_ui::test::Harness::on_phone(app);
        let selected = harness.state().macros.selection.loaded;
        let top = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
            harness.rects_containing("M15").first().expect("M15")[1]
        };
        let before = top(&harness);
        harness.drag(finger, [200.0, 700.0], [200.0, 400.0]);
        let moved = before - top(&harness);
        assert!((270.0..=300.0).contains(&moved), "by {moved}");
        assert_eq!(harness.state().macros.selection.loaded, selected);

        let y = top(&harness) + 5.0;
        harness.finger_down([100.0, y], 1);
        harness.finger_lifts([100.0, y]);
        let tapped = macro_named(harness.state(), "M15");
        assert_eq!(harness.state().macros.selection.loaded, Some(tapped));
    }
}

/// The grouped macro list's search row carries the
/// expand/collapse-all toggle (lists.md): absent with no
/// groups, reading Collapse all while every group is open and
/// Expand all once any is closed, flipping every group a click.
#[test]
fn search_row_expand_and_collapse_all_toggle_every_group() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(
        !harness.has_label("Expand all") && !harness.has_label("Collapse all"),
        "no groups, no toggle"
    );
    tagged_macro(harness.state_mut(), "Barley", &["Farm"]);
    tagged_macro(harness.state_mut(), "Wheat", &["Farm/Wheat"]);
    harness.run_steps(2);
    assert!(
        harness.has_label("Collapse all"),
        "every group open: the toggle collapses all"
    );
    harness.click_label("Collapse all");
    harness.run_steps(2);
    assert!(
        harness.rects_containing("Wheat").is_empty(),
        "every group collapsed"
    );
    assert!(
        harness.has_label("Expand all"),
        "a group is closed: the toggle expands all"
    );
    harness.click_label("Expand all");
    harness.run_steps(2);
    assert!(
        !harness.rects_containing("Wheat").is_empty(),
        "every group expanded again"
    );
    assert!(harness.has_label("Collapse all"));
}

/// A filter opens the groups that hold a match and hides groups
/// left with nothing (lists.md); a group-title match shows every
/// row of the group. Clearing the filter puts the collapse back.
#[test]
fn filter_opens_collapsed_groups_and_hides_empty_ones() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Barley", &["Farm"]);
    tagged_macro(&mut app, "Wheat", &["Farm/Wheat"]);
    tagged_macro(&mut app, "Solo", &[]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Farm (2)");
    harness.run_steps(2);
    let row = |h: &sqyre_ui::test::Harness<SqyreApp>, name: &str| {
        h.state()
            .macros
            .list
            .open
            .rows
            .iter()
            .any(|r| matches!(r, MacroListRow::Macro { name: n, .. } if n == name))
    };
    assert!(
        harness.rects_containing("Wheat").is_empty(),
        "collapsed group hides its rows"
    );

    harness.type_into_label("Search macros", "wheat");
    harness.run_steps(2);
    assert!(
        row(&harness, "Wheat"),
        "the filter opens the group holding the match"
    );
    assert!(!row(&harness, "Barley"), "non-matching rows stay out");
    assert!(!row(&harness, "Solo"), "Solo is filtered out");

    clear_search(harness.state_mut());
    harness.type_into_label("Search macros", "farm");
    harness.run_steps(2);
    assert!(
        row(&harness, "Barley"),
        "a group-title match shows its direct rows"
    );
    assert!(row(&harness, "Wheat"), "and its subgroup rows");

    clear_search(harness.state_mut());
    harness.type_into_label("Search macros", "solo");
    harness.run_steps(2);
    assert!(
        harness.rects_containing("Farm (2)").is_empty(),
        "a group left with nothing hides"
    );
    assert!(row(&harness, "Solo"), "the matching row stays");

    clear_search(harness.state_mut());
    harness.run_steps(1);
    assert!(
        harness.rects_containing("Wheat").is_empty(),
        "clearing the filter puts the collapse back"
    );
}

/// Group open/closed state is session-only (lists.md): a fresh
/// app over the same data dir shows the group expanded again.
#[test]
fn collapsed_groups_are_not_saved() {
    let (mut app, dir) = fixture_app();
    tagged_macro(&mut app, "Barley", &["Farm"]);
    tagged_macro(&mut app, "Wheat", &["Farm/Wheat"]);
    {
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Farm (2)");
        harness.run_steps(2);
        assert!(
            harness.rects_containing("Wheat").is_empty(),
            "collapsed for the session"
        );
    }
    let data = DataDir::at(dir.path().join("data"));
    let app = SqyreApp::load_headless(&data).expect("app reloads");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(
        !harness.rects_containing("Wheat").is_empty(),
        "the reopened app starts with the group expanded"
    );
}

#[test]
fn audit_scene_grouped_macro_list_screenshot() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Barley", &["Farm"]);
    tagged_macro(&mut app, "Wheat", &["Farm/Wheat"]);
    tagged_macro(&mut app, "Solo", &[]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run();
    assert!(harness.has_label_contains("Farm (2)"));
    assert!(harness.has_label_contains("Untagged"));
    if env::audit_requested() {
        let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
        std::fs::create_dir_all(&kept).expect("audit dir");
        harness
            .screenshot(&kept.join("macros-grouped-list.png"))
            .expect("grouped list renders to a screenshot");
    }
}

/// A macro that does not load sits in Untagged, opens its load
/// error, and its only command is Delete — through the confirm.
#[test]
fn a_broken_macro_lists_untagged_and_deletes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    data.create().expect("data dir");
    std::fs::write(
        data.db_file(),
        "macros:\n  Good:\n    root:\n      type: loop\n      name: root\n  Bad:\n    root: { type: not_a_real_action }\nprograms: {}\n",
    )
    .expect("db");
    let app = SqyreApp::load_headless(&data).expect("app loads");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    assert!(harness.has_label_contains("Bad"), "broken row renders");
    assert!(
        harness.has_label_contains("Untagged"),
        "in the Untagged group"
    );
    harness.click_label("Bad");
    harness.run_steps(2);
    let state = harness.state();
    assert!(
        state.macros.selection.broken.is_some(),
        "selecting the row selects the broken macro"
    );
    // Selecting it opens its YAML in the YAML Builder (shell.md);
    // back in the tree view its load error and Delete show.
    assert_eq!(state.macros.center, MacroCenterKind::YamlBuilder);
    harness.click_label("Macro tree");
    harness.run_steps(2);
    assert!(
        harness.has_label_contains("does not load"),
        "its load error shows"
    );
    harness.click_label("Delete");
    // The click lands a frame later and the modal sizes
    // invisibly on its first (egui 0.38): three frames to paint.
    harness.run_steps(3);
    assert!(
        harness.state().pending_delete.is_some(),
        "delete asks first"
    );
    assert!(harness.has_label_contains("Delete macro Bad?"));
    // The prompt's Delete and the centre's Delete share a name;
    // confirm by intent here (the prompt button itself is covered
    // by the renderer's confirm fixture and the loaded-macro flow).
    harness
        .state_mut()
        .apply(vec![Intent::Confirm(broken_path())]);
    harness.run_steps(2);
    let state = harness.state();
    assert!(
        state
            .core
            .library
            .handle
            .library()
            .broken_macros()
            .is_empty(),
        "confirmed delete committed"
    );
    let saved = std::fs::read_to_string(data.db_file()).unwrap();
    assert!(!saved.contains("not_a_real_action"), "{saved}");
}

#[test]
fn a_group_shows_its_tags_first_spelling() {
    let (mut app, _dir) = fixture_app();
    for (name, tag) in [("Barley", "farm"), ("Oats", "FARM"), ("Rye", "Farm")] {
        tagged_macro(&mut app, name, &[tag]);
    }
    let groups: Vec<_> = app
        .macros
        .list
        .open
        .rows
        .iter()
        .filter_map(|row| match row {
            MacroListRow::Group { label, count, .. } => Some((label.as_str(), *count)),
            _ => None,
        })
        .collect();
    assert_eq!(groups, [("FARM", 3)]);
}

#[test]
fn macro_list_group_headers_carry_their_programs_icon() {
    let (mut app, dir) = fixture_app();
    let program = Op::create::<ProgramMeta>(
        EntityName::<kind::Program>::new("Game"),
        ProgramMeta {
            process_path: "/games/farm".to_string(),
            window_title: "Farm Game".to_string(),
            tags: vec![TagName::new("Farm")],
        },
    );
    assert!(app.core.commit(vec![program], &Path::root()));
    let icons = dir.path().join("data/images/process");
    std::fs::create_dir_all(&icons).expect("icons folder");
    std::fs::write(icons.join("Game.png"), b"icon-bytes").expect("saved icon");
    let bake = Op::create::<MacroMeta>(
        EntityName::<kind::Macro>::new("Bake"),
        MacroMeta {
            tags: vec![
                TagName::new("Game"),
                TagName::new("Game/raid"),
                TagName::new("Farm"),
            ],
            ..MacroMeta::default()
        },
    );
    assert!(app.core.commit(vec![bake], &Path::root()));
    app.refresh_derived();
    let group_icons = |label: &str| {
        app.macros.list.open.rows.iter().find_map(|row| match row {
            MacroListRow::Group {
                label: group,
                icons,
                ..
            } if group == label => Some(icons.clone()),
            _ => None,
        })
    };
    let icon: Vec<Arc<[u8]>> = vec![Arc::from(&b"icon-bytes"[..])];
    assert_eq!(
        group_icons("Game"),
        Some(icon.clone()),
        "the group named for the program leads with its icon"
    );
    assert_eq!(
        group_icons("Farm"),
        Some(icon),
        "the group named by the program's tag leads with its icon too"
    );
    assert_eq!(
        group_icons("raid"),
        Some(Vec::new()),
        "a subgroup below the program's path carries none"
    );
}

/// Reversing a grouped list reverses its groups too; the
/// trailing group stays at the end and the selection stays
/// selected (lists.md).
#[test]
fn grouped_reversal_keeps_the_trailing_group_and_the_selection() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Barley", &["Farm"]);
    tagged_macro(&mut app, "Wheat", &["Farm/Wheat"]);
    tagged_macro(&mut app, "Plum", &["Orchard"]);
    tagged_macro(&mut app, "Solo", &[]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let farm_before = harness.rects_containing("Farm (2)");
    let orchard_before = harness.rects_containing("Orchard (1)");
    assert_eq!(farm_before.len(), 1, "Farm header renders");
    assert_eq!(orchard_before.len(), 1, "Orchard header renders");
    assert!(
        farm_before[0][1] < orchard_before[0][1],
        "A-Z: Farm's group above Orchard's"
    );
    harness.click_label("Solo");
    harness.run_steps(2);
    let selected = harness.state().macros.selection.loaded;
    assert!(selected.is_some(), "Solo is selected");
    harness.click_label("Sorted macros A to Z");
    harness.run_steps(2);
    assert_eq!(
        harness.state().macros.selection.loaded,
        selected,
        "reversing keeps the selection"
    );
    let farm = harness.rects_containing("Farm (2)");
    let orchard = harness.rects_containing("Orchard (1)");
    let untagged = harness.rects_containing("Untagged (");
    assert_eq!(farm.len(), 1, "Farm header renders");
    assert_eq!(orchard.len(), 1, "Orchard header renders");
    assert_eq!(untagged.len(), 1, "Untagged header renders");
    assert!(
        orchard[0][1] < farm[0][1],
        "Z-A: Orchard's group now sits above Farm's ({orchard:?} vs {farm:?})"
    );
    assert!(
        untagged[0][1] > farm[0][1],
        "Untagged stays trailing ({untagged:?} vs {farm:?})"
    );
}

/// Every way a macro becomes selected shows all of it at once: its
/// name, its tree and its variables, with nothing left of the macro
/// selected before it.
#[test]
fn every_way_to_select_a_macro_shows_it_at_once() {
    /// Macro "Ash" with a variable and an action, both selected, and
    /// macro "Bad", which does not load.
    fn ash_selected() -> (SqyreApp, tempfile::TempDir) {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = DataDir::at(dir.path().join("data"));
        data.create().expect("data dir");
        std::fs::write(
            data.db_file(),
            "macros:\n  Bad:\n    root: { type: not_a_real_action }\nprograms: {}\n",
        )
        .expect("db");
        let mut app = SqyreApp::load_headless(&data).expect("app loads");
        tagged_macro(&mut app, "Ash", &[]);
        let id = first_macro(&app);
        let target = app
            .core
            .library
            .handle
            .library()
            .target::<kind::Macro>(id)
            .expect("Ash");
        let created = Op::create::<sqyre_domain::VariableDecl>(
            sqyre_persist::InMacro {
                macro_: target,
                name: EntityName::<kind::Variable>::new("count"),
            },
            sqyre_domain::VariableDecl::default(),
        );
        assert!(app.core.commit(vec![created], &Path::root()));
        app.refresh_derived();
        app.apply(vec![Intent::Select(Path::macro_(id))]);
        insert_action(&mut app, sqyre_domain::ActionType::Wait);
        let variable = app.macros.variables.view().0.declared[0].id;
        app.apply(vec![Intent::Select(variable_path(variable))]);
        (app, dir)
    }
    fn shows(app: &mut SqyreApp, way: &str, name: &str) {
        let library = app.core.library.handle.library();
        let id = library.macros().id(&NameKey::of(name)).expect("the macro");
        assert_eq!(app.macros.selection.loaded, Some(id), "{way}: selected");
        assert_eq!(app.macros.selection.broken, None, "{way}: no broken macro");
        assert_eq!(app.macros.list.open.name.text, name, "{way}: its name");
        let (_, macro_) = library.macros().by_id(id).expect("the macro");
        let nodes = |rows: &[sqyre_ui::TreeRow]| rows.iter().map(|r| r.node).collect::<Vec<_>>();
        let tree = nodes(&view::summary::build_tree_rows(&macro_.root));
        let macro_ = macro_.clone();
        assert_eq!(nodes(macros_view(app).rows), tree, "{way}: its tree");
        let (variables, _) = app.macros.variables.view();
        assert_eq!(
            variables.declared.iter().map(|r| r.id).collect::<Vec<_>>(),
            macro_
                .variable_decls
                .entries()
                .map(|(id, _, _)| id)
                .collect::<Vec<_>>(),
            "{way}: its variables"
        );
        assert_eq!(variables.selected, None, "{way}: no variable");
        assert_eq!(app.macros.selected_action(), None, "{way}: no action");
        assert!(
            app.macros.edited_action().is_none(),
            "{way}: no action draft"
        );
        assert_eq!(app.macros.popup, None, "{way}: no popup");
    }
    let document = |name: &str| {
        sqyre_serialize::encode_macro_document(
            &EntityName::<kind::Macro>::new(name),
            &sqyre_domain::Macro::with_meta(MacroMeta::default()),
        )
        .expect("encode")
    };

    let (mut app, _dir) = ash_selected();
    tagged_macro(&mut app, "Farm", &[]);
    let farm = app
        .core
        .library
        .handle
        .library()
        .macros()
        .id(&NameKey::of("Farm"))
        .expect("Farm");
    app.macros.popup = Some(TreePopup::Delays);
    app.apply(vec![Intent::Select(Path::macro_(farm))]);
    shows(&mut app, "the list", "Farm");

    let (mut app, _dir) = ash_selected();
    app.macros.popup = Some(TreePopup::Delays);
    app.apply(vec![Intent::Run(Path::root(), Command::New)]);
    shows(&mut app, "New", "New Macro");

    let (mut app, _dir) = ash_selected();
    let bad = app
        .macros
        .list
        .open
        .rows
        .iter()
        .position(|row| matches!(row, MacroListRow::Broken { .. }))
        .expect("Bad's row");
    app.apply(vec![Intent::Select(
        Path::root().child(Segment::Index(bad)),
    )]);
    assert!(app.macros.selection.broken.is_some());
    app.apply(vec![Intent::Run(Path::root(), Command::New)]);
    shows(&mut app, "New over a broken macro", "New Macro");

    let (mut app, _dir) = ash_selected();
    let ash = app.macros.selection.loaded.expect("Ash");
    app.macros.popup = Some(TreePopup::Delays);
    app.apply(vec![Intent::Run(Path::macro_(ash), Command::Duplicate)]);
    let copy = macro_names(&app)
        .into_iter()
        .find(|name| name != "Ash")
        .expect("the copy");
    shows(&mut app, "Duplicate", &copy);

    let (mut app, _dir) = ash_selected();
    app.macros.popup = Some(TreePopup::Delays);
    *macros_view(&mut app).ai.import = document("Imported");
    app.apply(vec![Intent::Edited(
        Path::root().child(Segment::Field("ai-import")),
    )]);
    shows(&mut app, "AI import", "Imported");

    let (mut app, _dir) = ash_selected();
    app.apply(vec![Intent::Select(
        Path::root().child(Segment::Index(bad)),
    )]);
    app.sync_forms();
    *macros_view(&mut app).yaml.text = document("Bad");
    app.save_yaml(false);
    app.sync_forms();
    shows(&mut app, "YAML save", "Bad");
}

/// A new macro is not mistaken for the settings of the one before it,
/// changed elsewhere.
#[test]
fn a_new_macro_over_open_settings_warns_of_nothing() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &["night"]);
    app.sync_forms();
    app.apply(vec![Intent::Run(Path::root(), Command::New)]);
    assert_eq!(app.core.report.problems.lock().iter().count(), 0);
}

#[test]
fn a_compact_header_shows_its_icon_and_count_and_keeps_its_name() {
    let (mut app, dir) = fixture_app();
    let _game = commit_bound_program(&mut app, "Game", "/games/game", "");
    tagged_macro(&mut app, "Bake", &["Game"]);
    tagged_macro(&mut app, "Plow", &["Longish"]);
    let icons = dir.path().join("data/images/process");
    std::fs::create_dir_all(&icons).expect("icons folder");
    std::fs::write(icons.join("Game.png"), ONE_PIXEL_PNG).expect("saved icon");
    app.refresh_derived();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    let mut width = |compact: bool, label: &str| {
        harness
            .state_mut()
            .core
            .settings
            .value
            .ui
            .compact_program_headers = compact;
        harness.run_steps(2);
        let [left, _, right, _] = harness.label_rect(label).expect(label);
        right - left
    };
    assert!(width(true, "Game (1)") < width(false, "Game (1)"));
    assert_eq!(width(true, "Longish (1)"), width(false, "Longish (1)"));
}
