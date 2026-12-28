//! Tests of the command palette: its entries, its query and its picks.

use sqyre_domain::EntityName;

use crate::test_support::{
    app_with_macro, commit_item, commit_program, data_view, fixture_app, open_data_editor,
    search_palette, select_program, tagged_macro,
};
use crate::view::data::DataTab;
use crate::view::PageKind;
use crate::SqyreApp;

/// What the palette lists, by label.
fn labels_of(app: &SqyreApp) -> Vec<&str> {
    let rows = app.palette.rows.iter();
    rows.map(|row| row.label.as_str()).collect()
}

/// The palette lists commands A–Z with no query, adds jumps
/// with one, and leaves out every mutating command while a
/// macro runs (shell.md, lists.md).
#[test]
fn palette_rows_are_commands_then_jumps_a_to_z() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    app.palette.open();
    let labels = labels_of(&app);
    assert!(labels.contains(&"New Macro"), "commands show: {labels:?}");
    assert!(
        !labels.contains(&"Farm"),
        "no jumps with no query: {labels:?}"
    );
    let mut sorted = labels.clone();
    sorted.sort_by_key(|label| label.to_lowercase());
    assert_eq!(labels, sorted, "listed A–Z: {labels:?}");
    search_palette(&mut app, "far");
    let labels = labels_of(&app);
    assert!(labels.contains(&"Farm"), "the jump appears: {labels:?}");
    crate::test_support::pretend_run(&mut app);
    app.rebuild_palette();
    assert!(
        !app.palette
            .entries
            .iter()
            .any(|entry| entry.row.label == "New Macro"),
        "mutating commands leave the palette while running"
    );
    crate::test_support::forget_run(&mut app);
}

/// Ctrl/Cmd+K opens the palette, a query filters it like
/// every list, and Enter picks by the same path as a tab.
#[test]
fn palette_opens_filters_and_picks() {
    let (app, _dir, macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.press_command_test_key(sqyre_ui::test::TestKey::K);
    harness.run_steps(2);
    assert!(harness.state().palette.open, "Ctrl+K opened the palette");
    assert!(harness.has_label("Search commands"), "its search shows");
    assert!(
        harness.has_label_contains("Add Action"),
        "commands show (the first windowful)"
    );
    harness.audit_shot("command-palette");
    harness.type_into_label("Search commands", "far");
    harness.run_steps(2);
    assert!(
        harness.has_label("Farm — Macro"),
        "the jump shows as a palette row"
    );
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    let state = harness.state();
    assert!(!state.palette.open, "picking closed the palette");
    assert_eq!(
        state.macros.selected(),
        Some(macro_id),
        "the pick selected the macro"
    );
    assert_eq!(state.page, PageKind::Macros);
}

/// A type-to-filter surface focuses its search when it
/// appears (surfaces.md).
#[test]
fn palette_search_is_focused_when_it_appears() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.press_command_test_key(sqyre_ui::test::TestKey::K);
    harness.run_steps(2);
    assert!(harness.state().palette.open, "Ctrl+K opened the palette");
    assert!(
        harness.label_is_focused("Search commands"),
        "its search holds focus"
    );
}

/// The toolbar opens with the brand shield at its left end,
/// on the row above the page tabs and larger than they are (layout.md);
/// clicking it opens the command palette (shell.md).
#[test]
fn brand_button_opens_the_palette() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let topmost = |label: &str| {
        harness
            .label_rects(label)
            .into_iter()
            .min_by(|a, b| a[1].total_cmp(&b[1]))
            .unwrap_or_else(|| panic!("{label} renders"))
    };
    let brand = topmost("Sqyre");
    let macros = topmost("Macros");
    assert!(
        brand[0] < 20.0,
        "the brand stands at the toolbar's left end ({brand:?})"
    );
    assert!(
        brand[3] <= macros[1],
        "the brand stands on the row above the page tabs ({brand:?} vs {macros:?})"
    );
    assert!(
        brand[3] - brand[1] > macros[3] - macros[1],
        "the brand is larger than a tab ({brand:?} vs {macros:?})"
    );
    harness.click_button_label("Sqyre");
    harness.run_steps(4);
    assert!(harness.state().palette.open, "the brand opened the palette");
    assert!(harness.has_label("Search commands"), "its search shows");
    // While a macro runs, the shield's S animates: frames keep
    // coming at the spinner's pace instead of the window going idle.
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);
    assert!(!harness.state().palette.open, "Esc closed the palette");
    // A run job parked until released below, so the run (and
    // the brand's animation) survives the frames that follow.
    let (released_tx, released_rx) = std::sync::mpsc::channel::<()>();
    let job = harness.state().core.platform.jobs.spawn(move || {
        let _ = released_rx.recv();
    });
    let state = harness.state_mut();
    state.run.started(EntityName::new("Farm"), None, job);
    harness.run_steps(2);
    assert!(
        harness.has_label_contains("Running Farm"),
        "the run cluster names the running macro"
    );
    assert!(
        harness.repaint_delay() < std::time::Duration::from_secs(1),
        "the brand's S keeps repainting at its pace while running: {:?}",
        harness.repaint_delay()
    );
    drop(released_tx);
}

/// With a query, the palette also jumps to program entities,
/// not only macros (shell.md).
#[test]
fn palette_query_jumps_to_a_program_entity() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.press_command_test_key(sqyre_ui::test::TestKey::K);
    harness.run_steps(2);
    harness.type_into_label("Search commands", "Monitor 1 Center");
    harness.run_steps(2);
    assert!(
        harness.has_label_contains("Monitor 1 Center Square"),
        "General's center-square search area is offered as a jump"
    );
}

/// A New from the palette that is refused still lands on its tab,
/// and the tab lists what it holds (shell.md, data-editor-forms.md).
#[test]
fn a_refused_new_from_the_palette_lists_the_tab_it_lands_on() {
    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    commit_item(&mut app, game, "Sword");
    tagged_macro(&mut app, "Farm", &[]);
    select_program(&mut app, game);
    let mut harness = open_data_editor(app);
    harness.click_label("Overlay Buttons");
    harness.run_steps(2);
    harness.click_label("New overlay buttons");
    harness.run_steps(2);
    harness.click_label("Items");
    harness.run_steps(2);
    let listed = |harness: &mut sqyre_ui::test::Harness<SqyreApp>| -> Vec<String> {
        let rows = data_view(harness.state_mut()).lists.entities.iter();
        rows.map(|row| row.label.clone()).collect()
    };
    assert_eq!(
        listed(&mut harness),
        ["Sword"],
        "the Items tab lists the item"
    );

    harness.press_command_test_key(sqyre_ui::test::TestKey::K);
    harness.run_steps(2);
    harness.type_into_label("Search commands", "new overlay button");
    harness.run_steps(2);
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    assert_eq!(harness.state().data.tab(), DataTab::OverlayButtons);
    assert!(
        harness.has_label_contains("Every macro already has an overlay button in Game"),
        "the refusal is reported"
    );
    assert_eq!(
        listed(&mut harness),
        ["Farm"],
        "the Overlay Buttons tab lists the overlay buttons"
    );
}

#[test]
fn the_palette_sorts_and_picks_in_that_order() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.press_command_test_key(sqyre_ui::test::TestKey::K);
    harness.run_steps(2);
    harness.type_into_label("Search commands", "open");
    harness.run_steps(2);
    harness.click_label("Sort commands: A to Z");
    harness.run_steps(3);
    harness.audit_shot("sort-palette");
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(3);
    assert!(harness.state().palette.open, "Esc closed only the menu");
    assert!(harness.label_is_focused("Search commands"));
    harness.click_label("Sort commands: A to Z");
    harness.run_steps(3);
    harness.click_label("Z to A");
    harness.run_steps(3);
    let labels = labels_of(harness.state());
    let mut sorted = labels.clone();
    sorted.sort_by_key(|label| std::cmp::Reverse(label.to_lowercase()));
    assert_eq!(labels, sorted);
    assert_eq!(
        labels.first(),
        Some(&"Open YAML Macro Builder"),
        "{labels:?}"
    );
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    assert!(!harness.state().palette.open, "Enter picked the first");
    let center = crate::test_support::macros_view(harness.state_mut()).center;
    assert_eq!(center, crate::view::macros::MacroCenterKind::YamlBuilder);
}
