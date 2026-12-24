//! Tests of the command palette: its entries, its query and its picks.

use std::path::PathBuf;

use sqyre_domain::EntityName;

use crate::env;
use crate::test_support::{app_with_macro, fixture_app};
use crate::view::PageKind;

/// The palette lists commands A–Z with no query, adds jumps
/// with one, and leaves out every mutating command while a
/// macro runs (shell.md, lists.md).
#[test]
fn palette_rows_are_commands_then_jumps_a_to_z() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    app.palette_query.clear();
    app.recompute_palette_rows();
    let labels: Vec<&str> = app
        .palette_filtered
        .iter()
        .map(|&index| app.palette_entries[index].label.as_str())
        .collect();
    assert!(labels.contains(&"New Macro"), "commands show: {labels:?}");
    assert!(
        !labels.contains(&"Farm"),
        "no jumps with no query: {labels:?}"
    );
    let mut sorted = labels.clone();
    sorted.sort_by_key(|label| label.to_lowercase());
    assert_eq!(labels, sorted, "listed A–Z: {labels:?}");
    app.palette_query = "far".into();
    app.recompute_palette_rows();
    let labels: Vec<&str> = app
        .palette_filtered
        .iter()
        .map(|&index| app.palette_entries[index].label.as_str())
        .collect();
    assert!(labels.contains(&"Farm"), "the jump appears: {labels:?}");
    let job = app.core.platform.jobs.spawn(|| ());
    app.running = Some(job);
    app.rebuild_palette();
    assert!(
        !app.palette_entries
            .iter()
            .any(|entry| entry.label == "New Macro"),
        "mutating commands leave the palette while running"
    );
    app.running = None;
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
    assert!(harness.state().palette_open, "Ctrl+K opened the palette");
    assert!(harness.has_label("Search commands"), "its search shows");
    assert!(
        harness.has_label_contains("Add Action"),
        "commands show (the first windowful)"
    );
    if env::audit_requested() {
        let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
        std::fs::create_dir_all(&kept).expect("audit dir");
        harness
            .screenshot(&kept.join("command-palette.png"))
            .expect("page renders to a screenshot");
    }
    harness.type_into_label("Search commands", "far");
    harness.run_steps(2);
    assert!(
        harness.has_label("Farm — Macro"),
        "the jump shows as a palette row"
    );
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    let state = harness.state();
    assert!(!state.palette_open, "picking closed the palette");
    assert_eq!(
        state.selected_macro,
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
    assert!(harness.state().palette_open, "Ctrl+K opened the palette");
    assert!(
        harness.label_is_focused("Search commands"),
        "its search holds focus"
    );
}

/// The toolbar opens with the brand shield at its left end,
/// on the page tabs' row and in their box; clicking it opens
/// the command palette (shell.md).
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
        brand[0] < macros[0],
        "the brand stands left of the page tabs ({brand:?} vs {macros:?})"
    );
    assert!(
        (brand[1] - macros[1]).abs() < 2.0,
        "the brand shares the tabs' row ({brand:?} vs {macros:?})"
    );
    assert!(
        ((brand[3] - brand[1]) - (macros[3] - macros[1])).abs() < 2.0,
        "the brand fills the one button box ({brand:?} vs {macros:?})"
    );
    harness.click_button_label("Sqyre");
    harness.run_steps(4);
    assert!(harness.state().palette_open, "the brand opened the palette");
    assert!(harness.has_label("Search commands"), "its search shows");
    // While a macro runs, the shield's S animates: frames keep
    // coming at the spinner's pace instead of the window going idle.
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);
    assert!(!harness.state().palette_open, "Esc closed the palette");
    // A run job parked until released below, so the run (and
    // the brand's animation) survives the frames that follow.
    let (released_tx, released_rx) = std::sync::mpsc::channel::<()>();
    let job = harness.state().core.platform.jobs.spawn(move || {
        let _ = released_rx.recv();
    });
    let state = harness.state_mut();
    state.running = Some(job);
    state.running_macro = Some(EntityName::new("Farm"));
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
