//! Tests of the Variables view: the declared variables and the selected one's draft.

use sqyre_domain::{kind, EntityName};
use sqyre_persist::{DataDir, Op};
use sqyre_ui::{App, Command, Intent, Path};

use crate::test_support::assert_refused_save_keeps_edits;
use crate::test_support::{app_with_macro, first_macro, fixture_app, tagged_macro};
use crate::view::macros::{variable_path, MacroCenterKind};
use crate::SqyreApp;

/// The Variables view: declared rows (a bad Number start marked),
/// runtime values, built-ins; editing the start to a number saves,
/// while a non-number is refused at the strip.
#[test]
fn variables_view_marks_and_gates_a_number_start() {
    use sqyre_domain::VariableType;
    use sqyre_ports::RuntimeVars as _;
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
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
    let created = Op::create::<sqyre_domain::VariableDecl>(
        sqyre_persist::InMacro {
            macro_: target,
            name: EntityName::<kind::Variable>::new("count"),
        },
        decl,
    );
    assert!(app.core.commit(vec![created], &Path::root()));
    app.refresh_derived();
    let row = &app.macros.variables.open.declared[0];
    assert_eq!(row.name, "count");
    assert!(row.problem.is_some(), "a non-number Number start is marked");
    let variable_id = row.id;
    // Publish a runtime value, as a run would.
    app.core
        .platform
        .shared
        .live_vars
        .publish(&[(EntityName::<kind::Variable>::new("count"), "41".to_string())]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("Variables");
    harness.run_steps(2);
    assert_eq!(harness.state().macros.center, MacroCenterKind::Variables);
    assert!(
        harness.has_label_contains("count: Number"),
        "declared row shows"
    );
    assert!(
        harness.has_label("count") && harness.has_label("= 41"),
        "runtime row shows"
    );
    assert!(
        harness.has_label_contains("foundX") || harness.has_label_contains("CellX"),
        "built-ins show"
    );
    harness.click_label("count: Number");
    harness.run_steps(2);
    let state = harness.state_mut();
    assert_eq!(state.macros.variables.open.selected, Some(variable_id));
    state.macros.variables.sync_form(&state.core, true);
    // A non-number start is refused at Save; fixing it saves.
    {
        let draft = state
            .macros
            .variables
            .open
            .draft
            .get_mut()
            .expect("var draft");
        draft.value.initial_value = "xyz".to_string();
    }
    state.macros.variables.open.draft.measure();
    state.apply(vec![Intent::Run(variable_path(variable_id), Command::Save)]);
    let saved = state
        .core
        .library
        .handle
        .library()
        .macros()
        .by_id(macro_id)
        .expect("macro")
        .1
        .variable_decls
        .by_id(variable_id)
        .map(|(_, decl)| decl.initial_value.clone());
    assert_eq!(
        saved.as_deref(),
        Some("abc"),
        "refused save kept the stored value"
    );
    {
        let draft = state
            .macros
            .variables
            .open
            .draft
            .get_mut()
            .expect("var draft");
        draft.value.initial_value = "42".to_string();
    }
    state.macros.variables.open.draft.measure();
    state.apply(vec![Intent::Run(variable_path(variable_id), Command::Save)]);
    let saved = state
        .core
        .library
        .handle
        .library()
        .macros()
        .by_id(macro_id)
        .expect("macro")
        .1
        .variable_decls
        .by_id(variable_id)
        .map(|(_, decl)| decl.initial_value.clone());
    assert_eq!(saved.as_deref(), Some("42"), "fixed start saved");
}

/// A list with its own order keeps it: runtime variables show
/// in snapshot order, not name order (lists.md).
#[test]
fn runtime_variables_keep_their_snapshot_order() {
    use sqyre_ports::RuntimeVars as _;
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    app.core.platform.shared.live_vars.publish(&[
        (EntityName::<kind::Variable>::new("zeta"), "1".to_string()),
        (EntityName::<kind::Variable>::new("alpha"), "2".to_string()),
        (EntityName::<kind::Variable>::new("mid"), "3".to_string()),
    ]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("Variables");
    harness.run_steps(2);
    let zeta = harness.rects_containing("zeta");
    let alpha = harness.rects_containing("alpha");
    let mid = harness.rects_containing("mid");
    assert_eq!(zeta.len(), 1, "zeta row renders");
    assert_eq!(alpha.len(), 1, "alpha row renders");
    assert_eq!(mid.len(), 1, "mid row renders");
    assert!(
        zeta[0][1] < alpha[0][1] && alpha[0][1] < mid[0][1],
        "snapshot order kept, not A-Z ({zeta:?} {alpha:?} {mid:?})"
    );
}

/// Selecting a declared variable edits it on the right
/// (shell.md): before the pick the right panel asks for a
/// selection; after it, the variable's form shows instead.
#[test]
fn a_declared_variables_form_shows_on_the_right() {
    use sqyre_domain::VariableType;
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    let macro_id = first_macro(&app);
    let target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Macro>(macro_id)
        .expect("target");
    let decl = sqyre_domain::VariableDecl {
        type_: VariableType::Text,
        initial_value: "3".to_string(),
        ..sqyre_domain::VariableDecl::default()
    };
    let created = Op::create::<sqyre_domain::VariableDecl>(
        sqyre_persist::InMacro {
            macro_: target,
            name: EntityName::<kind::Variable>::new("count"),
        },
        decl,
    );
    assert!(app.core.commit(vec![created], &Path::root()));
    app.refresh_derived();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("Variables");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    assert_eq!(harness.state().macros.center, MacroCenterKind::Variables);
    assert!(
        harness.has_label("Select a variable"),
        "the right panel waits for a selection"
    );
    assert!(
        harness.rects_containing("Initial value").is_empty(),
        "no variable form yet"
    );
    harness.click_label("count: Text");
    harness.run_steps(2);
    let state = harness.state();
    assert!(
        state.macros.variables.open.selected.is_some(),
        "the declared row selected the variable"
    );
    let draft = state
        .macros
        .variables
        .open
        .draft
        .get()
        .expect("variable draft");
    assert_eq!(
        draft.value.initial_value, "3",
        "the form edits the declaration"
    );
    assert!(
        !harness.has_label("Select a variable"),
        "the form replaced the prompt"
    );
    assert!(
        !harness.rects_containing("Initial value").is_empty(),
        "the variable's form shows on the right"
    );
}

/// Empty space of the declared list unselects the variable (`lists.md`).
#[test]
fn a_click_on_empty_space_unselects_the_variable() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    let macro_id = first_macro(&app);
    app.macros.select_macro(&app.core, macro_id);
    crate::test_support::commit_variable(&mut app, macro_id, "count");
    app.refresh_derived();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("Variables");
    harness.run_steps(2);
    harness.click_label("count: Auto");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    assert!(harness.state().macros.variables.open.selected.is_some());
    crate::test_support::use_middle(&mut harness);
    let [_, top, right, bottom] = harness.label_rect("count: Auto").expect("the row");
    harness.click_at([right + 40.0, (top + bottom) / 2.0]);
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    assert_eq!(harness.state().macros.variables.open.selected, None);
    assert!(harness.has_label("Select a variable"));
}

/// A Built-in row reads `name — description` (shell.md).
#[test]
fn builtin_rows_read_name_dash_description() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("Variables");
    harness.run_steps(2);
    assert!(
        harness.has_label("StackMax")
            && harness.has_label("— Max stack depth for the matched image (Image Search)"),
        "the built-in row reads name, dash, description"
    );
    assert!(
        harness.has_label("monitor1Width")
            && harness.has_label("— Display width in pixels (set at macro start)"),
        "monitor built-ins read the same way"
    );
}

#[test]
fn a_refused_save_keeps_the_variable_edits() {
    let (mut app, _dir, farm, _) = app_with_macro();
    crate::test_support::open_form(&mut app);
    let library = app.core.library.handle.library();
    let macro_ = library.target::<kind::Macro>(farm).expect("Farm");
    let op = Op::create::<sqyre_domain::VariableDecl>(
        sqyre_persist::InMacro {
            macro_,
            name: EntityName::<kind::Variable>::new("count"),
        },
        sqyre_domain::VariableDecl::default(),
    );
    assert!(app.core.commit(vec![op], &Path::root()));
    app.refresh_derived();
    let count = app.macros.variables.open.declared[0].id;
    app.macros.variables.select(count);
    app.macros.center = MacroCenterKind::Variables;
    app.macros.variables.sync_form(&app.core, true);
    app.macros
        .variables
        .open
        .draft
        .get_mut()
        .expect("draft")
        .value
        .initial_value = "5".to_string();
    app.macros.variables.open.draft.measure();
    assert_refused_save_keeps_edits(&mut app, &variable_path(count), |app| {
        let draft = app.macros.variables.open.draft.get().expect("draft");
        (
            app.macros.variables.open.draft.is_dirty(),
            draft.value.initial_value == "5",
        )
    });
}

/// Nothing of the macro selected before stays (`shell.md`), its variable
/// included, when the one picked next does not load.
#[test]
fn picking_a_macro_that_does_not_load_leaves_the_variable_of_the_last_one() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    data.create().expect("data dir");
    let broken = "macros:\n  Bad:\n    root: { type: not_a_real_action }\nprograms: {}\n";
    std::fs::write(data.db_file(), broken).expect("db");
    let mut app = SqyreApp::load_headless(&data).expect("app loads");
    tagged_macro(&mut app, "Farm", &[]);
    let library = app.core.library.handle.library();
    let macro_ = library.target::<kind::Macro>(first_macro(&app));
    let created = Op::create::<sqyre_domain::VariableDecl>(
        sqyre_persist::InMacro {
            macro_: macro_.expect("Farm"),
            name: EntityName::<kind::Variable>::new("count"),
        },
        sqyre_domain::VariableDecl::default(),
    );
    assert!(app.core.commit(vec![created], &Path::root()));
    app.refresh_derived();

    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("Variables");
    harness.run_steps(2);
    harness.click_label("count: Auto");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    assert!(
        !harness.rects_containing("Initial value").is_empty(),
        "count's form shows"
    );
    crate::test_support::show_list(&mut harness);
    harness.click_label("Bad");
    harness.run_steps(2);
    let selected = harness.state().macros.selected_broken();
    assert_eq!(selected.map(EntityName::as_str), Some("Bad"));
    crate::test_support::show_list(&mut harness);
    harness.click_label("Variables");
    harness.run_steps(2);
    assert_eq!(harness.state().macros.center, MacroCenterKind::Variables);
    assert!(!harness.has_label("count: Auto"), "Bad lists no variables");
    assert!(
        harness.rects_containing("Initial value").is_empty(),
        "with Bad selected, the form of Farm's variable still shows"
    );
}
