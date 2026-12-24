//! Tests of the Variables view: the declared variable's draft, and warnings about

use sqyre_domain::{kind, ActionKind, EntityName};
use sqyre_persist::Op;
use sqyre_ui::{App, Command, Intent, Path, Segment};

use crate::test_support::assert_refused_save_keeps_edits;
use crate::test_support::{app_with_macro, fixture_app, tagged_macro};
use crate::view::macros::{variable_path, MacroCenterKind};
use crate::{env, SqyreApp};

/// A field referencing a variable the macro does not know
/// warns on the field (fields.md), and the warning never
/// blocks the save; fixing the text clears it.
#[test]
fn unknown_variable_warnings_show_on_the_field_and_never_block_save() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        tagged_macro(state, "Farm", &[]);
        state.apply(vec![Intent::Run(
            Path::root().child(Segment::Named("Set")),
            Command::New,
        )]);
        state.ensure_draft();
    }
    let action_id = harness.state().selected_action.expect("inserted");
    let value_path = Path::action(action_id)
        .child(Segment::Field("assignments"))
        .child(Segment::Index(0))
        .child(Segment::Field("value"));
    let set_value = |harness: &mut sqyre_ui::test::Harness<SqyreApp>, text: &str| {
        {
            let state = harness.state_mut();
            let draft = state.draft.get_mut().expect("draft");
            match &mut draft.value.kind {
                ActionKind::SetVariable(set) => {
                    set.assignments[0].variable_name = EntityName::<kind::Variable>::new("out");
                    set.assignments[0].value = sqyre_domain::ScalarValue::String(text.to_string());
                }
                other => panic!("expected Set Variable, got {other:?}"),
            }
            state.draft.measure();
        }
        harness.run_steps(1);
        harness
            .state_mut()
            .apply(vec![Intent::Edited(value_path.clone())]);
        harness.run_steps(2);
    };
    set_value(&mut harness, "{missing}");
    {
        let state = harness.state();
        let problems = state.core.report.problems.lock();
        assert!(
            problems.iter().any(|p| {
                p.severity == sqyre_ui::Severity::Warning
                    && p.scope == value_path
                    && p.message.contains("missing")
            }),
            "the unknown variable warns on its field: {:?}",
            problems.iter().collect::<Vec<_>>()
        );
    }
    assert!(
        !harness.rects_containing("Warning: ").is_empty(),
        "the field shows its warning mark"
    );
    // The mark stands beside the field, in its row, and says why.
    let value = harness
        .label_rects("Value")
        .into_iter()
        .max_by(|a, b| a[2].total_cmp(&b[2]))
        .expect("the value field");
    let mark = harness
        .rects_containing("Warning: ")
        .into_iter()
        .find(|mark| mark[1] < value[3] && mark[3] > value[1])
        .expect("a mark in the field's row");
    assert!(mark[0] >= value[2], "after the field: {mark:?} {value:?}");
    let before = harness.rects_containing("Warning: ").len();
    harness.hover_largest_label_containing("Warning: ");
    harness.run();
    assert!(
        harness.rects_containing("Warning: ").len() > before,
        "hovering the mark shows its tooltip"
    );
    if env::audit_requested() {
        let kept =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
        std::fs::create_dir_all(&kept).expect("audit dir");
        harness
            .screenshot(&kept.join("problem-mark-field.png"))
            .expect("page renders to a screenshot");
    }
    // Saving keeps the draft's text despite the warning.
    harness
        .state_mut()
        .apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
    harness.run_steps(2);
    {
        let state = harness.state();
        let saved = state
            .core
            .library
            .handle
            .library()
            .macros()
            .by_id(state.selected_macro.expect("macro"))
            .and_then(|(_, macro_)| macro_.root.find_by_id(action_id).cloned())
            .expect("saved action");
        match &saved.kind {
            ActionKind::SetVariable(set) => assert_eq!(
                set.assignments[0].value.as_display(),
                "{missing}",
                "the warning never blocked the save"
            ),
            other => panic!("expected Set Variable, got {other:?}"),
        }
        assert!(
            state
                .core
                .report
                .problems
                .lock()
                .iter()
                .any(|p| p.scope == value_path && p.message.contains("missing")),
            "the warning stays on the saved field"
        );
    }
    set_value(&mut harness, "plain text");
    assert!(
        harness
            .state()
            .core
            .report
            .problems
            .lock()
            .iter()
            .all(|p| p.scope != value_path),
        "fixing the text clears the warning"
    );
}

/// The Variables view: declared rows (a bad Number start marked),
/// runtime values, built-ins; editing the start to a number saves,
/// while a non-number is refused at the strip.
#[test]
fn variables_view_marks_and_gates_a_number_start() {
    use sqyre_domain::VariableType;
    use sqyre_ports::RuntimeVars as _;
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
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
    let created = Op::create::<sqyre_domain::VariableDecl>(
        sqyre_persist::InMacro {
            macro_: target,
            name: EntityName::<kind::Variable>::new("count"),
        },
        decl,
    );
    assert!(app.core.commit(vec![created], &Path::root()));
    app.refresh_derived();
    let row = &app.variable_rows[0];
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
    harness.click_label("Variables");
    harness.run_steps(2);
    assert_eq!(harness.state().macro_view, MacroCenterKind::Variables);
    assert!(
        harness.has_label_contains("count: Number"),
        "declared row shows"
    );
    assert!(
        harness.has_label_contains("count = 41"),
        "runtime row shows"
    );
    assert!(
        harness.has_label_contains("foundX") || harness.has_label_contains("CellX"),
        "built-ins show"
    );
    harness.click_label("count: Number");
    harness.run_steps(2);
    let state = harness.state_mut();
    assert_eq!(state.selected_variable, Some(variable_id));
    state.ensure_var_draft();
    // A non-number start is refused at Save; fixing it saves.
    {
        let draft = state.var_draft.get_mut().expect("var draft");
        draft.value.initial_value = "xyz".to_string();
    }
    state.var_draft.measure();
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
        let draft = state.var_draft.get_mut().expect("var draft");
        draft.value.initial_value = "42".to_string();
    }
    state.var_draft.measure();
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
    harness.click_label("Variables");
    harness.run_steps(2);
    let zeta = harness.rects_containing("zeta =");
    let alpha = harness.rects_containing("alpha =");
    let mid = harness.rects_containing("mid =");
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
    let macro_id = app.macro_names[0].0;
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
    harness.click_label("Variables");
    harness.run_steps(2);
    assert_eq!(harness.state().macro_view, MacroCenterKind::Variables);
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
        state.selected_variable.is_some(),
        "the declared row selected the variable"
    );
    let draft = state.var_draft.get().expect("variable draft");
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

/// A Built-in row reads `name — description` (shell.md).
#[test]
fn builtin_rows_read_name_dash_description() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Variables");
    harness.run_steps(2);
    assert!(
        harness.has_label("StackMax — Max stack depth for the matched image (Image Search)"),
        "the built-in row reads name, dash, description"
    );
    assert!(
        harness.has_label("monitor1Width — Display width in pixels (set at macro start)"),
        "monitor built-ins read the same way"
    );
}

#[test]
fn a_refused_save_keeps_the_variable_edits() {
    let (mut app, _dir, farm, _) = app_with_macro();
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
    let count = app.variable_rows[0].id;
    app.selected_variable = Some(count);
    app.macro_view = MacroCenterKind::Variables;
    app.ensure_var_draft();
    app.var_draft.get_mut().expect("draft").value.initial_value = "5".to_string();
    app.var_draft.measure();
    assert_refused_save_keeps_edits(&mut app, &variable_path(count), |app| {
        let draft = app.var_draft.get().expect("draft");
        (app.var_draft.is_dirty(), draft.value.initial_value == "5")
    });
}
