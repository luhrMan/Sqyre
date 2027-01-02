//! Tests of the macro list: its rows and groups, and new and duplicated macros.

use std::sync::Arc;

use sqyre_domain::{
    kind, ActionKind, ActionType, EntityName, ListSort, MacroMeta, NameKey, ProgramMeta, TagName,
};
use sqyre_persist::{DataDir, Op, Retained};
use sqyre_ui::{glyph, ActionIconSpec, App, Command, Intent, Path, Segment, Submenu};

use crate::test_support::{
    app_with_macro, commit_bound_program, edit_action, edit_macro_settings, first_macro,
    fixture_app, form_action, insert_action, macro_named, macro_names, macro_rows, macros_view,
    noto, open_rename, pretend_run, saved_settings, settle, tagged_macro, typed_name,
    ONE_PIXEL_PNG,
};
use crate::view::macros::{broken_path, variable_path, MacroCenterKind, MacroListRow, TreePopup};
use crate::{view, SqyreApp};

#[test]
fn sort_toggle_persists_the_choice() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("Sort macros: A to Z");
    harness.run_steps(3);
    harness.click_label("Z to A");
    harness.run_steps(2);
    let state = harness.state();
    let loaded = saved_settings(state);
    assert_eq!(loaded.ui.macro_sort, Retained::Known(ListSort::Descending));
}

/// Settings has the same choice, so the list follows it (`lists.md`).
#[test]
fn the_macro_list_follows_the_order_chosen_in_settings() {
    let (mut app, _dir) = fixture_app();
    for name in ["Farm", "Barn"] {
        tagged_macro(&mut app, name, &[]);
    }
    app.core.settings.value.ui.macro_sort = Retained::Known(ListSort::Descending);
    app.apply(vec![]);
    let rows = macro_rows(&mut app).iter();
    let names: Vec<&str> = rows
        .filter_map(|row| match row {
            MacroListRow::Macro { name, .. } => Some(name.as_str()),
            MacroListRow::Group { .. } | MacroListRow::Broken { .. } => None,
        })
        .collect();
    assert_eq!(names, ["Farm", "Barn"]);
    app.apply(vec![]);
    let chosen = app.core.settings.value.ui.macro_sort.effective();
    assert_eq!(chosen, ListSort::Descending, "and it stays chosen");
}

/// A macro is marked with its unknown variables whichever macro and view
/// shows, also after the warnings are dismissed, until a
/// save fixes them (`lists.md`).
#[test]
fn a_macro_is_marked_with_its_unknown_variables() {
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
    assert_eq!(
        marks(&mut app),
        std::slice::from_ref(&barn),
        "the open form's edits, not saved yet"
    );
    save(&mut app);
    assert_eq!(
        marks(&mut app),
        std::slice::from_ref(&barn),
        "beside its tree"
    );
    let show = |app: &mut SqyreApp, center: MacroCenterKind| {
        app.macros.center = center;
        app.frame();
    };
    show(&mut app, MacroCenterKind::Variables);
    assert_eq!(marks(&mut app), std::slice::from_ref(&barn));
    show(&mut app, MacroCenterKind::Tree);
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
    assert_eq!(marks(&mut app), std::slice::from_ref(&barn));
    let tree = macros_view(&mut app).rows;
    let mark = tree[1].problem.as_ref().expect("the action's mark");
    assert_eq!(mark.text(), barn.1, "as the list said");

    let typed = tree[1].node;
    app.macros.select_rows(vec![typed]);
    text(&mut app, "plain");
    save(&mut app);
    assert_eq!(marks(&mut app), []);
}

/// The favorites stand first, in a group of their own, and in their tags'
/// groups too; a search filters both (`lists.md`).
#[test]
fn favorites_lead_the_list() {
    let (mut app, _dir) = fixture_app();
    for name in ["Wheat", "farm potions", "Barley"] {
        tagged_macro(&mut app, name, &["Crops"]);
    }
    let rows = |app: &mut SqyreApp| -> Vec<String> {
        app.macros.rebuild_list(&app.core.library);
        let list = macros_view(app).list;
        let rows = list.macros.iter().map(|row| match row {
            MacroListRow::Group { label, count, .. } => format!("{label} ({count})"),
            MacroListRow::Macro { name, .. } | MacroListRow::Broken { name, .. } => name.clone(),
        });
        rows.collect()
    };
    let plain = ["Crops (3)", "Barley", "farm potions", "Wheat"];
    assert_eq!(rows(&mut app), plain);
    for name in ["Wheat", "farm potions"] {
        let path = Path::macro_(macro_named(&app, name));
        app.apply(vec![Intent::Run(path, Command::ToggleFavorite)]);
    }
    let led = [&["Favorites (2)", "farm potions", "Wheat"][..], &plain].concat();
    assert_eq!(rows(&mut app), led);
    app.macros.list.query = "potions".to_string();
    let found = ["Favorites (1)", "farm potions", "Crops (1)", "farm potions"];
    assert_eq!(rows(&mut app), found);
}

/// The left bar has the favorites' icons, which select them, then one for
/// each outermost group, marked where something is wrong, over the middle's
/// views in a column, with a line under the magnifier and the favorites. A
/// macro has its name's first emoji, or the icon of any macro, or as a
/// favorite a star (`layout.md`).
#[test]
fn the_left_bar_has_the_favorites_then_the_groups() {
    let (mut app, _dir) = fixture_app();
    for name in ["Wheat", "farm potions", "Morning 🐔 eggs", "🇸🇪 Fika"] {
        tagged_macro(&mut app, name, &["Crops", "Crops/Deep"]);
    }
    tagged_macro(&mut app, "Loose", &[]);
    app.refresh_derived();
    let icons = macros_view(&mut app).list.macros.iter();
    let icons: Vec<_> = icons
        .filter_map(|row| match row {
            MacroListRow::Macro { stand_in, .. } => Some(stand_in.clone()),
            MacroListRow::Group { .. } | MacroListRow::Broken { .. } => None,
        })
        .collect();
    let plain = ActionIconSpec::Glyph(glyph::FLOW_ARROW);
    let emoji = |text: &str| ActionIconSpec::Emoji(text.to_string());
    for (icon, count) in [(&plain, 2), (&emoji("🐔"), 1), (&emoji("🇸🇪"), 1)] {
        let shown = icons.iter().filter(|shown| *shown == icon).count();
        assert!(shown >= count, "{icon:?} in {icons:?}");
    }
    let potions = macro_named(&app, "farm potions");
    let favorite = Intent::Run(Path::macro_(potions), Command::ToggleFavorite);
    let eggs = Path::macro_(macro_named(&app, "Morning 🐔 eggs"));
    app.apply(vec![favorite, Intent::Run(eggs, Command::ToggleFavorite)]);
    let favorites = macros_view(&mut app).list.macros.iter();
    let favorites: Vec<_> = favorites
        .filter_map(|row| match row {
            MacroListRow::Macro {
                stand_in,
                favorite: true,
                depth: 1,
                ..
            } => Some(stand_in.clone()),
            MacroListRow::Macro { .. }
            | MacroListRow::Group { .. }
            | MacroListRow::Broken { .. } => None,
        })
        .take(2)
        .collect();
    assert_eq!(
        favorites,
        [ActionIconSpec::Glyph(glyph::STAR), emoji("🐔")],
        "an emoji stays"
    );
    let wheat = Path::macro_(macro_named(&app, "Wheat"));
    app.core.report.error(wheat.clone(), "too dry");
    app.apply(vec![Intent::Select(wheat)]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(4);
    harness.audit_shot("macros-bar");
    let column = [
        "All macros",
        "farm potions",
        "Morning 🐔 eggs",
        "Crops (4)",
        "Untagged (1)",
        "Macro tree",
        "Variables",
    ];
    let rects = column.map(|label| harness.label_rect(label).expect(label));
    assert!(rects.is_sorted_by(|a, b| a[3] <= b[1]), "{rects:?}");
    let lines = harness.lines_along(rects[0]);
    let parted = |pair: &[[f32; 4]]| lines.iter().any(|y| (pair[0][3]..pair[1][1]).contains(y));
    let parted: Vec<bool> = rects[..5].windows(2).map(parted).collect();
    assert_eq!(parted, [true, false, true, false], "{lines:?} in {rects:?}");
    for rect in rects {
        let off = (rect[0] + rect[2] - rects[0][0] - rects[0][2]) / 2.0;
        assert!(rect[0] >= 3.0 && rect[2] <= 29.0, "{rect:?}");
        assert!(off.abs() < 1.0, "{rect:?}");
    }
    assert!(!harness.has_label("Loose") && !harness.has_label("Deep (4)"));
    // The status line says it too.
    let mut marks = harness.rects_containing("too dry");
    marks.retain(|mark| mark[2] < 60.0);
    let ([mark], row) = (&marks[..], rects[3]) else {
        panic!("one mark: {marks:?}");
    };
    assert!(
        mark[1] >= row[1] && mark[2] <= row[2] && mark[3] <= row[3],
        "{mark:?} at {row:?}"
    );

    harness.click_label("Variables");
    harness.run_steps(2);
    assert!(harness.state().macros.shows(MacroCenterKind::Variables));
    harness.click_label("farm potions");
    harness.run_steps(2);
    assert_eq!(harness.state().macros.selected(), Some(potions));
    assert_eq!(harness.state().submenu, None, "it only selects");
}

/// A click on a group's icon opens the submenu of its macros, and one more
/// closes it. While one is open the pointer moving to another icon switches
/// to that one, which the click that follows leaves open (`layout.md`).
#[test]
fn a_groups_icon_opens_its_macros() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Wheat", &["Farm"]);
    tagged_macro(&mut app, "Barley", &["Farm/Deep"]);
    tagged_macro(&mut app, "Ore", &["Mine"]);
    let barley = macro_named(&app, "Barley");
    app.refresh_derived();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    // The dimmed middle of an open form does not cover it.
    crate::test_support::show_right(&mut harness);
    harness.run_steps(4);
    let centre = |harness: &sqyre_ui::test::Harness<SqyreApp>, label: &str| {
        let [left, top, right, bottom] = harness.label_rect(label).expect(label);
        [(left + right) / 2.0, (top + bottom) / 2.0]
    };
    let (farm, mine) = (centre(&harness, "Farm (2)"), centre(&harness, "Mine (1)"));
    harness.hover_at(farm);
    harness.run_steps(30);
    assert!(!harness.has_label("Wheat"), "resting on it opens nothing");
    harness.click_at(farm);
    harness.run_steps(4);
    harness.audit_shot("macros-group-submenu");
    let [block, ..] = harness.group_blocks()[..] else {
        panic!("the group's block");
    };
    assert!(block[0] < 40.0, "against the bar: {block:?}");
    assert!(harness.has_label("Wheat") && harness.has_label("Barley"));
    assert!(!harness.has_label("Ore"), "its own macros alone");
    harness.click_at(farm);
    harness.run_steps(4);
    assert!(!harness.has_label("Wheat"), "a second click closes it");

    harness.click_at(farm);
    harness.run_steps(4);
    harness.hover_at(mine);
    harness.run_steps(4);
    assert!(harness.has_label("Ore") && !harness.has_label("Wheat"));
    harness.click_at(mine);
    harness.run_steps(4);
    assert!(harness.has_label("Ore"), "the click leaves it open");
    harness.click_at(mine);
    harness.run_steps(4);
    assert!(!harness.has_label("Ore"), "and the next one closes it");

    harness.click_at(farm);
    harness.run_steps(4);
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(4);
    assert!(!harness.has_label("Wheat"), "Esc closes it");
    harness.click_at(farm);
    harness.run_steps(4);
    harness.click_label("Barley");
    harness.run_steps(4);
    assert_eq!(harness.state().macros.selected(), Some(barley));
    assert!(!harness.has_label("Wheat"), "a pick closes it");
}

/// The magnifier, or `/`, opens the whole list and its search takes the
/// keyboard. Closing it ends the search (`layout.md`).
#[test]
fn the_magnifier_opens_the_list_and_its_search() {
    use sqyre_ui::test::TestKey;
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Wheat", &["Farm"]);
    tagged_macro(&mut app, "Ore", &["Mine"]);
    app.refresh_derived();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    for by_key in [false, true] {
        if by_key {
            harness.press_test_key(TestKey::Slash);
        } else {
            harness.click_label("All macros");
        }
        harness.run_steps(4);
        assert!(harness.label_is_focused("Search macros"), "{by_key}");
        harness.press_test_key(TestKey::Escape);
        harness.run_steps(4);
        assert_eq!(harness.state().submenu, None);
    }
    harness.click_label("All macros");
    harness.run_steps(4);
    harness.audit_shot("macros-list-submenu");
    harness.type_text("wheat");
    harness.run_steps(3);
    assert_eq!(harness.state().macros.list.query, "wheat");
    assert!(!harness.has_label("Mine (1)"), "the bar follows the search");
    harness.click_at([900.0, 600.0]);
    harness.run_steps(4);
    assert_eq!(harness.state().submenu, None, "a click beside it");
    assert_eq!(harness.state().macros.list.query, "");
    assert!(harness.has_label("Mine (1)"));
}

/// Favorite and Disable hotkey in a macro's row menu change only that, are
/// one undo step each, and leave unsaved settings to be saved with them
/// (`lists.md`).
#[test]
fn a_macros_menu_switches_it_and_keeps_its_unsaved_settings() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Barley", &[]);
    let id = macro_named(&app, "Barley");
    let path = Path::macro_(id);
    app.apply(vec![Intent::Select(path.clone())]);
    app.refresh_derived();
    let saved = |app: &SqyreApp| {
        let library = app.core.library.handle.library();
        library.macros().by_id(id).expect("Barley").1.meta.clone()
    };
    edit_macro_settings(&mut app, |meta| meta.global_delay = 7);
    app.apply(vec![Intent::Run(path.clone(), Command::ToggleFavorite)]);
    app.refresh_derived();
    assert!(saved(&app).favorite);
    assert_eq!(saved(&app).global_delay, 0, "the edit is not saved yet");
    app.apply(vec![Intent::Run(path.clone(), Command::Save)]);
    assert!(saved(&app).favorite, "saving the edit keeps the favorite");
    assert_eq!(saved(&app).global_delay, 7);
    app.apply(vec![Intent::Run(path, Command::ToggleFavorite)]);
    assert!(!saved(&app).favorite);
}

/// A macro's row menu has Rename, Favorite and its hotkey's switch side by
/// side, and Duplicate and Delete under them (`lists.md`).
#[test]
fn a_macros_menu_has_its_switches_beside_rename() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Barley", &[]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.secondary_click_label("Barley");
    harness.run_steps(2);
    let top = |label: &str| harness.label_rect(label).expect(label)[1];
    let line = top("Rename");
    assert_eq!([top("Favorite"), top("Disable hotkey")], [line, line]);
    assert!(top("Duplicate") > line && top("Delete") > top("Duplicate"));
    harness.click_label("Favorite");
    harness.run_steps(2);
    harness.secondary_click_label("Barley");
    harness.run_steps(2);
    harness.audit_shot("macro-row-menu");
    assert!(harness.has_label("Unfavorite"));
    harness.click_label("Unfavorite");
    harness.run_steps(2);
    harness.secondary_click_label("Barley");
    harness.run_steps(2);
}

/// A closed group is marked for the macros it hides, a macro in several
/// groups is marked once, and what does not load counts too (`lists.md`).
#[test]
fn a_problem_marks_one_row_of_the_macro_list() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Barley", &["Crops", "Farm/Fields"]);
    tagged_macro(&mut app, "Wheat", &["Farm/Fields"]);
    tagged_macro(&mut app, "Solo", &[]);
    for (name, problem) in [("Barley", "too dry"), ("Wheat", "too wet")] {
        let path = Path::macro_(macro_named(&app, name));
        app.core.report.error(path, problem);
    }
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    let marks = |harness: &mut sqyre_ui::test::Harness<SqyreApp>| -> Vec<(String, String)> {
        let rows = macro_rows(harness.state_mut()).iter();
        rows.filter_map(|row| match row {
            MacroListRow::Group { label, problem, .. } => Some((label, problem.as_ref()?)),
            MacroListRow::Macro { name, problem, .. } => Some((name, problem.as_ref()?)),
            MacroListRow::Broken { .. } => None,
        })
        .map(|(row, mark)| (row.clone(), mark.text().to_string()))
        .collect()
    };
    let on = |row: &str, text: &str| (row.to_string(), text.to_string());
    let barley = on("Barley", "Error: too dry");
    let wheat = on("Wheat", "Error: too wet");
    assert_eq!(marks(&mut harness), [barley.clone(), wheat.clone()]);

    // Barley still has its row under Farm, open.
    click_beside(&mut harness, "Crops (1)");
    harness.run_steps(2);
    assert_eq!(marks(&mut harness), [barley, wheat]);

    // With both closed, the first has Barley's; Farm, not Fields inside it,
    // has Wheat's.
    click_beside(&mut harness, "Farm (2)");
    harness.run_steps(2);
    let closed = [on("Crops", "Error: too dry"), on("Farm", "Error: too wet")];
    assert_eq!(marks(&mut harness), closed);
    assert_eq!(
        harness.label_rects("Error: too wet").len(),
        2,
        "on its row and on the bar's icon"
    );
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
    crate::test_support::show_list(&mut harness);
    // By their whole names: the title names the selected one too.
    let barn_first = harness.label_rects("Barn");
    let farm_first = harness.label_rects("Farm");
    assert_eq!(barn_first.len(), 1, "Barn row renders");
    assert_eq!(farm_first.len(), 1, "Farm row renders");
    assert!(barn_first[0][1] < farm_first[0][1], "A-Z: Barn above Farm");

    harness.type_into_label("Search macros", "farm");
    harness.run_steps(2);
    assert_eq!(harness.label_rects("Farm").len(), 1);
    assert!(
        harness.label_rects("Barn").is_empty(),
        "the filter hides Barn"
    );

    clear_search(harness.state_mut());
    harness.run_steps(1);
    harness.click_label("Sort macros: A to Z");
    harness.run_steps(3);
    harness.click_label("Z to A");
    harness.run_steps(2);
    let state = harness.state();
    assert_eq!(
        state.macros.selection.loaded,
        Some(macro_id),
        "reversing keeps the selection on the same macro"
    );
    let barn_after = harness.label_rects("Barn");
    let farm_after = harness.label_rects("Farm");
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
    crate::test_support::show_list(&mut harness);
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

/// The left bar's view-switch tabs are its pinned foot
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
    assert!(harness.has_label("Macro tree"), "the view tabs render");
    let tab = harness
        .label_rect("Templates")
        .expect("the foot's last button renders");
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
    crate::test_support::show_list(&mut harness);
    assert!(
        harness.draws_text("2") && !harness.draws_text_where(|text| text.contains("(2)")),
        "a group's count stands in its bubble, not in its text"
    );
    let farm = in_list(&harness, "Farm (2)");
    let barley = harness.label_rects("Barley");
    let wheat_header = in_list(&harness, "Wheat (1)");
    let wheat = harness.label_rects("Wheat");
    let untagged = in_list(&harness, "Untagged (");
    let solo = harness.label_rects("Solo");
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
    click_beside(&mut harness, "Farm (2)");
    harness.run_steps(2);
    assert!(
        in_list(&harness, "Wheat").is_empty(),
        "collapsed group hides its rows"
    );
    assert!(
        harness.label_rects("Barley").is_empty(),
        "collapse covers direct rows too"
    );
    assert_eq!(harness.label_rects("Solo").len(), 1, "other groups stay");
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
    crate::test_support::show_list(&mut harness);
    if !harness.has_label("Barley") {
        click_beside(&mut harness, "Farm (2)");
        harness.run_steps(2);
    }
    if !harness.has_label("Wheat") {
        click_beside(&mut harness, "Wheat (1)");
        harness.run_steps(2);
    }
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
    crate::test_support::show_list(&mut harness);
    harness.click_label("Wheat");
    harness.run_steps(2);
    assert_eq!(selected_name(&harness).as_deref(), Some("Wheat"));
    crate::test_support::show_list(&mut harness);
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
        crate::test_support::show_list(harness);
        if let Some(name) = selected_name(harness) {
            harness.focus_label(&name);
            harness.run_steps(1);
        }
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
    crate::test_support::show_list(&mut harness);
    assert!(
        harness.label_rects("M39").is_empty(),
        "the last row starts below the fold"
    );
    let last_id = macro_named(harness.state(), "M39");
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::macro_(last_id))]);
    harness.run_steps(3);
    let rects = harness.label_rects("M39");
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
        crate::test_support::show_list(&mut harness);
        let selected = harness.state().macros.selection.loaded;
        let top = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
            harness.rects_containing("M15").first().expect("M15")[1]
        };
        let before = top(&harness);
        harness.drag(finger, [100.0, 700.0], [100.0, 400.0]);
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
    crate::test_support::show_list(&mut harness);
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
    crate::test_support::show_list(&mut harness);
    click_beside(&mut harness, "Farm (2)");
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
        in_list(&harness, "Farm (2)").is_empty(),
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
        click_beside(&mut harness, "Farm (2)");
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
    crate::test_support::show_list(&mut harness);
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
    tagged_macro(&mut app, "Rye", &["Farm/Wheat/Winter"]);
    tagged_macro(&mut app, "Solo", &[]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run();
    assert!(harness.has_label_contains("Farm (3)"));
    assert!(harness.has_label_contains("Untagged"));
    harness.audit_shot("macros-grouped-list");
}

/// Each open group has a block behind it and all it holds, inside the
/// block of the group around it (lists.md).
#[test]
fn an_open_group_has_a_block_behind_all_it_holds() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Barley", &["Farm"]);
    tagged_macro(&mut app, "Rye", &["Farm/Grain"]);
    tagged_macro(&mut app, "Solo", &[]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    let rows = [
        "Farm (2)",
        "Barley",
        "Grain (1)",
        "Rye",
        "Untagged (1)",
        "Solo",
    ];
    let behind = |harness: &sqyre_ui::test::Harness<SqyreApp>, block: [f32; 4]| {
        let shown = rows.iter().filter(|row| {
            // The bar's icons stand beside the submenu.
            let mut rects = harness.label_rects(row).into_iter();
            rects.any(|rect| {
                let middle = (rect[1] + rect[3]) / 2.0;
                rect[0] > 20.0 && block[1] < middle && middle < block[3]
            })
        });
        shown.copied().collect::<Vec<_>>()
    };
    let blocks = harness.group_blocks();
    let held: Vec<_> = blocks.iter().map(|b| behind(&harness, *b)).collect();
    assert_eq!(held, [&rows[..4], &rows[2..4], &rows[4..]]);
    assert!(blocks[1][0] > blocks[0][0], "the inner one stands in");
    assert!(blocks[2][1] > blocks[0][3], "two that follow stand apart");

    click_beside(&mut harness, "Grain (1)");
    harness.run_steps(2);
    let blocks = harness.group_blocks();
    let held: Vec<_> = blocks.iter().map(|b| behind(&harness, *b)).collect();
    assert_eq!(held, [&rows[..3], &rows[4..]], "a closed group has none");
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
    crate::test_support::show_list(&mut harness);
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
    crate::test_support::show_list(&mut harness);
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

/// On the left bar a group with the name or a tag of a program that has no
/// saved icon has the Programs glyph, and any other group a tag (`layout.md`).
#[test]
fn a_group_of_a_program_without_an_icon_has_the_programs_glyph() {
    let (mut app, _dir) = fixture_app();
    let program = Op::create::<ProgramMeta>(
        EntityName::<kind::Program>::new("Game"),
        ProgramMeta {
            tags: vec![TagName::new("Farm")],
            ..ProgramMeta::default()
        },
    );
    assert!(app.core.commit(vec![program], &Path::root()));
    tagged_macro(&mut app, "Bake", &["Game", "Farm", "Mine"]);
    let stand_ins: Vec<_> = crate::view::macros::groups(&app.macros.list.open.rows)
        .filter_map(|group| match &group.rows[0] {
            MacroListRow::Group {
                label, stand_in, ..
            } => Some((label.as_str(), stand_in.clone())),
            MacroListRow::Macro { .. } | MacroListRow::Broken { .. } => None,
        })
        .collect();
    let glyph = |glyph| ActionIconSpec::Glyph(glyph);
    assert_eq!(
        stand_ins,
        [
            ("Farm", glyph(glyph::APP_WINDOW)),
            ("Game", glyph(glyph::APP_WINDOW)),
            ("Mine", glyph(glyph::TAG)),
        ]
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
    crate::test_support::show_list(&mut harness);
    let farm_before = in_list(&harness, "Farm (2)");
    let orchard_before = in_list(&harness, "Orchard (1)");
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
    crate::test_support::show_list(&mut harness);
    harness.click_label("Sort macros: A to Z");
    harness.run_steps(3);
    harness.click_label("Z to A");
    harness.run_steps(2);
    assert_eq!(
        harness.state().macros.selection.loaded,
        selected,
        "reversing keeps the selection"
    );
    let farm = in_list(&harness, "Farm (2)");
    let orchard = in_list(&harness, "Orchard (1)");
    let untagged = in_list(&harness, "Untagged (");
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
        // Only New has the name typed next.
        let renamed = (way == "New" || way == "New over a broken macro").then_some(id);
        assert_eq!(app.macros.renamed(), renamed, "{way}: its name field");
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
    crate::test_support::show_list(&mut harness);
    let mut width = |compact: bool, label: &str| {
        harness
            .state_mut()
            .core
            .settings
            .value
            .ui
            .compact_program_headers = compact;
        harness.run_steps(2);
        let [left, _, right, _] = crate::test_support::listed(&harness, label);
        right - left
    };
    assert!(width(true, "Game (1)") < width(false, "Game (1)"));
    assert_eq!(width(true, "Longish (1)"), width(false, "Longish (1)"));
}

/// The rects of what `text` is part of in the open submenu, beside the left
/// bar and its icons.
fn in_list(harness: &sqyre_ui::test::Harness<SqyreApp>, text: &str) -> Vec<[f32; 4]> {
    let mut rects = harness.rects_containing(text);
    rects.retain(|rect| rect[0] > 20.0);
    rects
}

/// Click the row of the group whose header is called `header`, beside it.
fn click_beside(harness: &mut sqyre_ui::test::Harness<SqyreApp>, header: &str) {
    let [_, top, right, bottom] = crate::test_support::listed(harness, header);
    harness.click_at([right + 8.0, (top + bottom) / 2.0]);
}

/// A group's switch stands at the right end of its header's row and leaves it
/// open; its icon, its name and the row beside them open and close it
/// (`lists.md`).
#[test]
fn a_headers_switch_is_at_its_rows_end_and_the_rest_closes_it() {
    let (mut app, dir) = fixture_app();
    let _game = commit_bound_program(&mut app, "Game", "/games/game", "");
    tagged_macro(&mut app, "Bake", &["Game"]);
    tagged_macro(&mut app, "Plow", &["Longish/Under"]);
    let icons = dir.path().join("data/images/process");
    std::fs::create_dir_all(&icons).expect("icons folder");
    std::fs::write(icons.join("Game.png"), ONE_PIXEL_PNG).expect("saved icon");
    app.core.settings.value.ui.compact_program_headers = false;
    app.refresh_derived();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    let chosen = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
        harness.state().core.library.live_filters.clone()
    };
    let game = crate::test_support::listed(&harness, "Hotkeys of Game");
    let longish = crate::test_support::listed(&harness, "Hotkeys of Longish");
    assert_eq!(game[2], longish[2], "however long the name");
    let header = crate::test_support::listed(&harness, "Game (1)");
    assert!(game[0] > header[2], "after the name");
    harness.click_label("Hotkeys of Game");
    harness.run_steps(2);
    assert_eq!(chosen(&harness), [TagName::new("Game")]);
    assert_eq!(
        crate::test_support::listed(&harness, "Game (1)"),
        header,
        "the name stays where it was"
    );
    harness.audit_shot("macro-list-headers");
    assert!(harness.has_label("Bake"), "it stays open");

    let icon = [
        header[0] + sqyre_theme::Size::Icon.points() / 2.0,
        (header[1] + header[3]) / 2.0,
    ];
    harness.click_at(icon);
    harness.run_steps(2);
    assert!(!harness.has_label("Bake"), "its icon closes it");
    crate::test_support::click_listed(&mut harness, "Game (1)");
    harness.run_steps(2);
    assert!(harness.has_label("Bake"), "its name opens it");
    click_beside(&mut harness, "Game (1)");
    harness.run_steps(2);
    assert!(!harness.has_label("Bake"), "the row beside them closes it");
    assert_eq!(chosen(&harness), [TagName::new("Game")]);
}

/// The submenu of a group's icon heads it with the group's name, not with the
/// icon again, compact headers or not (`layout.md`).
#[test]
fn a_groups_submenu_is_headed_by_its_name() {
    let (mut app, dir) = fixture_app();
    let _game = commit_bound_program(&mut app, "Game", "/games/game", "");
    tagged_macro(&mut app, "Bake", &["Game"]);
    tagged_macro(&mut app, "Plow", &["Mine"]);
    let icons = dir.path().join("data/images/process");
    std::fs::create_dir_all(&icons).expect("icons folder");
    std::fs::write(icons.join("Game.png"), ONE_PIXEL_PNG).expect("saved icon");
    app.refresh_derived();
    assert!(app.core.settings.value.ui.compact_program_headers);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let mut headed = |group: &str| {
        crate::test_support::click_listed(&mut harness, &format!("{group} (1)"));
        harness.run_steps(4);
        harness.audit_shot(&format!("macro-submenu-{}", group.to_lowercase()));
        let [left, _, right, _] = crate::test_support::listed(&harness, &format!("{group} (1)"));
        harness.press_test_key(sqyre_ui::test::TestKey::Escape);
        harness.run_steps(2);
        right - left
    };
    let (game, mine) = (headed("Game"), headed("Mine"));
    let icon = sqyre_theme::Size::Icon.points();
    assert!(
        (game - mine).abs() < icon,
        "a name of four letters each, and no icon: {game} vs {mine}"
    );
    assert!(game > icon * 2.0, "the name shows: {game}");
}

/// A group whose name is too long for the panel still has its switch in its
/// row, and closes by its name (`lists.md`).
#[test]
fn a_group_with_a_long_name_keeps_its_switch_and_closes() {
    let (mut app, _dir) = fixture_app();
    let tag = "A tag far too long for the panel that its macros are listed in";
    tagged_macro(&mut app, "Bake", &[tag]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    let switch = format!("Hotkeys of {tag}");
    let header = format!("{tag} (1)");
    let [left, ..] = crate::test_support::listed(&harness, &switch);
    let [.., right, _] = crate::test_support::listed(&harness, &header);
    assert!(right <= left, "the name ends before the switch");
    harness.click_label(&switch);
    harness.run_steps(2);
    assert_eq!(
        harness.state().core.library.live_filters,
        [TagName::new(tag)]
    );
    assert!(harness.has_label("Bake"));
    crate::test_support::click_listed(&mut harness, &header);
    harness.run_steps(2);
    assert!(!harness.has_label("Bake"));
}

/// The group whose header has the keyboard closes with ← and opens with →
/// (`lists.md`).
#[test]
fn left_and_right_close_and_open_the_focused_group() {
    use sqyre_ui::test::TestKey::{ArrowLeft, ArrowRight};
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Barley", &["Farm"]);
    tagged_macro(&mut app, "Solo", &[]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.focus_label("Farm (1)");
    harness.run_steps(2);
    for (key, open) in [(ArrowLeft, false), (ArrowLeft, false), (ArrowRight, true)] {
        harness.press_test_key(key);
        harness.run_steps(2);
        assert_eq!(harness.has_label("Barley"), open);
        assert!(
            harness.label_is_focused("Farm (1)"),
            "it keeps the keyboard"
        );
    }
    assert!(harness.has_label("Solo"), "the other group stays open");
    assert!(harness.state().core.library.live_filters.is_empty());
}

/// A group whose macros all do not load has no hotkeys to switch, so its
/// header has no switch (`lists.md`).
#[test]
fn a_header_with_no_hotkeys_to_switch_has_no_switch() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    data.create().expect("data dir");
    std::fs::write(
        data.db_file(),
        "macros:\n  Bad:\n    root: { type: not_a_real_action }\nprograms: {}\n",
    )
    .expect("db");
    let app = SqyreApp::load_headless(&data).expect("app loads");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    assert!(harness.has_label_contains("Bad"));
    assert!(!harness.has_label("Hotkeys of Untagged"));
}

/// Farm, tagged, with an action and a second macro, Barn, in a window.
fn farm_and_barn() -> (sqyre_ui::test::Harness<SqyreApp>, tempfile::TempDir) {
    let (mut app, dir, _, action) = app_with_macro();
    tagged_macro(&mut app, "Barn", &[]);
    app.apply(vec![Intent::Select(Path::action(action))]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    (harness, dir)
}

fn middle([x0, y0, x1, y1]: [f32; 4]) -> [f32; 2] {
    [(x0 + x1) / 2.0, (y0 + y1) / 2.0]
}

/// A double click on a macro's row selects it and makes the row a field
/// with the whole name selected, so typing replaces it; Enter saves it
/// (`lists.md`).
#[test]
fn a_double_click_on_its_icon_renames_a_macro_in_its_row() {
    let (mut harness, _dir) = farm_and_barn();
    let barn = macro_named(harness.state(), "Barn");
    let favorite = Intent::Run(Path::macro_(barn), Command::ToggleFavorite);
    harness.state_mut().apply(vec![favorite]);
    harness.run_steps(2);
    let icon = harness.label_rect("Barn").expect("Barn's icon");
    harness.double_click_at(middle(icon));
    harness.run_steps(4);
    let app = harness.state();
    assert_eq!(app.macros.selected(), Some(barn), "it selects still");
    assert_eq!(app.macros.renamed(), Some(barn));
    assert!(harness.label_is_focused("Macro name"));
    harness.audit_shot("macro-row-renamed");
    harness.type_text("Silo");
    harness.run_steps(1);
    assert_eq!(*typed_name(harness.state_mut()), "Silo");
    assert_eq!(macro_names(harness.state()), ["Barn", "Farm"], "not yet");
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    assert_eq!(macro_names(harness.state()), ["Farm", "Silo"]);
    assert_eq!(harness.state().macros.renamed(), None, "a row again");
    assert!(harness.has_label("Silo") && !harness.has_label("Macro name"));

    // A group's header has no name of its own: two clicks toggle it twice.
    let header = crate::test_support::listed(&harness, "Untagged (2)");
    harness.double_click_at(middle(header));
    harness.run_steps(2);
    assert_eq!(harness.state().macros.renamed(), None);
}

/// Rename in the row's menu does the same, and Esc keeps the old name
/// without a question. The Cancel button does what Esc does.
#[test]
fn a_rename_from_the_menu_is_cancelled_by_esc_and_by_its_button() {
    let (mut harness, _dir) = farm_and_barn();
    crate::test_support::show_list(&mut harness);
    for cancel in ["Esc", "the button"] {
        harness.secondary_click_label("Barn");
        harness.run_steps(2);
        harness.click_button_label("Rename");
        harness.run_steps(3);
        assert!(harness.label_is_focused("Macro name"), "{cancel}");
        harness.type_text("Silo");
        harness.run_steps(1);
        if cancel == "Esc" {
            harness.press_test_key(sqyre_ui::test::TestKey::Escape);
        } else {
            harness.click_button_label("Cancel rename");
        }
        harness.run_steps(2);
        let app = harness.state();
        assert_eq!(app.macros.renamed(), None, "{cancel}");
        assert!(app.leaving.is_none(), "{cancel} asks nothing");
        assert_eq!(macro_names(app), ["Barn", "Farm"], "{cancel}");
    }
}

/// The emoji button of a row being renamed puts the emoji at the text cursor
/// and gives the field the keyboard back, also when nothing is picked. The
/// field stays open all the while (`fields.md`).
#[test]
fn a_renamed_macro_takes_an_emoji_at_the_cursor() {
    let (mut harness, _dir) = farm_and_barn();
    settle(&mut harness, "the first look at the parts", |app| {
        app.parts.is_idle()
    });
    let font = sqyre_ui::EmojiFont::new(noto());
    harness.state_mut().core.cx.set_emoji_font(Some(font));
    let barn = macro_named(harness.state(), "Barn");
    open_rename(harness.state_mut(), barn);
    harness.run_steps(2);
    let open = |harness: &mut sqyre_ui::test::Harness<SqyreApp>| {
        let [left, top, right, bottom] = harness.label_rect("Add an emoji").expect("it");
        harness.click_at([(left + right) / 2.0, (top + bottom) / 2.0]);
        harness.run_steps(4);
        assert!(harness.label_is_focused("Search emojis"));
        assert_eq!(harness.state().macros.renamed(), Some(barn));
    };
    open(&mut harness);
    harness.audit_shot("emoji-picker");
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(3);
    assert!(harness.label_is_focused("Macro name"));
    assert_eq!(*typed_name(harness.state_mut()), "Barn");

    harness.press_test_key(sqyre_ui::test::TestKey::ArrowRight);
    harness.type_text(" ");
    harness.run_steps(1);
    open(&mut harness);
    harness.type_text("rice sheaf");
    harness.run_steps(2);
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(3);
    assert_eq!(*typed_name(harness.state_mut()), "Barn 🌾");
    assert!(harness.label_is_focused("Macro name"));
    harness.type_text("!");
    harness.run_steps(1);
    harness.audit_shot("emoji-name");
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    assert_eq!(macro_names(harness.state()), ["Barn 🌾!", "Farm"]);
}

/// Leaving the field with nothing typed closes it; with a name typed the
/// unsaved-name question stands before another macro (`fields.md`).
#[test]
fn an_unfinished_rename_is_asked_about_before_another_macro() {
    let (mut harness, _dir) = farm_and_barn();
    let (barn, farm) = (
        macro_named(harness.state(), "Barn"),
        macro_named(harness.state(), "Farm"),
    );
    open_rename(harness.state_mut(), barn);
    harness.run_steps(2);
    harness.click_label("Farm");
    harness.run_steps(2);
    let app = harness.state();
    assert_eq!(
        (app.macros.renamed(), app.macros.selected()),
        (None, Some(farm))
    );

    open_rename(harness.state_mut(), barn);
    harness.run_steps(2);
    harness.type_text("Silo");
    harness.run_steps(1);
    // Renaming another asks first, then renames that one.
    let other = Intent::Run(Path::macro_(farm), Command::Rename);
    harness.state_mut().apply(vec![other]);
    let app = harness.state_mut();
    assert!(app.leaving.is_some(), "asked about");
    assert_eq!(app.macros.selected(), Some(barn), "and stays");
    app.answer_unsaved(crate::unsaved::Answer::Save);
    app.refresh_if_changed();
    app.sync_forms();
    assert_eq!(macro_names(app), ["Farm", "Silo"]);
    assert_eq!(app.macros.renamed(), Some(farm));

    // So does hiding the list the field is in.
    *typed_name(app) = "Field".to_string();
    app.apply(vec![Intent::Submenu(None)]);
    assert!(app.leaving.is_some());
    assert_eq!(app.submenu, Some(Submenu::List), "until it is answered");
    app.answer_unsaved(crate::unsaved::Answer::Discard);
    app.sync_forms();
    assert_eq!(app.submenu, None);
    assert_eq!(app.macros.renamed(), None);
}

/// The field has the keyboard: arrows, Delete and the clipboard's keys act
/// on its text, never on the list or the tree (`lists.md`).
#[test]
fn the_keys_of_a_row_being_renamed_are_its_own() {
    use sqyre_ui::test::TestKey::{ArrowDown, ArrowUp, Delete, Slash};
    let (mut harness, _dir) = farm_and_barn();
    let farm = macro_named(harness.state(), "Farm");
    let action = harness.state().macros.selected_action().expect("selected");
    open_rename(harness.state_mut(), farm);
    harness.run_steps(2);
    for key in [ArrowDown, ArrowUp, Slash] {
        harness.press_test_key(key);
        harness.run_steps(2);
    }
    let app = harness.state();
    assert_eq!(app.macros.selected(), Some(farm), "the list stays");
    assert_eq!(app.macros.selected_action(), Some(action), "and the tree");
    assert!(harness.label_is_focused("Macro name"));
    harness.press_clipboard(sqyre_ui::ClipboardPress::Paste("Silo".to_string()));
    harness.run_steps(2);
    assert!(typed_name(harness.state_mut()).contains("Silo"));
    harness.press_test_key(Delete);
    harness.run_steps(2);
    harness.press_clipboard(sqyre_ui::ClipboardPress::Cut);
    harness.run_steps(2);
    let app = harness.state();
    assert!(app.pending_delete.is_none(), "nothing to delete");
    let rows = &app.macros.actions;
    assert_eq!(rows.selected(), Some(action), "the action is still there");
}

/// Rename asked for again, as in the macro's row in another group, renames
/// nothing yet: what is typed stays, all of it selected (`lists.md`).
#[test]
fn rename_asked_for_twice_keeps_what_is_typed() {
    let (mut harness, _dir) = farm_and_barn();
    let farm = macro_named(harness.state(), "Farm");
    open_rename(harness.state_mut(), farm);
    harness.run_steps(2);
    harness.type_text("Silo");
    harness.run_steps(2);
    open_rename(harness.state_mut(), farm);
    harness.run_steps(2);
    assert_eq!(macro_names(harness.state()), ["Barn", "Farm"]);
    assert_eq!(typed_name(harness.state_mut()), "Silo");
    harness.type_text("Field");
    harness.run_steps(2);
    assert_eq!(typed_name(harness.state_mut()), "Field");
}

/// Where a macro may not be renamed no field opens.
#[test]
fn a_running_macro_keeps_rows_from_being_renamed() {
    let (mut app, _dir, farm, _) = app_with_macro();
    pretend_run(&mut app);
    app.apply(vec![Intent::Run(Path::macro_(farm), Command::Rename)]);
    assert_eq!(app.macros.renamed(), None);
}

/// New names the macro and opens its row to type another: Enter keeps what
/// was typed, Esc the name it got, and each is a step of its own to undo
/// (`entities.md`).
#[test]
fn a_new_macro_is_named_in_its_row() {
    use sqyre_ui::test::TestKey::{Enter, Escape};
    let (mut harness, _dir) = farm_and_barn();
    crate::test_support::show_list(&mut harness);
    for (key, name) in [(Enter, "Silo"), (Escape, "New Macro")] {
        harness.click_label("New macros");
        harness.run_steps(3);
        let made = macro_named(harness.state(), "New Macro");
        assert_eq!(harness.state().macros.selected(), Some(made));
        assert!(harness.label_is_focused("Macro name"));
        harness.type_text("Silo");
        harness.run_steps(1);
        harness.press_test_key(key);
        harness.run_steps(2);
        assert_eq!(macro_named(harness.state(), name), made);
        assert_eq!(harness.state().macros.renamed(), None);
    }
    let app = harness.state_mut();
    app.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
    assert_eq!(macro_names(app), ["Barn", "Farm", "Silo"], "the second New");
    app.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
    assert_eq!(macro_names(app), ["Barn", "Farm", "New Macro"], "the name");
    app.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
    assert_eq!(macro_names(app), ["Barn", "Farm"], "then the macro");
}

/// The new macro's row shows whatever hid it: a search that it does not
/// match is cleared, and its closed group opens. One it matches stays.
#[test]
fn a_new_macros_row_shows_whatever_hides_it() {
    for (query, kept) in [("Farm", ""), ("", ""), ("new", "new")] {
        let (mut harness, _dir) = farm_and_barn();
        let app = harness.state_mut();
        app.macros.list.collapsed.insert(String::new());
        app.macros.list.query = query.to_string();
        app.macros.rebuild_list(&app.core.library);
        harness.run_steps(2);
        crate::test_support::show_list(&mut harness);
        harness.click_label("New macros");
        harness.run_steps(3);
        assert!(harness.label_is_focused("Macro name"), "{query:?}");
        assert_eq!(harness.state().macros.list.query, kept, "{query:?}");
    }
}

/// A macro in several groups has one name field, in the first of them.
#[test]
fn a_macro_in_two_groups_has_one_name_field() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &["Alpha", "Beta"]);
    let farm = macro_named(&app, "Farm");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    assert_eq!(harness.label_rects("Farm").len(), 2);
    open_rename(harness.state_mut(), farm);
    harness.run_steps(2);
    assert_eq!(harness.label_rects("Macro name").len(), 1);
    assert!(harness.label_is_focused("Macro name"));
}

/// Empty space of the macro list leaves the selected macro (`lists.md`).
#[test]
fn a_click_on_empty_space_of_the_macro_list_keeps_the_selection() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let farm = first_macro(&app);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    let [left, _, right, bottom] = harness.label_rect("Farm").expect("Farm");
    harness.click_at([(left + right) / 2.0, bottom + 48.0]);
    harness.run_steps(2);
    assert_eq!(harness.state().macros.selected(), Some(farm));
}
