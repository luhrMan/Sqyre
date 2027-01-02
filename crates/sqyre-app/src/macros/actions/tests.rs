//! Tests of the action tree and the selected action's form.

use sqyre_domain::{
    kind, Action, ActionKind, ActionType, EntityId, EntityName, ImageSearch, MacroMeta,
};
use sqyre_persist::Op;
use sqyre_ui::{App, Command, Intent, Path, Segment, Severity, TreeNode};

use super::root_in;
use crate::macros::MacroEdits;
use crate::settings::action_defaults::new_action;
use crate::test_support::{
    app_with_macro, assert_refused_save_keeps_edits, first_macro, fixture_app, insert_action,
    macros_view, tagged_macro,
};
use crate::view::macros::TreePopup;
use crate::{view, SqyreApp};

#[test]
fn editing_and_saving_an_action_is_one_commit() {
    let (mut app, _dir) = fixture_app();
    // Seed one macro with an Image Search action directly through
    // the door, as the builder will.
    let created =
        Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Farm"), MacroMeta::default());
    let scope = Path::root();
    assert!(app.core.commit(vec![created], &scope));
    app.refresh_derived();
    let macro_id = first_macro(&app);
    app.macros.selection.loaded = Some(macro_id);
    app.macros.actions.open.rows = {
        let (_, macro_) = app
            .core
            .library
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro");
        view::summary::build_tree_rows(&macro_.root)
    };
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
    // Insert an Image Search into the root loop through the door.
    let target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Macro>(macro_id)
        .expect("target");
    let _ = target;
    let action = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
        name: "Find".to_string(),
        ..Default::default()
    })));
    let insert = Op::create::<Action>(
        sqyre_persist::InTree {
            parent: sqyre_domain::TreeNodeRef::Action(root_id),
            slot: sqyre_domain::InsertSlot::Last,
        },
        action,
    );
    assert!(app.core.commit(vec![insert], &scope));
    app.refresh_derived();
    let action_id = app.macros.actions.open.rows[1].node.owner();
    app.macros.actions.open.selected = Some(TreeNode::Action(action_id));
    app.sync_forms();
    {
        let draft = app.macros.actions.open.draft.get_mut().expect("draft");
        if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
            search.blur = 42;
        }
    }
    app.macros.actions.open.draft.measure();
    assert!(app.macros.actions.open.draft.is_dirty());
    app.save_macro_edits(MacroEdits::Action);
    assert!(!app.macros.actions.open.draft.is_dirty());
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
fn large_macro_frames_from_cached_rows() {
    let (mut app, _dir) = fixture_app();
    let scope = Path::root();
    let created =
        Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Big"), MacroMeta::default());
    assert!(app.core.commit(vec![created], &scope));
    app.refresh_derived();
    let macro_id = first_macro(&app);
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
    let mut ops = Vec::new();
    for _ in 0..2000 {
        ops.push(Op::create::<Action>(
            sqyre_persist::InTree {
                parent: sqyre_domain::TreeNodeRef::Action(root_id),
                slot: sqyre_domain::InsertSlot::Last,
            },
            Action::new(ActionKind::Wait(sqyre_domain::Wait::default())),
        ));
    }
    assert!(app.core.commit(ops, &scope));
    app.refresh_derived();
    assert_eq!(app.macros.actions.open.rows.len(), 2001);
    let recomputes = app.recomputes;
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    let started = std::time::Instant::now();
    harness.run();
    harness.run();
    assert!(
        started.elapsed() < std::time::Duration::from_secs(30),
        "two frames over 2000 cached rows took {:?}",
        started.elapsed()
    );
    assert_eq!(harness.state().recomputes, recomputes);
}

/// The form's Disabled and Else checkboxes are edits like any
/// other field's: each makes the draft dirty, and Save commits it
/// (fields.md).
#[test]
fn an_actions_flags_make_its_form_dirty_and_save() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(action_id))]);
    harness.run_steps(2);
    let saved = |h: &sqyre_ui::test::Harness<SqyreApp>| {
        let state = h.state();
        state
            .core
            .library
            .handle
            .library()
            .macros()
            .by_id(state.macros.selection.loaded.expect("macro"))
            .and_then(|(_, macro_)| macro_.root.find_by_id(action_id).cloned())
            .expect("saved action")
    };
    assert!(
        !harness.state().macros.actions.open.draft.is_dirty(),
        "a fresh form is clean"
    );

    harness.click_checkbox_label("Disabled");
    harness.run_steps(2);
    assert!(
        harness.state().macros.actions.open.draft.is_dirty(),
        "Disabled is an edit"
    );
    harness.click_checkbox_label("Disabled");
    harness.run_steps(2);
    assert!(
        !harness.state().macros.actions.open.draft.is_dirty(),
        "and undoing it is clean"
    );
    harness.click_checkbox_label("Disabled");
    harness.run_steps(2);
    harness.click_button_label("Save action");
    harness.run_steps(2);
    assert!(saved(&harness).flags.disabled, "Save commits Disabled");
    assert!(
        !harness.state().macros.actions.open.draft.is_dirty(),
        "a saved form is clean"
    );

    harness.click_checkbox_label("Add else");
    harness.run_steps(2);
    assert!(
        harness.state().macros.actions.open.draft.is_dirty(),
        "Add else is an edit"
    );
    harness.click_button_label("Save action");
    harness.run_steps(2);
    assert!(saved(&harness).else_folder_visible(), "Save commits Else");
}

/// Holding a finger on an action row opens its menu, which stays when the
/// finger lifts (surfaces.md).
#[test]
fn holding_a_finger_on_an_action_opens_its_menu() {
    let (app, _dir, macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::on_phone(app);
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::macro_(macro_id))]);
    crate::test_support::hide_list(&mut harness);
    harness.run_steps(2);
    let [left, top, right, bottom] = harness.rects_containing("Find")[0];
    let row = [(left + right) / 2.0, (top + bottom) / 2.0];
    harness.finger_down(row, 1);
    assert!(!harness.has_label("Disable"), "not at once");
    harness.run_steps(5);
    assert!(harness.has_label("Disable"), "the menu is open");
    harness.finger_lifts(row);
    assert!(harness.has_label("Disable"), "and stays");
}

/// Right-clicking an action row offers Edit, Add else (while
/// its branch is hidden), Disable and Delete; the Else
/// folder's menu offers Disable but not Delete
/// (action-tree.md).
#[test]
fn tree_row_menu_adds_else_and_toggles_disabled() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(action_id))]);
    harness.run_steps(2);
    crate::test_support::hide_right(&mut harness);
    let add_else_before = harness.label_rects("Add else").len();
    harness.secondary_click_largest_label_containing("Find");
    harness.run();
    assert!(
        harness.label_rects("Add else").len() > add_else_before,
        "the menu offers Add else beside the form's label"
    );
    assert!(!harness.label_rects("Disable").is_empty(), "and Disable");
    assert!(!harness.label_rects("Delete").is_empty(), "and Delete");
    harness.click_button_label("Add else");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    assert!(
        harness
            .state()
            .macros
            .actions
            .open
            .draft
            .get()
            .expect("draft")
            .value
            .else_folder_visible(),
        "Add else enabled the branch on the draft"
    );
    harness
        .state_mut()
        .apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
    harness.run_steps(2);
    crate::test_support::hide_right(&mut harness);
    assert!(
        !harness.label_rects("Else (0)").is_empty(),
        "the Else folder row shows after saving"
    );
    harness.secondary_click_label("Else (0)");
    harness.run();
    assert!(
        !harness.label_rects("Disable").is_empty(),
        "the Else folder's menu offers Disable"
    );
    assert!(harness.label_rects("Delete").is_empty(), "but not Delete");
    harness.click_button_label("Disable");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    assert!(
        !harness
            .state()
            .macros
            .actions
            .open
            .draft
            .get()
            .expect("draft")
            .value
            .else_folder_visible(),
        "the folder menu hid the branch again"
    );
    harness
        .state_mut()
        .apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
    harness.run_steps(2);
    crate::test_support::hide_right(&mut harness);
    assert!(
        harness.label_rects("Else (0)").is_empty(),
        "the hidden branch leaves the tree"
    );
    // The action row's Disable toggles the action itself.
    harness.secondary_click_largest_label_containing("Find");
    harness.run();
    harness.click_button_label("Disable");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    assert!(
        harness
            .state()
            .macros
            .actions
            .open
            .draft
            .get()
            .expect("draft")
            .value
            .flags
            .disabled,
        "Disable marked the action disabled"
    );
}

/// Tree rows carry their fields' pills and tooltip
/// (fields.md): an unset needed point pills "(unset)" and
/// tips as "Point: (unset)"; hovering the row shows the tip.
/// A blank detection's tip carries its Wait mode line and
/// not its Blur, which only tunes it.
#[test]
fn tree_rows_carry_field_pills_and_tips() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    // The fixture's blank Image Search.
    {
        let state = harness.state();
        let row = state
            .macros
            .actions
            .open
            .rows
            .iter()
            .find(|row| row.node == TreeNode::Action(action_id))
            .expect("image search row");
        assert!(
            row.tip
                .iter()
                .flat_map(|tip| tip.lines())
                .any(|(label, value)| label == "Wait mode" && value == "instant"),
            "wait mode line in the tip: {:?}",
            row.tip
        );
        assert!(
            !row.tip
                .iter()
                .flat_map(|tip| tip.lines())
                .any(|(label, _)| label == "Blur"),
            "no blur in the tip: {:?}",
            row.tip
        );
    }
    // Insert a blank Move: its unset Point pills "(unset)".
    harness.click_label("Add action");
    harness.run_steps(1);
    harness.click_label("Mouse Move");
    harness.run_steps(2);
    let move_id = harness
        .state()
        .macros
        .actions
        .selected()
        .expect("move inserted");
    {
        let state = harness.state();
        let row = state
            .macros
            .actions
            .open
            .rows
            .iter()
            .find(|row| row.node == TreeNode::Action(move_id))
            .expect("move row");
        assert_eq!(row.pills, ["(unset)"], "the unset point pills");
        assert!(
            row.tip
                .iter()
                .flat_map(|tip| tip.lines())
                .any(|(label, value)| label == "Point" && value == "(unset)"),
            "and tips as unset: {:?}",
            row.tip
        );
    }
    let named = harness.label_rects("Point").len();
    harness.hover_largest_label_containing("Move");
    harness.run();
    assert!(
        harness.label_rects("Point").len() > named,
        "hovering the row shows its fields tip"
    );
}

/// A tree pill holding variable references paints them as
/// nested chips (fields.md): a Set whose value reads
/// "{score} + {missing}" with score declared paints its row
/// (the known chip plain, the unknown in the warning colour)
/// without disturbing the row's derived pill text.
#[test]
fn tree_pills_with_variable_references_paint_as_chips() {
    let (mut app, _dir, macro_id, _action_id) = app_with_macro();
    let target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Macro>(macro_id)
        .expect("macro target");
    let decl = sqyre_domain::VariableDecl {
        initial_value: "1".to_string(),
        ..sqyre_domain::VariableDecl::default()
    };
    let declare = Op::create::<sqyre_domain::VariableDecl>(
        sqyre_persist::InMacro {
            macro_: target,
            name: EntityName::<kind::Variable>::new("score"),
        },
        decl,
    );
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
    let set = Action::new(ActionKind::SetVariable(sqyre_domain::SetVariable {
        assignments: vec![sqyre_domain::VariableAssignment::new(
            "total",
            sqyre_domain::ScalarValue::String("{score} + {missing}".to_string()),
        )],
    }));
    let insert = Op::create::<Action>(
        sqyre_persist::InTree {
            parent: sqyre_domain::TreeNodeRef::Action(root_id),
            slot: sqyre_domain::InsertSlot::Last,
        },
        set,
    );
    assert!(app.core.commit(vec![declare, insert], &Path::root()));
    app.refresh_derived();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(3);
    crate::test_support::use_middle(&mut harness);
    let state = harness.state();
    let row = state
        .macros
        .actions
        .open
        .rows
        .iter()
        .find(|row| {
            row.pills
                .iter()
                .any(|pill| pill.contains("{score} + {missing}"))
        })
        .expect("the Set row carries the reference pill");
    assert!(
        row.pills
            .iter()
            .any(|pill| pill.contains("(unset)") || pill.contains("{score}")),
        "pill text stays the wire text: {:?}",
        row.pills
    );
    assert!(
        !harness.rects_containing("Set total").is_empty(),
        "the row painted with its chips"
    );
}

/// A reference field's picker button opens a searchable popup over
/// the form; Enter picks the option found into the draft and
/// closes it (`lists.md`).
#[test]
fn a_macro_is_picked_from_a_searchable_popup() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    {
        let state = harness.state_mut();
        tagged_macro(state, "Farm", &[]);
        tagged_macro(state, "Barn", &[]);
        state.apply(vec![Intent::Run(
            Path::root().child(Segment::Named("Run macro")),
            Command::New,
        )]);
        state.sync_forms();
    }
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    {
        let state = harness.state();
        let draft = state.macros.actions.open.draft.get().expect("draft");
        match &draft.value.kind {
            ActionKind::RunMacro(run) => {
                assert_eq!(run.macro_name.as_str(), "", "the macro field starts blank")
            }
            other => panic!("expected Run Macro, got {other:?}"),
        }
    }
    harness.open_picker("Macro");
    harness.run_steps(3);
    assert!(harness.has_label("Save action"), "the form stays");
    assert!(harness.has_label("Farm"));
    assert!(harness.label_is_focused("Search Macro"));
    harness.type_into_label("Search Macro", "brn");
    harness.run_steps(2);
    assert!(!harness.has_label("Farm"), "filtered out");
    assert!(harness.has_label("Barn"));
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    assert!(!harness.has_label("Search Macro"), "picking closed it");
    {
        let state = harness.state();
        let draft = state.macros.actions.open.draft.get().expect("draft");
        match &draft.value.kind {
            ActionKind::RunMacro(run) => {
                assert_eq!(run.macro_name.as_str(), "Barn", "the draft holds the pick")
            }
            other => panic!("expected Run Macro, got {other:?}"),
        }
    }
}

/// Typing an unfinished `{…` in a field opens its known
/// variables; picking one replaces just that token
/// (fields.md).
#[test]
fn brace_completion_replaces_just_the_token() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    let state = harness.state_mut();
    tagged_macro(state, "Farm", &[]);
    state.apply(vec![Intent::Run(
        Path::root().child(Segment::Named("Set")),
        Command::New,
    )]);
    state.sync_forms();
    let _ = state;
    crate::test_support::show_right(&mut harness);
    let state = harness.state_mut();
    state.sync_forms();
    let action_id = state.macros.actions.selected().expect("set inserted");
    {
        let draft = state.macros.actions.open.draft.get_mut().expect("draft");
        match &mut draft.value.kind {
            ActionKind::SetVariable(set) => {
                set.assignments[0].variable_name = EntityName::<kind::Variable>::new("score");
                set.assignments[0].value = sqyre_domain::ScalarValue::String("1".into());
            }
            other => panic!("expected Set Variable, got {other:?}"),
        }
        state.macros.actions.open.draft.measure();
    }
    state.apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        let draft = state
            .macros
            .actions
            .open
            .draft
            .get_mut()
            .expect("draft after save");
        match &mut draft.value.kind {
            ActionKind::SetVariable(set) => {
                set.assignments[0].value = sqyre_domain::ScalarValue::String("plus {sco".into());
            }
            other => panic!("expected Set Variable, got {other:?}"),
        }
        state.macros.actions.open.draft.measure();
    }
    harness.run_steps(2);
    assert!(
        harness.has_label("score"),
        "the unfinished token offers the known variable"
    );
    harness.click_button_label("score");
    harness.run_steps(2);
    let state = harness.state();
    let draft = state.macros.actions.open.draft.get().expect("draft");
    match &draft.value.kind {
        ActionKind::SetVariable(set) => assert_eq!(
            set.assignments[0].value.as_display(),
            "plus {score}",
            "picking replaced just the token"
        ),
        other => panic!("expected Set Variable, got {other:?}"),
    }
}

/// Suggestion keys (lists.md, fields.md): with the menu
/// open, ↑/↓ move its highlight wrapping at both ends and
/// Enter picks the highlighted name, replacing just the
/// token.
#[test]
fn brace_completion_arrows_wrap_and_enter_picks() {
    let (mut app, _dir) = fixture_app();
    crate::test_support::open_form(&mut app);
    tagged_macro(&mut app, "Farm", &[]);
    let macro_id = first_macro(&app);
    let target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Macro>(macro_id)
        .expect("macro target");
    for name in ["score", "scone"] {
        let decl = sqyre_domain::VariableDecl {
            initial_value: "1".to_string(),
            ..sqyre_domain::VariableDecl::default()
        };
        let created = Op::create::<sqyre_domain::VariableDecl>(
            sqyre_persist::InMacro {
                macro_: target,
                name: EntityName::<kind::Variable>::new(name),
            },
            decl,
        );
        assert!(app.core.commit(vec![created], &Path::root()));
    }
    app.refresh_derived();
    app.apply(vec![Intent::Run(
        Path::root().child(Segment::Named("Set")),
        Command::New,
    )]);
    app.sync_forms();
    {
        let draft = app.macros.actions.open.draft.get_mut().expect("draft");
        match &mut draft.value.kind {
            ActionKind::SetVariable(set) => {
                set.assignments[0].value = sqyre_domain::ScalarValue::String("plus {sco".into());
            }
            other => panic!("expected Set Variable, got {other:?}"),
        }
        app.macros.actions.open.draft.measure();
    }
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(3);
    crate::test_support::use_middle(&mut harness);
    assert!(harness.has_label("score"), "the menu offers score");
    assert!(harness.has_label("scone"), "and scone");
    // Highlight starts on the first offer (scone, name order):
    // down to score, down wraps back to scone, up wraps to
    // score again; Enter picks it.
    for key in [
        sqyre_ui::test::TestKey::ArrowDown,
        sqyre_ui::test::TestKey::ArrowDown,
        sqyre_ui::test::TestKey::ArrowUp,
    ] {
        harness.press_test_key(key);
        harness.run_steps(2);
    }
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    let state = harness.state();
    let draft = state.macros.actions.open.draft.get().expect("draft");
    match &draft.value.kind {
        ActionKind::SetVariable(set) => assert_eq!(
            set.assignments[0].value.as_display(),
            "plus {score}",
            "Enter picked the wrapped-to suggestion"
        ),
        other => panic!("expected Set Variable, got {other:?}"),
    }
}

/// A case-only change is a change: dirty is measured over wire bytes.
#[test]
fn a_case_only_edit_is_dirty() {
    let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
    {
        let draft = app.macros.actions.open.draft.get_mut().expect("draft");
        if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
            search.name = "find".to_string();
        }
    }
    app.macros.actions.open.draft.measure();
    assert!(
        app.macros.actions.open.draft.is_dirty(),
        "case-only rename counts"
    );
}

/// The library changes under an open draft: the draft rebases onto
/// the new base, keeps its edits, and says so once.
#[test]
fn a_draft_rebases_when_its_action_changed_elsewhere() {
    let (mut app, _dir, _macro_id, action_id) = app_with_macro();
    {
        let draft = app.macros.actions.open.draft.get_mut().expect("draft");
        if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
            search.blur = 99;
        }
    }
    app.macros.actions.open.draft.measure();
    // Commit a different blur through the door, as another change would.
    let scope = Path::root();
    let target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Action>(action_id)
        .expect("target");
    let mut other = app
        .core
        .library
        .handle
        .library()
        .draft::<Action>(target)
        .expect("draft");
    if let ActionKind::ImageSearch(search) = &mut other.value.kind {
        search.blur = 7;
    }
    assert!(app.core.commit(vec![Op::update(other)], &scope));
    app.refresh_derived();
    let draft = app.macros.actions.open.draft.get().expect("draft kept");
    match &draft.value.kind {
        ActionKind::ImageSearch(search) => assert_eq!(search.blur, 99, "edits kept"),
        other => panic!("expected ImageSearch, got {other:?}"),
    }
    let set_blur = |app: &mut SqyreApp, blur| {
        match &mut app
            .macros
            .actions
            .open
            .draft
            .get_mut()
            .expect("draft")
            .value
            .kind
        {
            ActionKind::ImageSearch(search) => search.blur = blur,
            other => panic!("expected ImageSearch, got {other:?}"),
        }
        app.macros.actions.open.draft.measure();
    };
    set_blur(&mut app, 7);
    assert!(
        !app.macros.actions.open.draft.is_dirty(),
        "the base is the new library value"
    );
    set_blur(&mut app, 99);
    assert!(
        app.macros.actions.open.draft.is_dirty(),
        "still dirty against the new base"
    );
    let warnings: Vec<String> = app
        .core
        .report
        .problems
        .lock()
        .iter()
        .filter(|p| p.severity == Severity::Warning)
        .map(|p| p.message.clone())
        .collect();
    assert!(
        warnings.iter().any(|m| m.contains("changed elsewhere")),
        "{warnings:?}"
    );
}

/// Keyboard move: Run(path + move-up, Move) swaps adjacent siblings
/// through the same commit door as a drag.
#[test]
fn keyboard_move_swaps_adjacent_actions() {
    let (mut app, _dir, macro_id, _first_id) = app_with_macro();
    // Add a second named Image Search after the first.
    let scope = Path::root();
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
    let second = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
        name: "Second".to_string(),
        ..Default::default()
    })));
    let insert = Op::create::<Action>(
        sqyre_persist::InTree {
            parent: sqyre_domain::TreeNodeRef::Action(root_id),
            slot: sqyre_domain::InsertSlot::Last,
        },
        second,
    );
    assert!(app.core.commit(vec![insert], &scope));
    app.refresh_derived();
    let second_id = app.macros.actions.open.rows[2].node.owner();
    let labels_before: Vec<&str> = app
        .macros
        .actions
        .open
        .rows
        .iter()
        .map(|r| r.label.as_str())
        .collect();
    assert!(labels_before[1].contains("Find"), "{labels_before:?}");
    assert!(labels_before[2].contains("Second"), "{labels_before:?}");
    let up_path = Path::action(second_id).child(Segment::Field("move-up"));
    assert!(
        app.command_enabled(&up_path, Command::Move),
        "move-up enabled"
    );
    app.apply(vec![Intent::Run(up_path, Command::Move)]);
    let labels_after: Vec<&str> = app
        .macros
        .actions
        .open
        .rows
        .iter()
        .map(|r| r.label.as_str())
        .collect();
    assert!(labels_after[1].contains("Second"), "{labels_after:?}");
    assert!(labels_after[2].contains("Find"), "{labels_after:?}");
}

/// Tree drag-and-drop at the app layer (action-tree.md): the
/// drop's Move intent commits through the door as one step —
/// the rows and the saved tree swap, and Undo puts it back.
#[test]
fn dragging_an_action_before_another_moves_it() {
    let (mut app, _dir, macro_id, first_id) = app_with_macro();
    let scope = Path::root();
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
    let second = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
        name: "Second".to_string(),
        ..Default::default()
    })));
    let insert = Op::create::<Action>(
        sqyre_persist::InTree {
            parent: sqyre_domain::TreeNodeRef::Action(root_id),
            slot: sqyre_domain::InsertSlot::Last,
        },
        second,
    );
    assert!(app.core.commit(vec![insert], &scope));
    app.refresh_derived();
    let second_id = app.macros.actions.open.rows[2].node.owner();
    let child_ids = |app: &SqyreApp| -> Vec<EntityId<kind::Action>> {
        app.core
            .library
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .children()
            .iter()
            .map(|child| child.id)
            .collect()
    };
    assert_eq!(child_ids(&app), vec![first_id, second_id]);

    app.apply(vec![Intent::MoveActions(sqyre_ui::TreeMove {
        sources: vec![second_id],
        to: sqyre_domain::TreeNodeRef::Action(root_id),
        slot: sqyre_domain::InsertSlot::First,
    })]);
    assert_eq!(
        child_ids(&app),
        vec![second_id, first_id],
        "the drop saved the swapped order"
    );
    let labels: Vec<&str> = app
        .macros
        .actions
        .open
        .rows
        .iter()
        .map(|r| r.label.as_str())
        .collect();
    assert!(labels[1].contains("Second"), "{labels:?}");
    assert!(labels[2].contains("Find"), "{labels:?}");

    app.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
    assert_eq!(
        child_ids(&app),
        vec![first_id, second_id],
        "one undo puts the drag back"
    );
}

/// The grip at an action's right end moves it; a drag from anywhere else
/// on the tree scrolls it and changes nothing (action-tree.md).
#[test]
fn an_action_moves_by_its_grip_and_the_tree_scrolls_under_any_other_drag() {
    use sqyre_domain::ActionType::{Scroll, Wait};
    for finger in [true, false] {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        let farm = first_macro(&app);
        app.macros.select_macro(&app.core, farm);
        for index in 0..40 {
            insert_action(&mut app, if index == 10 { Scroll } else { Wait });
        }
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(3);
        crate::test_support::use_middle(&mut harness);
        // Where Scroll stands among the actions, and its grip on screen.
        let place = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
            let rows = &harness.state().macros.actions.open.rows;
            rows.iter().position(|row| row.label.starts_with("Scroll"))
        };
        let grip = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
            let row = harness.rects_containing("Scroll")[0];
            let grips = harness.label_rects("Drag to move");
            let beside = |grip: &&[f32; 4]| grip[1] < row[3] && row[1] < grip[3];
            let [left, top, right, bottom] = *grips.iter().find(beside).expect("its grip");
            [(left + right) / 2.0, (top + bottom) / 2.0]
        };
        let selected = harness.state().macros.actions.selected();
        // New actions scroll into view, so the tree starts at its end.
        let [left, _, right, _] = harness.label_rects("Drag to move")[0];
        let x = (left + right) / 2.0;
        harness.drag(finger, [x - 60.0, 300.0], [x - 60.0, 750.0]);
        // Dragged past its top, it springs back.
        harness.run_steps(10);
        let start = grip(&harness);
        harness.drag(finger, [x - 60.0, 600.0], [x - 60.0, 450.0]);
        let scrolled = grip(&harness);
        let moved = start[1] - scrolled[1];
        assert!(
            (130.0..=150.0).contains(&moved),
            "finger {finger}: by {moved}"
        );
        assert_eq!(place(&harness), Some(11), "no action moved");
        assert_eq!(harness.state().macros.actions.selected(), selected);

        harness.drag(finger, scrolled, [x, scrolled[1] + 100.0]);
        let landed = place(&harness).expect("still in the tree");
        assert!((13..=16).contains(&landed), "it moved down: {landed}");
        let now = grip(&harness)[1] - scrolled[1];
        assert!((60.0..=130.0).contains(&now), "and the tree stayed: {now}");
    }
}

/// A left click on an action's name selects it, like one beside
/// it (`action-tree.md`).
#[test]
fn clicking_an_actions_name_selects_it() {
    let (mut app, _dir, _macro_id, action_id) = app_with_macro();
    app.macros.actions.open.selected = None;
    app.macros.actions.open.draft.clear();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness.pointer_click_largest_label_containing("Find");
    harness.run_steps(6);
    assert_eq!(harness.state().macros.actions.selected(), Some(action_id));
    assert!(harness.has_label("Save action"), "its form shows");
    let root = harness.state().macros.actions.open.rows[0].label.clone();
    assert!(!harness.has_label(&root), "the root is not a row");
}

/// Empty space of the tree unselects the action; the macro stays
/// (`action-tree.md`).
#[test]
fn a_click_on_empty_space_unselects_the_action() {
    let (mut app, _dir, _macro_id, action_id) = app_with_macro();
    app.apply(vec![Intent::Select(Path::action(action_id))]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1400.0, 900.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    crate::test_support::show_right(&mut harness);
    assert_eq!(harness.state().macros.actions.selected(), Some(action_id));
    crate::test_support::use_middle(&mut harness);
    harness.click_at(under_the_rows(&harness));
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    assert_eq!(harness.state().macros.actions.selected(), None);
    assert!(harness.has_label("Select an action"));
    assert!(
        harness.state().macros.selected().is_some(),
        "the macro stays"
    );
}

/// Alt+ArrowDown in the tree moves the selected action beside its
/// sibling through Command::Move, end to end.
#[test]
fn alt_arrow_moves_the_selected_action() {
    let (mut app, _dir, macro_id, first_id) = app_with_macro();
    let scope = Path::root();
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
    let second = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
        name: "Second".to_string(),
        ..Default::default()
    })));
    let insert = Op::create::<Action>(
        sqyre_persist::InTree {
            parent: sqyre_domain::TreeNodeRef::Action(root_id),
            slot: sqyre_domain::InsertSlot::Last,
        },
        second,
    );
    assert!(app.core.commit(vec![insert], &scope));
    app.refresh_derived();
    app.macros.selection.loaded = Some(macro_id);
    app.macros.actions.open.selected = Some(TreeNode::Action(first_id));
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness.alt_arrow(true);
    harness.run_steps(2);
    let state = harness.state();
    let labels: Vec<&str> = state
        .macros
        .actions
        .open
        .rows
        .iter()
        .map(|r| r.label.as_str())
        .collect();
    assert!(labels[1].contains("Second"), "moved down: {labels:?}");
    assert!(labels[2].contains("Find"), "moved down: {labels:?}");
}

/// Typing and Enter in Add action add the type found (`action-tree.md`).
#[test]
fn add_action_is_searched_and_added_from_by_keyboard() {
    for (name, size) in [("normal", [1200.0, 800.0]), ("small", [640.0, 420.0])] {
        let (app, _dir, _, _) = app_with_macro();
        let mut harness = sqyre_ui::test::Harness::with_size(app, size);
        harness.run_steps(2);
        crate::test_support::use_middle(&mut harness);
        harness.click_button_label("Add action");
        harness.run_steps(4);
        assert!(harness.label_is_focused("Search action types"));
        harness.audit_shot(&format!("add-action-{name}"));
        harness.type_into_label("Search action types", "scr");
        harness.run_steps(2);
        harness.press_test_key(sqyre_ui::test::TestKey::Enter);
        harness.run_steps(3);
        crate::test_support::show_right(&mut harness);
        let state = harness.state();
        assert_eq!(state.macros.popup, None, "the pick closed it");
        let added = crate::test_support::form_action(state);
        assert_eq!(added.action_type(), ActionType::Scroll);
    }
}

/// The input family through the Add Action picker: insert a Mouse
/// Move after the selection, point it, and save it as one commit.
#[test]
fn add_action_picker_inserts_a_mouse_move_and_saves_it() {
    let (app, _dir, macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Add action");
    harness.run_steps(1);
    harness.click_label("Mouse Move");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    let state = harness.state();
    let labels: Vec<&str> = state
        .macros
        .actions
        .open
        .rows
        .iter()
        .map(|r| r.label.as_str())
        .collect();
    assert!(labels[1].contains("Find"), "{labels:?}");
    assert!(labels[2].contains("Move"), "{labels:?}");
    let move_id = state
        .macros
        .actions
        .selected()
        .expect("new action selected");
    {
        let state = harness.state_mut();
        let draft = state
            .macros
            .actions
            .open
            .draft
            .get_mut()
            .expect("move draft");
        if let ActionKind::Move(move_) = &mut draft.value.kind {
            move_.point = sqyre_domain::CoordRef::parse("General~Monitor 1 Top Left");
        } else {
            panic!("expected Move draft");
        }
        state.macros.actions.open.draft.measure();
        assert!(state.macros.actions.open.draft.is_dirty());
    }
    harness.run_steps(1);
    harness.click_label("Save action");
    harness.run_steps(2);
    let state = harness.state();
    let saved = state
        .core
        .library
        .handle
        .library()
        .macros()
        .by_id(macro_id)
        .expect("macro")
        .1
        .root
        .find_by_id(move_id)
        .expect("saved move");
    match &saved.kind {
        ActionKind::Move(move_) => {
            assert_eq!(move_.point.to_wire(), "General~Monitor 1 Top Left")
        }
        other => panic!("expected Move, got {other:?}"),
    }
}

/// The flow family: each type inserts through the picker's
/// dispatch (the same `New` intent its rows emit), selects, and
/// the last one's field edit saves as one commit.
#[test]
fn flow_actions_insert_edit_and_save() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    let macro_id = first_macro(&app);
    type KindCheck = fn(&ActionKind) -> bool;
    let cases: [(&str, KindCheck); 8] = [
        ("Wait", |k| matches!(k, ActionKind::Wait(_))),
        ("Prompt", |k| matches!(k, ActionKind::Prompt(_))),
        ("Break / Continue", |k| matches!(k, ActionKind::LoopJump(_))),
        ("Set", |k| matches!(k, ActionKind::SetVariable(_))),
        ("Save to", |k| matches!(k, ActionKind::SaveVariable(_))),
        ("Loop", |k| matches!(k, ActionKind::Loop(_))),
        ("If", |k| matches!(k, ActionKind::Conditional(_))),
        ("Run macro", |k| matches!(k, ActionKind::RunMacro(_))),
    ];
    for (label, want) in cases {
        let path = Path::root().child(Segment::Named(label));
        app.apply(vec![Intent::Run(path, Command::New)]);
        app.sync_forms();
        let draft = app.macros.actions.open.draft.get().expect("inserted draft");
        assert!(
            want(&draft.value.kind),
            "{label} inserted, got {:?}",
            draft.value.kind
        );
    }
    // The last inserted (Run Macro) edits and saves as one commit.
    let action_id = app.macros.actions.selected().expect("run macro selected");
    {
        let draft = app.macros.actions.open.draft.get_mut().expect("draft");
        if let ActionKind::RunMacro(run) = &mut draft.value.kind {
            run.macro_name = EntityName::<kind::Macro>::new("Farm");
        }
    }
    app.macros.actions.open.draft.measure();
    assert!(app.macros.actions.open.draft.is_dirty());
    app.apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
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
        .expect("saved run macro");
    assert!(matches!(&saved.kind, ActionKind::RunMacro(run) if run.macro_name.as_str() == "Farm"));
}

/// The detection family beyond the slice's Image Search: OCR and
/// Find Pixel insert through the picker dispatch and save edits.
#[test]
fn detection_actions_insert_edit_and_save() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    let macro_id = first_macro(&app);
    type KindCheck = fn(&ActionKind) -> bool;
    let cases: [(&str, KindCheck); 2] = [
        ("OCR", |k| matches!(k, ActionKind::Ocr(_))),
        ("Find pixel", |k| matches!(k, ActionKind::FindPixel(_))),
    ];
    for (label, want) in cases {
        let path = Path::root().child(Segment::Named(label));
        app.apply(vec![Intent::Run(path, Command::New)]);
        app.sync_forms();
        let draft = app.macros.actions.open.draft.get().expect("inserted draft");
        assert!(want(&draft.value.kind), "{label} inserted");
    }
    // The last inserted was Find Pixel; add OCR again for the edit
    // round-trip on its name field.
    let path = Path::root().child(Segment::Named("OCR"));
    app.apply(vec![Intent::Run(path, Command::New)]);
    app.sync_forms();
    let action_id = app.macros.actions.selected().expect("ocr selected");
    {
        let draft = app.macros.actions.open.draft.get_mut().expect("draft");
        if let ActionKind::Ocr(ocr) = &mut draft.value.kind {
            ocr.name = "Read".to_string();
        }
    }
    app.macros.actions.open.draft.measure();
    app.apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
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
        .expect("saved ocr");
    assert!(matches!(&saved.kind, ActionKind::Ocr(ocr) if ocr.name == "Read"));
}

/// The iteration family: ForEachRow, ForEachCell, NavigateSelect
/// and NavigateKey insert through the picker dispatch and save.
#[test]
fn iteration_actions_insert_edit_and_save() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    let macro_id = first_macro(&app);
    type KindCheck = fn(&ActionKind) -> bool;
    let cases: [(&str, KindCheck); 4] = [
        ("For each row", |k| matches!(k, ActionKind::ForEachRow(_))),
        ("For each cell", |k| matches!(k, ActionKind::ForEachCell(_))),
        ("Navigate Select", |k| {
            matches!(k, ActionKind::NavigateSelect(_))
        }),
        ("Nav Key", |k| matches!(k, ActionKind::NavigateKey(_))),
    ];
    for (label, want) in cases {
        let path = Path::root().child(Segment::Named(label));
        app.apply(vec![Intent::Run(path, Command::New)]);
        app.sync_forms();
        let draft = app.macros.actions.open.draft.get().expect("inserted draft");
        assert!(want(&draft.value.kind), "{label} inserted");
    }
    // Edit round-trip on a fresh Navigate Key's chord.
    let path = Path::root().child(Segment::Named("Nav Key"));
    app.apply(vec![Intent::Run(path, Command::New)]);
    app.sync_forms();
    let action_id = app.macros.actions.selected().expect("navkey selected");
    {
        let draft = app.macros.actions.open.draft.get_mut().expect("draft");
        if let ActionKind::NavigateKey(key) = &mut draft.value.kind {
            key.chord = vec![sqyre_domain::Key::Esc];
        }
    }
    app.macros.actions.open.draft.measure();
    app.apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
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
        .expect("saved navkey");
    assert!(
        matches!(&saved.kind, ActionKind::NavigateKey(key) if key.chord == [sqyre_domain::Key::Esc]),
        "saved kind: {:?}",
        saved.kind
    );
}

/// Enter saves a dirty form (surfaces.md): with no field
/// holding the keyboard it takes the strip's Save; while a
/// field of the form holds the keyboard Enter stays the field's
/// and nothing saves.
#[test]
fn enter_saves_a_dirty_form_when_no_field_holds_the_keyboard() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(action_id))]);
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    let saved_blur = |h: &sqyre_ui::test::Harness<SqyreApp>| {
        let state = h.state();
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
            ActionKind::ImageSearch(search) => search.blur,
            other => panic!("expected Image Search, got {other:?}"),
        }
    };
    {
        let state = harness.state_mut();
        let draft = state.macros.actions.open.draft.get_mut().expect("draft");
        if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
            search.blur = 42;
        }
        state.macros.actions.open.draft.measure();
    }
    harness.run_steps(1);
    assert_ne!(saved_blur(&harness), 42, "dirty sits in the draft only");

    harness.type_into_text_box("Name", "x");
    harness.run_steps(1);
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    assert_ne!(
        saved_blur(&harness),
        42,
        "Enter in the focused name field saved nothing"
    );

    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    assert_eq!(
        saved_blur(&harness),
        42,
        "Enter with the keyboard free saved the form"
    );
}

/// Nested macros and a tree of nested actions with an Else.
fn nested_tree() -> (sqyre_ui::test::Harness<SqyreApp>, tempfile::TempDir) {
    let (mut app, dir, _, search) = app_with_macro();
    let wait = || Action::new(ActionKind::Wait(sqyre_domain::Wait::default()));
    let mut test = Action::new(ActionKind::Conditional(sqyre_domain::Conditional {
        name: "Bag full".to_string(),
        subactions: vec![
            Action::new(ActionKind::Loop(sqyre_domain::Loop {
                name: "Drop all".to_string(),
                subactions: vec![wait(), wait()],
                ..Default::default()
            })),
            wait(),
        ],
        ..Default::default()
    }));
    test.enable_else_folder();
    test.else_children_mut()
        .expect("an If has one")
        .push(wait());
    for action in [test, Action::new(ActionKind::Move(Default::default()))] {
        let insert = Op::create::<Action>(
            sqyre_persist::InTree {
                parent: sqyre_domain::TreeNodeRef::Action(search),
                slot: sqyre_domain::InsertSlot::Last,
            },
            action,
        );
        assert!(app.core.commit(vec![insert], &Path::root()));
    }
    app.refresh_derived();
    tagged_macro(&mut app, "Barley", &["Crops"]);
    tagged_macro(&mut app, "Wheat", &["Crops/Grain"]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(3);
    crate::test_support::use_middle(&mut harness);
    (harness, dir)
}

/// The nested tree audit scene (`lists.md` nesting): each level
/// stands in from the one holding it, by the same step, and an Else
/// is level with its action (`action-tree.md`).
#[test]
fn audit_scene_nested_tree_screenshot() {
    let (mut harness, _dir) = nested_tree();
    let left = |text: &str| harness.rects_containing(text)[0][0];
    let (find, test, repeat) = (left("Image Search"), left("Bag full"), left("Drop all"));
    assert!(test > find, "the test stands in from the search");
    assert!(repeat > test, "the loop stands in from the test");
    assert_eq!(left("Else (1)"), test, "the Else is level with the test");
    harness.audit_shot("nested-tree");
}

/// The rows of a tree are light and dark in turn as they show, whatever
/// their level, and still are once a row is closed or a search hides some
/// (`lists.md`).
#[test]
fn tree_rows_are_striped_as_they_show() {
    let (mut harness, _dir) = nested_tree();
    let dark =
        |harness: &sqyre_ui::test::Harness<SqyreApp>, rows: &[&str]| harness.on_stripes(rows);
    crate::test_support::show_group(&mut harness, "Crops");
    let macros = ["Barley", "Grain (1)", "Wheat"];
    assert_eq!(dark(&harness, &macros), [true, false, true]);
    crate::test_support::hide_list(&mut harness);
    let actions = [
        "Image Search: Find",
        "If: Bag full",
        "Loop: Drop all",
        "Else (1)",
        "Move (unset)",
    ];
    assert_eq!(dark(&harness, &actions), [false, true, false, false, false]);
    // The Else's arrow, before its icon: it hides one row.
    let at = harness.label_rect("Else (1)").expect("the Else's row");
    harness.click_at([at[0] - 33.0, (at[1] + at[3]) / 2.0]);
    harness.run_steps(3);
    assert_eq!(dark(&harness, &actions), [false, true, false, false, true]);
    crate::test_support::show_list(&mut harness);
    harness.type_into_text_box("Search macros", "e");
    harness.run_steps(3);
    let found = ["Barley", "Wheat"];
    assert_eq!(dark(&harness, &found), [false, true]);
}

/// Every node of the slice form sits inside the window: a row
/// wider than the right panel grows the panel past its max and
/// egui clips the row's left edge (the Search area picker's rect
/// ran to x=1239 in a 1200-wide window).
#[test]
fn form_rows_fit_the_window() {
    let (app, _dir, _, _) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run();
    crate::test_support::use_middle(&mut harness);
    crate::test_support::show_right(&mut harness);
    for label in [
        "Name",
        "Tolerance",
        "Search area",
        "Save action",
        "Disabled",
        "Add else",
    ] {
        let rects = harness.label_rects(label);
        assert!(!rects.is_empty(), "{label} renders");
        for [x0, y0, x1, y1] in rects {
            assert!(
                x0 >= 0.0 && y0 >= 0.0 && x1 <= 1200.0 && y1 <= 800.0,
                "{label} rect [{x0}, {y0}, {x1}, {y1}] fits the window"
            );
        }
    }
}

/// Coordinate geometries derive from the library at load:
/// the seeded General search area resolves (its cell canvas
/// in the walk can draw over it).
#[test]
fn coordinate_geometries_come_from_the_library() {
    use sqyre_domain::CoordRef;

    let (app, _dir) = fixture_app();
    let coord: CoordRef<kind::SearchArea> =
        CoordRef::parse(&format!("General~{}", sqyre_domain::DEFAULT_SEARCH_AREA));
    let geometry = app
        .core
        .cx
        .area_geometry(&coord)
        .expect("seeded General area has geometry");
    assert!(geometry.rect.2 > geometry.rect.0, "rect has width");
    assert!(geometry.rect.3 > geometry.rect.1, "rect has height");
    assert!(geometry.on.monitor_size.0 > 0 && geometry.on.monitor_size.1 > 0);
}

/// Adding an action moves on from the one being edited, once its edits
/// are answered for: the new action is not mistaken for the old one
/// changed elsewhere.
#[test]
fn adding_an_action_over_an_unsaved_draft_warns_of_nothing() {
    let (mut app, _dir, _, find) = app_with_macro();
    app.macros
        .actions
        .open
        .draft
        .get_mut()
        .expect("draft")
        .value
        .flags
        .disabled = true;
    app.macros.actions.open.draft.measure();
    app.apply(vec![Intent::Run(
        Path::root().child(Segment::Named("Set")),
        Command::New,
    )]);
    assert_eq!(app.macros.actions.selected(), Some(find), "asks first");
    crate::test_support::answer(&mut app, crate::unsaved::Answer::Discard);
    assert_ne!(
        app.macros.actions.selected(),
        Some(find),
        "the new one is selected"
    );
    assert_eq!(app.core.report.problems.lock().iter().count(), 0);
}

#[test]
fn a_refused_save_keeps_the_action_edits() {
    let (mut app, _dir, _, find) = app_with_macro();
    app.macros
        .actions
        .open
        .draft
        .get_mut()
        .expect("draft")
        .value
        .flags
        .disabled = true;
    app.macros.actions.open.draft.measure();
    assert_refused_save_keeps_edits(&mut app, &Path::action(find), |app| {
        let draft = app.macros.actions.open.draft.get().expect("draft");
        (
            app.macros.actions.open.draft.is_dirty(),
            draft.value.flags.disabled,
        )
    });
}

/// `app_with_macro` holding `names` as Image Searches, in order.
fn app_with_actions(names: &[&str]) -> (SqyreApp, tempfile::TempDir, Vec<EntityId<kind::Action>>) {
    let (mut app, dir, _macro_id, _find) = app_with_macro();
    for name in &names[1..] {
        let action = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
            name: (*name).to_string(),
            ..Default::default()
        })));
        // With nothing selected, at the macro's end.
        app.macros.select_rows(Vec::new());
        let macro_ = app.macros.selected().expect("the macro");
        let actions = &mut app.macros.actions;
        assert!(actions.insert(&mut app.core, macro_, &[], Vec::new(), vec![action]));
        app.refresh_derived();
    }
    let ids: Vec<_> = app.macros.actions.open.rows[1..]
        .iter()
        .map(|r| r.node.owner())
        .collect();
    assert_eq!(ids.len(), names.len());
    assert_eq!(names[0], "Find", "app_with_macro's own");
    app.macros.select_rows(vec![TreeNode::Action(ids[0])]);
    (app, dir, ids)
}

/// The names of the macro's actions, top to bottom.
fn names(app: &SqyreApp) -> Vec<String> {
    let root = root_in(app.core.library.handle.library(), app.macros.selected()).expect("macro");
    root.children()
        .iter()
        .map(|action| match &action.kind {
            ActionKind::ImageSearch(search) => search.name.clone(),
            other => format!("{other:?}"),
        })
        .collect()
}

#[test]
fn a_new_action_goes_right_after_the_selected_one() {
    use sqyre_domain::ActionType::{Loop, LoopJump, Move, Wait};
    let types = |app: &SqyreApp| -> Vec<_> {
        let root =
            root_in(app.core.library.handle.library(), app.macros.selected()).expect("macro");
        root.children()[1..]
            .iter()
            .map(Action::action_type)
            .collect()
    };
    let (mut app, _dir, _ids) = app_with_actions(&["Find"]);
    app.macros.select_rows(Vec::new());
    insert_action(&mut app, Wait);
    let wait = app.macros.actions.selected().expect("the new one");
    insert_action(&mut app, Loop);
    app.macros.select_rows(vec![TreeNode::Action(wait)]);
    insert_action(&mut app, Move);
    assert_eq!(types(&app), [Wait, Move, Loop]);
    insert_action(&mut app, LoopJump);
    assert_eq!(types(&app), [Wait, Move, LoopJump, Loop]);
}

#[test]
fn several_actions_are_copied_pasted_and_cut_with_the_keys() {
    use sqyre_ui::ClipboardPress::{Copy, Cut, Paste};
    let (app, _dir, ids) = app_with_actions(&["Find", "B", "C", "D"]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1400.0, 900.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness.pointer_click_largest_label_containing(": B");
    harness.run_steps(2);
    crate::test_support::hide_right(&mut harness);
    harness.command_click_largest_label_containing(": D");
    harness.run_steps(2);
    assert_eq!(
        harness.state().macros.actions.selection(),
        [ids[1], ids[3]].map(TreeNode::Action)
    );
    assert_eq!(
        harness.state().macros.actions.selected(),
        Some(ids[1]),
        "the form stays"
    );

    harness.press_clipboard(Copy);
    harness.run_steps(1);
    let mut copied = None;
    for _ in 0..3 {
        harness.run_steps(1);
        copied = copied.or(harness.copied_text());
    }
    let text = copied.expect("on the clipboard");
    harness.press_clipboard(Paste(text.clone()));
    harness.run_steps(2);
    assert_eq!(names(harness.state()), ["Find", "B", "C", "D", "B", "D"]);
    assert_eq!(
        harness.state().macros.actions.selection().len(),
        2,
        "the pasted ones"
    );

    harness.press_clipboard(Cut);
    let mut cut = None;
    for _ in 0..3 {
        harness.run_steps(1);
        cut = cut.or(harness.copied_text());
    }
    assert_eq!(names(harness.state()), ["Find", "B", "C", "D"]);
    assert_eq!(cut, Some(text), "a cut leaves them on the clipboard");
    let app = harness.state_mut();
    assert!(app.pending_delete.is_none(), "a cut does not ask");
    app.apply(vec![Intent::Run(Path::root(), Command::Undo)]);
    assert_eq!(names(app).len(), 6, "one undo brings both back");
}

/// `app_with_actions` of Find, with a Wait in its Else, then B; the Wait.
fn app_with_an_else() -> (SqyreApp, tempfile::TempDir, [EntityId<kind::Action>; 3]) {
    let (mut app, dir, ids) = app_with_actions(&["Find", "B"]);
    let add = super::RowChange::AddElse;
    let actions = &mut app.macros.actions;
    actions.change_row(&mut app.core, ids[0], add, false);
    app.refresh_derived();
    app.apply(vec![Intent::Select(TreeNode::Else(ids[0]).path())]);
    insert_action(&mut app, ActionType::Wait);
    app.refresh_derived();
    let wait = app.macros.actions.selected().expect("the new one");
    (app, dir, [ids[0], wait, ids[1]])
}

/// An Else is selected as any row is, by a click and by the arrows, with
/// its action's form beside it (`action-tree.md`).
#[test]
fn the_arrows_step_onto_an_else_and_past_it() {
    use sqyre_ui::test::TestKey::{ArrowDown, ArrowUp};
    let (app, _dir, [find, wait, b]) = app_with_an_else();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1400.0, 900.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness.pointer_click_largest_label_containing("Else (1)");
    harness.run_steps(6);
    let shown = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
        let actions = &harness.state().macros.actions;
        let form = actions.edited_action().map(|action| action.id);
        (actions.selection(), form)
    };
    let on_else = (vec![TreeNode::Else(find)], Some(find));
    assert_eq!(shown(&harness), on_else, "a click selects it");
    for (key, node) in [
        (ArrowDown, TreeNode::Action(wait)),
        (ArrowDown, TreeNode::Action(b)),
        (ArrowDown, TreeNode::Action(find)),
        (ArrowDown, TreeNode::Else(find)),
        (ArrowUp, TreeNode::Action(find)),
        (ArrowUp, TreeNode::Action(b)),
        (ArrowUp, TreeNode::Action(wait)),
        (ArrowUp, TreeNode::Else(find)),
    ] {
        harness.press_test_key(key);
        harness.run_steps(4);
        assert_eq!(shown(&harness), (vec![node], Some(node.owner())));
    }
}

/// ← closes and → opens the selected action or Else, and the selection
/// stays (`lists.md`).
#[test]
fn left_and_right_close_and_open_the_selected_row() {
    use sqyre_ui::test::TestKey::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp};
    let (app, _dir, [find, wait, _]) = app_with_an_else();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1400.0, 900.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    crate::test_support::use_middle(&mut harness);
    harness.pointer_click_largest_label_containing("Else (1)");
    harness.run_steps(6);
    let (action, on_else) = (TreeNode::Action(find), TreeNode::Else(find));
    let inside = TreeNode::Action(wait);
    // Each action's row has a grip: Find, the Wait in its Else, and B.
    for (key, node, actions, has_else) in [
        (ArrowLeft, on_else, 2, true),
        (ArrowLeft, on_else, 2, true),
        (ArrowRight, on_else, 3, true),
        (ArrowRight, on_else, 3, true),
        (ArrowDown, inside, 3, true),
        (ArrowLeft, inside, 3, true),
        (ArrowRight, inside, 3, true),
        (ArrowUp, on_else, 3, true),
        (ArrowUp, action, 3, true),
        (ArrowLeft, action, 2, false),
        (ArrowLeft, action, 2, false),
        (ArrowRight, action, 3, true),
    ] {
        harness.press_test_key(key);
        harness.run_steps(4);
        assert_eq!(harness.state().macros.actions.selection(), [node]);
        assert_eq!(harness.label_rects("Drag to move").len(), actions);
        assert_eq!(!harness.rects_containing("Else (1)").is_empty(), has_else);
    }
}

/// New actions go into a selected Else, and no key takes or moves its
/// action (`action-tree.md`).
#[test]
fn a_selected_else_takes_new_actions_and_gives_none() {
    let (mut app, _dir, [find, wait, b]) = app_with_an_else();
    let on_else = TreeNode::Else(find).path();
    app.apply(vec![Intent::Select(on_else.clone())]);
    insert_action(&mut app, ActionType::Move);
    let library = app.core.library.handle.library();
    let root = root_in(library, app.macros.selected()).expect("macro");
    let inside = root.find_by_id(find).and_then(Action::else_children);
    let types: Vec<_> = inside
        .expect("its Else")
        .iter()
        .map(Action::action_type)
        .collect();
    assert_eq!(types, [ActionType::Wait, ActionType::Move]);

    app.apply(vec![Intent::Select(on_else.clone())]);
    app.sync_forms();
    assert_eq!(app.shortcut_path(), Some(on_else.clone()));
    for command in [Command::Copy, Command::Cut, Command::Delete] {
        assert!(!app.command_enabled(&on_else, command), "{command:?}");
    }
    let down = on_else.child(Segment::Field("move-down"));
    assert!(!app.command_enabled(&down, Command::Move));
    // With others selected, those are what the keys act on.
    let rows = [
        TreeNode::Else(find),
        TreeNode::Action(wait),
        TreeNode::Action(b),
    ];
    app.apply(vec![Intent::SelectRows(rows.to_vec())]);
    app.apply(vec![Intent::Run(on_else, Command::Delete)]);
    let asked = app.pending_delete.as_ref().expect("asks").message.clone();
    assert_eq!(asked, "Delete 2 actions?");
}

/// The selection of an Else that is hidden goes to its action, whose form
/// was beside it.
#[test]
fn hiding_a_selected_else_selects_its_action() {
    let (mut app, _dir, [find, _, b]) = app_with_an_else();
    let rows = [TreeNode::Else(find), TreeNode::Action(b)];
    app.apply(vec![Intent::SelectRows(rows.to_vec())]);
    let hide = super::RowChange::HideElse;
    let actions = &mut app.macros.actions;
    actions.change_row(&mut app.core, find, hide, false);
    app.refresh_derived();
    let selection = app.macros.actions.selection();
    assert_eq!(selection, [TreeNode::Action(find)]);
}

#[test]
fn text_that_is_no_action_is_refused_and_a_misplaced_action_too() {
    let misplaced = Action::blank(sqyre_domain::ActionType::NavigateKey);
    let misplaced = sqyre_serialize::encode_actions(&[&misplaced]).expect("encodes");
    for text in ["hello", misplaced.as_str()] {
        let (mut app, _dir, _ids) = app_with_actions(&["Find", "B"]);
        app.apply(vec![Intent::Paste(text.to_string())]);
        assert_eq!(names(&app), ["Find", "B"]);
        assert!(app.core.report.problems.lock().iter().next().is_some());
    }
}

#[test]
fn selected_actions_move_and_delete_together() {
    let (mut app, _dir, ids) = app_with_actions(&["Find", "B", "C", "D"]);
    app.macros
        .select_rows(vec![TreeNode::Action(ids[2]), TreeNode::Action(ids[1])]);
    let first = Path::action(ids[2]);
    let up = first.child(Segment::Field("move-up"));
    app.apply(vec![Intent::Run(up.clone(), Command::Move)]);
    assert_eq!(names(&app), ["B", "C", "Find", "D"]);
    assert!(!app.command_enabled(&up, Command::Move), "at the top");
    app.apply(vec![Intent::Run(first.clone(), Command::Delete)]);
    let asked = app.pending_delete.as_ref().expect("asks").message.clone();
    assert_eq!(asked, "Delete 2 actions?");
    app.apply(vec![Intent::Confirm(first)]);
    assert_eq!(names(&app), ["Find", "D"]);
    // Another action's row menu acts on that action alone.
    app.macros.select_rows(vec![TreeNode::Action(ids[0])]);
    app.apply(vec![Intent::Run(Path::action(ids[3]), Command::Cut)]);
    assert_eq!(names(&app), ["Find"]);
}

/// A field referencing a variable the macro does not know
/// warns on the field (fields.md), and the warning never
/// blocks the save; fixing the text clears it.
#[test]
fn unknown_variable_warnings_show_on_the_field_and_never_block_save() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    {
        let state = harness.state_mut();
        tagged_macro(state, "Farm", &[]);
        state.apply(vec![Intent::Run(
            Path::root().child(Segment::Named("Set")),
            Command::New,
        )]);
        state.sync_forms();
    }
    crate::test_support::show_right(&mut harness);
    let action_id = harness.state().macros.actions.selected().expect("inserted");
    let value_path = Path::action(action_id)
        .child(Segment::Field("assignments"))
        .child(Segment::Index(0))
        .child(Segment::Field("value"));
    let set_value = |harness: &mut sqyre_ui::test::Harness<SqyreApp>, text: &str| {
        {
            let state = harness.state_mut();
            let draft = state.macros.actions.open.draft.get_mut().expect("draft");
            match &mut draft.value.kind {
                ActionKind::SetVariable(set) => {
                    set.assignments[0].variable_name = EntityName::<kind::Variable>::new("out");
                    set.assignments[0].value = sqyre_domain::ScalarValue::String(text.to_string());
                }
                other => panic!("expected Set Variable, got {other:?}"),
            }
            state.macros.actions.open.draft.measure();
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
    harness.hover_at([(mark[0] + mark[2]) / 2.0, (mark[1] + mark[3]) / 2.0]);
    harness.run();
    assert!(
        harness.rects_containing("Warning: ").len() > before,
        "hovering the mark shows its tooltip"
    );
    harness.audit_shot("problem-mark-field");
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
            .by_id(state.macros.selection.loaded.expect("macro"))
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
    let rows_that_warn = |harness: &mut sqyre_ui::test::Harness<SqyreApp>| {
        let rows = macros_view(harness.state_mut()).rows.iter();
        let marked = rows.filter(|row| {
            let mark = row.problem.as_ref();
            mark.is_some_and(|m| m.severity() == Severity::Warning && m.text().contains("missing"))
        });
        marked.map(|row| row.node.owner()).collect::<Vec<_>>()
    };
    assert_eq!(
        rows_that_warn(&mut harness),
        [action_id],
        "beside its field"
    );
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

/// Every action that keeps its macro from running is marked with why, and a
/// row it is under only while that is closed (`lists.md`).
#[test]
fn each_action_that_keeps_its_macro_from_running_is_marked_where_it_shows() {
    let (mut app, _dir, macro_id, _) = app_with_macro();
    let mut search = Action::blank(ActionType::Ocr);
    let then = search.children_mut().expect("then");
    then.push(Action::blank(ActionType::Wait));
    let other = search.else_children_mut().expect("else");
    other.push(Action::blank(ActionType::Move));
    let library = app.core.library.handle.library();
    let root = root_in(library, Some(macro_id)).expect("Farm").id;
    let place = sqyre_persist::InTree {
        parent: sqyre_domain::TreeNodeRef::Action(root),
        slot: sqyre_domain::InsertSlot::Last,
    };
    let insert = Op::create::<Action>(place, search);
    assert!(app.core.commit(vec![insert], &Path::root()));
    app.refresh_derived();

    let library = app.core.library.handle.library();
    assert!(matches!(library.runnable(macro_id), Some(Err(_))));
    let marks = |app: &mut SqyreApp, open: bool| -> Vec<String> {
        let rows = macros_view(app).rows.iter();
        let marks = rows.map(|row| match open {
            true => &row.problem,
            false => &row.closed_problem,
        });
        let texts = marks.map(|mark| mark.as_ref().map_or("", |mark| mark.text()));
        texts.map(str::to_string).collect()
    };
    let no_area = "Error: Image Search: set Search area";
    let no_point = "Error: Mouse Move: set Point";
    let both = format!("{no_area}\n{no_point}");
    // The root, the Image Search, then the OCR with the Mouse Move it starts
    // with, its Wait, its Else and the Mouse Move in there.
    let open = ["", no_area, "", "", "", "", no_point];
    assert_eq!(marks(&mut app, true), open);
    let closed = [&both, no_area, no_point, "", "", no_point, no_point];
    assert_eq!(marks(&mut app, false), closed);

    // Hiding the Else leaves the Mouse Move without a row.
    let ocr = macros_view(&mut app).rows[2].node.owner();
    let hide = super::RowChange::HideElse;
    let actions = &mut app.macros.actions;
    actions.change_row(&mut app.core, ocr, hide, false);
    app.refresh_derived();
    assert_eq!(marks(&mut app, true), ["", no_area, no_point, "", ""]);
}

/// What is wrong with an action itself is on its row, not on its Else row.
#[test]
fn an_else_row_does_not_take_its_own_actions_problem() {
    let (mut app, _dir, _, find) = app_with_macro();
    let add = super::RowChange::AddElse;
    let actions = &mut app.macros.actions;
    actions.change_row(&mut app.core, find, add, false);
    app.refresh_derived();
    let rows = macros_view(&mut app).rows;
    let marked = |node: TreeNode| {
        let row = rows.iter().find(|row| row.node == node).expect("a row");
        row.problem.is_some()
    };
    assert!(marked(TreeNode::Action(find)));
    assert!(!marked(TreeNode::Else(find)));
}

/// A problem marks its action's row whenever its macro shows (`lists.md`),
/// also when the settings, which hold the macro selected last, cannot be
/// saved.
#[test]
fn problem_marks_are_back_with_their_macro_when_settings_cannot_be_saved() {
    let (mut app, _dir, _, find) = app_with_macro();
    tagged_macro(&mut app, "Barn", &[]);
    app.core.report.error(Path::action(find), "bad blur");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    let marked = |harness: &mut sqyre_ui::test::Harness<SqyreApp>| {
        let mut rows = macros_view(harness.state_mut()).rows.iter();
        rows.any(|row| row.node.owner() == find && row.problem.is_some())
    };
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness.state_mut().apply(vec![]);
    harness.state().core.settings.file().write_now();
    let file = harness.state().core.library.data_dir.settings_file();
    std::fs::remove_file(&file).expect("Farm was saved as the macro selected last");
    std::fs::create_dir(&file).expect("stand a directory in the settings' place");
    harness.run_steps(2);
    assert!(marked(&mut harness), "marked to begin with");

    crate::test_support::show_list(&mut harness);
    harness.click_label("Barn");
    harness.run_steps(2);
    harness.state().core.settings.file().write_now();
    harness.run_steps(2);
    assert!(
        harness.has_label_contains("Failed to save settings"),
        "the settings cannot be saved"
    );
    assert!(!marked(&mut harness), "Barn does not have the action");
    crate::test_support::show_list(&mut harness);
    harness.click_label("Farm");
    harness.run_steps(2);
    assert!(marked(&mut harness), "Farm's action has its mark again");
}

/// Where the tree's space under its last row is, in a window 1400 wide.
fn under_the_rows(harness: &sqyre_ui::test::Harness<SqyreApp>) -> [f32; 2] {
    let foot = harness.label_rect("Record").expect("the toolbar");
    [700.0, foot[1] - 60.0]
}

/// Pick Paste in the open menu, with `text` on the clipboard.
fn pick_paste(harness: &mut sqyre_ui::test::Harness<SqyreApp>, text: &str) {
    harness.click_button_label("Paste");
    harness.run_steps(1);
    harness.press_clipboard(sqyre_ui::ClipboardPress::Paste(text.to_string()));
    harness.run_steps(2);
}

/// Copy, Cut and Paste stand side by side in every menu of the tree, in
/// that order: Cut, Paste, Copy (`action-tree.md`).
fn assert_clipboard_row(harness: &sqyre_ui::test::Harness<SqyreApp>) {
    let rects = ["Cut", "Paste", "Copy"].map(|label| harness.label_rect(label).expect(label));
    for pair in rects.windows(2) {
        assert!(pair[0][2] <= pair[1][0], "in order: {rects:?}");
        assert!((pair[0][1] - pair[1][1]).abs() < 1.0, "one row: {rects:?}");
    }
}

/// The space under the rows has a menu of its own, whose Paste and Add
/// action go to the macro's end whatever is selected (`action-tree.md`).
#[test]
fn the_space_under_the_rows_pastes_and_adds_at_the_end() {
    let (mut app, _dir, ids) = app_with_actions(&["Find", "B", "C"]);
    app.apply(vec![Intent::Select(Path::action(ids[0]))]);
    let macro_ = app.macros.selected().expect("the macro");
    let library = app.core.library.handle.library();
    let b = root_in(library, Some(macro_)).and_then(|root| root.find_by_id(ids[1]));
    let text = sqyre_serialize::encode_actions(&[b.expect("B")]).expect("encode");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1400.0, 900.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    let at = under_the_rows(&harness);
    harness.secondary_click_at(at);
    harness.run_steps(3);
    let paste = harness.label_rect("Paste").expect("the menu");
    let near = |a: f32, b: f32| (a - b).abs() < 120.0;
    assert!(
        near(paste[0], at[0]) && near(paste[1], at[1]),
        "at the pointer"
    );
    assert!(!harness.has_label("Delete"), "no row's menu");
    assert_clipboard_row(&harness);
    assert!(!harness.has_label("Edit"));
    pick_paste(&mut harness, &text);
    // Find is a branch and was selected: a paste by the keys goes into it.
    assert_eq!(names(harness.state()), ["Find", "B", "C", "B"]);
    assert!(!harness.has_label("Cut"), "the pick closed the menu");

    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(ids[0]))]);
    harness.run_steps(2);
    crate::test_support::hide_right(&mut harness);
    harness.secondary_click_at(under_the_rows(&harness));
    harness.run_steps(2);
    let add = harness.label_rects("Add action").into_iter();
    let add = add.max_by(|a, b| a[1].total_cmp(&b[1])).expect("the item");
    harness.click_at([(add[0] + add[2]) / 2.0, (add[1] + add[3]) / 2.0]);
    harness.run_steps(3);
    assert_eq!(
        harness.state().macros.popup,
        Some(TreePopup::AddActionAtEnd)
    );
    harness.click_button_label("Wait");
    harness.run_steps(2);
    let all = names(harness.state());
    assert_eq!(all.len(), 5, "at the macro's end: {all:?}");
    assert!(all[4].starts_with("Wait"), "{all:?}");
    assert_eq!(harness.state().macros.popup, None);
}

/// A tree whose rows fill the panel, scrolled to its end, still has space
/// under them for the menu, and an action drops after the last one there. A
/// tree with room under its rows does not scroll (`action-tree.md`).
#[test]
fn a_full_tree_ends_in_space_for_the_menu() {
    let (mut app, _dir, _) = app_with_actions(&["Find"]);
    app.macros.select_rows(Vec::new());
    for _ in 0..40 {
        insert_action(&mut app, ActionType::Wait);
    }
    insert_action(&mut app, ActionType::Scroll);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1400.0, 900.0]);
    harness.run_steps(3);
    crate::test_support::use_middle(&mut harness);
    let to_the_end = |harness: &mut sqyre_ui::test::Harness<SqyreApp>| {
        harness.drag(false, [700.0, 700.0], [700.0, 200.0]);
        harness.run_steps(20);
    };
    to_the_end(&mut harness);
    let last = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
        let grips = harness.label_rects("Drag to move").into_iter();
        grips.max_by(|a, b| a[1].total_cmp(&b[1])).expect("a grip")
    };
    let row = last(&harness);
    let foot = harness.label_rect("Record").expect("the toolbar")[1];
    let height = row[3] - row[1];
    assert!(foot - row[3] >= height, "a row's height: {row:?} {foot}");
    assert!(foot - row[3] < height * 3.0, "and no more: {row:?} {foot}");
    harness.secondary_click_at([700.0, row[3] + height / 2.0]);
    harness.run_steps(3);
    assert_clipboard_row(&harness);
    assert!(!harness.has_label("Edit"), "no row's menu");
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);

    // The row before the last goes after it.
    let x = (row[0] + row[2]) / 2.0;
    let before = [x, row[1] - height / 2.0];
    harness.drag(false, before, [x, row[3] - 1.0]);
    harness.run_steps(2);
    let all = names(harness.state());
    let scroll = all.iter().position(|name| name.starts_with("Scroll"));
    assert_eq!(scroll, Some(all.len() - 2), "{all:?}");

    let (app, _dir, _) = app_with_actions(&["Find", "B", "C"]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1400.0, 900.0]);
    harness.run_steps(3);
    crate::test_support::use_middle(&mut harness);
    let still = last(&harness);
    to_the_end(&mut harness);
    assert_eq!(last(&harness), still, "nothing to scroll");
}

/// On a display whose scale is not a whole number, a tree that fits its
/// panel has no vertical scrollbar at any window height (`action-tree.md`).
#[test]
fn a_tree_that_fits_has_no_scrollbar_at_a_fractional_scale() {
    for (ppp, height) in [(1.25, 420.0), (1.25, 447.3), (1.25, 480.0), (1.1, 528.0)] {
        let (app, _dir, _) = app_with_actions(&["Find", "B", "C"]);
        let mut harness = sqyre_ui::test::Harness::with_size(app, [1400.0, height]);
        harness.set_pixels_per_point(ppp);
        harness.run_steps(4);
        crate::test_support::use_middle(&mut harness);
        harness.run_steps(4);
        let bars = harness.scrollbar_rects();
        assert!(bars.is_empty(), "{height} at {ppp}: {bars:?}");
    }
}

/// A paste that does not come leaves the next one to the selection.
#[test]
fn a_menus_paste_with_nothing_on_the_clipboard_is_forgotten() {
    let (mut app, _dir, ids) = app_with_actions(&["Find", "B", "C"]);
    let library = app.core.library.handle.library();
    let macro_ = app.macros.selected();
    let c = root_in(library, macro_).and_then(|root| root.find_by_id(ids[2]));
    let text = sqyre_serialize::encode_actions(&[c.expect("C")]).expect("encode");
    app.apply(vec![Intent::Select(Path::action(ids[0]))]);
    let end = Path::macro_(macro_.expect("the macro"));
    app.apply(vec![Intent::Edited(
        end.child(Segment::Field("paste-here")),
    )]);
    app.poll();
    app.poll();
    app.apply(vec![Intent::Paste(text)]);
    assert_eq!(names(&app), ["Find", "B", "C"], "into Find, the selected");
}

/// A macro with no actions still has the menu, whose Cut and Copy have
/// nothing to act on (`action-tree.md`).
#[test]
fn an_empty_macro_has_the_menu_too() {
    let (mut app, _dir, ids) = app_with_actions(&["Find"]);
    let library = app.core.library.handle.library();
    let find = root_in(library, app.macros.selected()).and_then(|root| root.find_by_id(ids[0]));
    let text = sqyre_serialize::encode_actions(&[find.expect("Find")]).expect("encode");
    let delete = Op::delete(library.target::<kind::Action>(ids[0]).expect("Find"));
    assert!(app.core.commit(vec![delete], &Path::root()));
    app.refresh_derived();
    assert!(names(&app).is_empty());
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1400.0, 900.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    let undos = harness.label_rects("Undo").len();
    harness.secondary_click_at([700.0, 200.0]);
    harness.run_steps(2);
    assert_clipboard_row(&harness);
    assert_eq!(
        harness.label_rects("Undo").len(),
        undos + 1,
        "a step to undo"
    );
    assert_eq!(harness.label_rects("Redo").len(), 1, "none to redo");
    for label in ["Cut", "Copy"] {
        harness.hover_label(label);
        harness.run();
        assert!(harness.has_label("No action is selected"), "{label}");
    }
    pick_paste(&mut harness, &text);
    assert_eq!(names(harness.state()), ["Find"]);
}

/// While a macro runs, the menus change nothing and say why.
#[test]
fn the_trees_menus_are_off_while_a_macro_runs() {
    let (mut app, _dir, _) = app_with_actions(&["Find"]);
    let job = app.core.platform.jobs.spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(30));
    });
    app.run
        .started(sqyre_domain::EntityName::new("Farm"), None, job);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1400.0, 900.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness.secondary_click_at(under_the_rows(&harness));
    harness.run_steps(2);
    assert_eq!(harness.label_rects("Undo").len(), 1, "only the toolbar's");
    harness.hover_label("Paste");
    harness.run_steps(60);
    assert!(harness.has_label("A macro is running, or the library is read-only"));
}

/// A row's Paste goes where a new action would with that row selected,
/// selected or not (`action-tree.md`).
#[test]
fn a_rows_paste_goes_by_that_row() {
    let (mut app, _dir, ids) = app_with_actions(&["Find", "B", "C", "D"]);
    let wait = new_action(&app.core, ActionType::Wait);
    let text = sqyre_serialize::encode_actions(&[&wait]).expect("encode");
    app.apply(vec![Intent::Select(Path::action(ids[3]))]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1400.0, 900.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness.secondary_click_largest_label_containing(": B");
    harness.run_steps(2);
    assert_clipboard_row(&harness);
    pick_paste(&mut harness, &text);
    let app = harness.state();
    assert_eq!(names(app), ["Find", "B", "C", "D"], "not in B's own list");
    let root = root_in(app.core.library.handle.library(), app.macros.selected()).expect("macro");
    let b = root.find_by_id(ids[1]).expect("B");
    assert_eq!(b.children().len(), 1, "into B, a branch");
    assert_eq!(app.macros.actions.selected(), Some(b.children()[0].id));
}

/// Typing in the search over the tree leaves the actions found and those
/// that hold them, all open, and clearing it brings the rest back as it was
/// (`action-tree.md`).
#[test]
fn searching_the_tree_shows_what_it_finds() {
    let (mut harness, _dir) = nested_tree();
    let has = |harness: &sqyre_ui::test::Harness<SqyreApp>, name: &str| harness.has_label(name);
    harness.type_into_text_box("Search actions", "drop all");
    harness.run_steps(3);
    for name in ["Image Search: Find", "If: Bag full", "Loop: Drop all"] {
        assert!(has(&harness, name), "{name} shows");
    }
    for name in ["Else (1)", "Move (unset)"] {
        assert!(!has(&harness, name), "{name} is left out");
    }
    assert!(has(&harness, "Clear the search to move actions"));
    assert!(!has(&harness, "Drag to move"), "none moves");
    harness.audit_shot("tree-search");
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(3);
    assert!(has(&harness, "Else (1)") && has(&harness, "Move (unset)"));
    assert!(has(&harness, "Drag to move"));
    harness.type_into_text_box("Search actions", "zzz");
    harness.run_steps(3);
    assert!(has(&harness, "No match for \"zzz\""));
    assert!(!has(&harness, "Image Search: Find"));
}

/// No action moves while a search leaves some out: not by its grip, and not
/// by the keys (`action-tree.md`).
#[test]
fn no_action_moves_while_the_tree_is_searched() {
    let (app, _dir, ids) = app_with_actions(&["Find", "Barley", "Barn"]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1400.0, 900.0]);
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    let search = |harness: &mut sqyre_ui::test::Harness<SqyreApp>, query: &str| {
        let actions = &mut harness.state_mut().macros.actions;
        actions.open.query = query.to_string();
        actions.search();
        actions.select(vec![TreeNode::Action(ids[2])]);
        harness.run_steps(2);
    };
    let drag_last_up = |harness: &mut sqyre_ui::test::Harness<SqyreApp>, grip: &str| {
        let grips = harness.label_rects(grip);
        let middle = |r: &[f32; 4]| [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
        let (first, last) = (grips[0], *grips.last().expect("a grip"));
        let to = [middle(&first)[0], first[1] + 2.0];
        harness.drag(false, middle(&last), to);
        harness.run_steps(3);
    };
    search(&mut harness, "bar");
    drag_last_up(&mut harness, "Clear the search to move actions");
    assert_eq!(names(harness.state()), ["Find", "Barley", "Barn"]);
    search(&mut harness, "");
    drag_last_up(&mut harness, "Drag to move");
    assert_ne!(names(harness.state()), ["Find", "Barley", "Barn"]);
}

/// A search ends when something it may leave out is to show: an action just
/// added, one gone to, or another macro (`action-tree.md`).
#[test]
fn a_search_of_the_tree_ends_for_what_it_leaves_out() {
    let (mut app, _dir, ids) = app_with_actions(&["Find", "Barley"]);
    let search = |app: &mut SqyreApp| {
        app.macros.actions.open.query = "barley".to_string();
        app.macros.actions.search();
        let found = app.macros.actions.open.found.as_ref();
        assert_eq!(found.map(Vec::len), Some(2), "the root and Barley");
    };
    let searched = |app: &SqyreApp| app.macros.actions.open.found.is_some();

    search(&mut app);
    insert_action(&mut app, ActionType::Wait);
    assert!(!searched(&app), "an action was added");

    search(&mut app);
    assert!(app.macros.reveal_action(&mut app.core, ids[1]));
    assert!(searched(&app), "it is found");
    assert!(app.macros.reveal_action(&mut app.core, ids[0]));
    assert!(!searched(&app), "it was left out");

    search(&mut app);
    app.refresh_derived();
    assert!(searched(&app), "a change elsewhere keeps it");
    tagged_macro(&mut app, "Barn", &[]);
    let barn = sqyre_domain::NameKey::of("Barn");
    let barn = app.core.library.handle.library().macros().id(&barn);
    app.macros.select_macro(&app.core, barn.expect("Barn"));
    assert!(!searched(&app), "another macro shows");
    assert!(app.macros.actions.open.query.is_empty());
}

/// An action picked in a search is in view once that is cleared, out of the
/// closed rows around it: an Else's action too (`action-tree.md`).
#[test]
fn a_cleared_search_opens_what_hides_the_action_picked_in_it() {
    let (mut harness, _dir) = nested_tree();
    let held = harness.label_rects("Loop: Drop all").len();
    assert_eq!(held, 1);
    let at = harness.label_rect("If: Bag full").expect("the If's row");
    harness.click_at([at[0] - 33.0, (at[1] + at[3]) / 2.0]);
    harness.run_steps(3);
    assert!(!harness.has_label("Else (1)"), "the If is closed");
    let in_else = {
        let rows = &harness.state().macros.actions.open.rows;
        let at = rows.iter().position(sqyre_ui::TreeRow::continues);
        rows[at.expect("the Else") + 1].node
    };
    harness.type_into_text_box("Search actions", "wait");
    harness.run_steps(3);
    assert!(harness.has_label("Else (1)"), "a search opens every row");
    let select = Intent::Select(in_else.path());
    harness.state_mut().apply(vec![select]);
    harness.run_steps(3);
    harness.state_mut().macros.actions.end_search();
    harness.run_steps(3);
    assert!(harness.has_label("Else (1)"), "the If is open again");
    assert_eq!(harness.state().macros.actions.selected_row(), Some(in_else));
}
