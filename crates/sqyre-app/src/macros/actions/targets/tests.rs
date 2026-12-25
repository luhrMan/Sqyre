//! Tests of what the action tree's rows show of the library: an Image Search's items

use sqyre_domain::{kind, Action, ActionKind, EntityName, Item, ItemRef, MacroMeta, TagName};
use sqyre_persist::{InProgram, Op};
use sqyre_ui::{App, Command, Intent, Path, TargetLook, TreeNode};

use crate::test_support::{
    app_with_macro, commit_bound_program, commit_program, first_macro, fixture_app,
};

/// An Image Search's picked Sword (tagged holy, excluded by
/// `-holy`) tints excluded in its form, and its tree tooltip
/// lists the resolved set tinted: Sword excluded, the Gem
/// `+rare` brings in included (`action-tree.md`).
#[test]
fn image_search_targets_tint_by_filter_inclusion() {
    use sqyre_ui::{TargetTint, ViewCx as _};
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let program_id = commit_program(harness.state_mut(), "Game");
    for (name, tag) in [("Sword", "holy"), ("Gem", "rare")] {
        let state = harness.state_mut();
        let target = state
            .core
            .library
            .handle
            .library()
            .target::<kind::Program>(program_id)
            .expect("program target");
        let item = Item {
            tags: vec![TagName::new(tag)],
            ..Item::default()
        };
        let op = Op::create::<Item>(
            InProgram {
                program: target,
                at: (),
                name: EntityName::<kind::Item>::new(name),
            },
            item,
        );
        assert!(state.core.commit(vec![op], &Path::root()));
        state.refresh_derived();
    }
    harness
        .state_mut()
        .apply(vec![Intent::Select(Path::action(action_id))]);
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        let draft = state.macros.actions.open.draft.get_mut().expect("draft");
        match &mut draft.value.kind {
            ActionKind::ImageSearch(search) => {
                search.targets = vec![ItemRef::parse("Game~Sword")];
                search.target_tags = vec![
                    sqyre_domain::TagFilter::new("-holy"),
                    sqyre_domain::TagFilter::new("+rare"),
                ];
            }
            other => panic!("expected Image Search, got {other:?}"),
        }
        state.macros.actions.open.draft.measure();
    }
    harness
        .state_mut()
        .apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
    harness.run_steps(2);
    assert_eq!(
        harness.state().core.cx.target_looks(),
        [TargetLook {
            tint: TargetTint::Exclude,
            saved_icon: None,
        }],
        "the picked Sword tints excluded by its filter"
    );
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
        let shown: Vec<(&str, TargetTint)> = row
            .targets_tip
            .iter()
            .flat_map(|group| {
                let cells = group.cells.iter();
                std::iter::once((group.title.as_str(), group.tint))
                    .chain(cells.map(|cell| (cell.name.as_str(), cell.tint)))
            })
            .collect();
        let gem = ("Gem", TargetTint::Include);
        let sword = ("Sword", TargetTint::Exclude);
        assert_eq!(
            shown,
            [
                ("holy", TargetTint::Exclude),
                sword,
                ("rare", TargetTint::Include),
                gem,
                ("Items", TargetTint::None),
                gem,
                sword,
            ],
            "a grid per filter, then the set it will search"
        );
    }
    harness.hover_largest_label_containing("Find");
    harness.run();
    assert!(
        harness.has_label("+rare (1)") && harness.has_label("Items (2)"),
        "hovering the row shows the grids"
    );
}

#[test]
fn tree_rows_carry_the_referenced_programs_icon() {
    let (mut app, dir) = fixture_app();
    let _game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    let icons = dir.path().join("data/images/process");
    std::fs::create_dir_all(&icons).expect("icons folder");
    std::fs::write(icons.join("Game.png"), b"icon-bytes").expect("saved icon");
    let created =
        Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Farm"), MacroMeta::default());
    assert!(app.core.commit(vec![created], &Path::root()));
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
    let mut move_action = Action::blank(sqyre_domain::ActionType::Move);
    if let ActionKind::Move(m) = &mut move_action.kind {
        m.point = sqyre_domain::CoordRef::parse("Game~Spawn");
    }
    let mut nav_action = Action::blank(sqyre_domain::ActionType::NavigateSelect);
    if let ActionKind::NavigateSelect(d) = &mut nav_action.kind {
        d.program = EntityName::<kind::Program>::new("Game");
    }
    let mut search_action = Action::blank(sqyre_domain::ActionType::ImageSearch);
    if let ActionKind::ImageSearch(s) = &mut search_action.kind {
        s.targets = vec![ItemRef::parse("Game~Bag")];
    }
    let mut focus_action = Action::blank(sqyre_domain::ActionType::FocusWindow);
    if let ActionKind::FocusWindow(f) = &mut focus_action.kind {
        f.process_path = "/games/farm".to_string();
        f.window_title = "Farm Game".to_string();
    }
    let wait_action = Action::blank(sqyre_domain::ActionType::Wait);
    let insert = |action: Action| {
        Op::create::<Action>(
            sqyre_persist::InTree {
                parent: sqyre_domain::TreeNodeRef::Action(root_id),
                slot: sqyre_domain::InsertSlot::Last,
            },
            action,
        )
    };
    assert!(app.core.commit(
        vec![
            insert(move_action),
            insert(nav_action),
            insert(search_action),
            insert(focus_action),
            insert(wait_action),
        ],
        &Path::root()
    ));
    app.macros.selection.loaded = Some(macro_id);
    app.refresh_derived();
    let icon = Some(&b"icon-bytes"[..]);
    let rows = &app.macros.actions.open.rows;
    let by_label = |label: &str| {
        rows.iter()
            .find(|row| row.label == label || row.label.starts_with(label))
            .unwrap_or_else(|| panic!("row {label:?} in {rows:?}"))
    };
    assert!(
        rows[0].program_icon.is_none(),
        "the root loop names no program"
    );
    for (label, what) in [
        ("Move Game~Spawn", "a Move to Game~Spawn"),
        ("Navigate Select", "a Navigate Select in Game"),
        ("Image Search", "an Image Search targeting Game~Bag"),
        ("Focus Farm Game", "a Focus Window bound as Game"),
    ] {
        assert_eq!(
            by_label(label).program_icon.as_deref(),
            icon,
            "{what} leads its row with Game's icon"
        );
    }
    assert!(
        by_label("Wait").program_icon.is_none(),
        "a Wait references no program and carries no icon"
    );
    assert!(
        by_label("Move General").program_icon.is_none(),
        "the blank search's own Move names unbound General, which has no icon"
    );
}
