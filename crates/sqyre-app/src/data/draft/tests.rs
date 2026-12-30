//! Tests of the Data Editor draft: the open program or entity, its save, and what a

use sqyre_domain::{
    kind, Atlas, EntityId, EntityName, Mask, NameKey, OverlayButton, Point, Resolution, TagName,
};
use sqyre_persist::{InProgram, Op};
use sqyre_ui::{App, Command, Intent, Path};

use crate::data::draft::DataDraft;
use crate::data::DataEdits;
use crate::test_support::{
    assert_refused_save_keeps_edits, commit_item, commit_mask, data_draft, edit_data, tagged_macro,
};
use crate::test_support::{
    commit_atlas_game, commit_bound_program, commit_program, fixture_app, open_data_editor,
};
use crate::view::data::{program_path, DataSelection, DataTab};
use crate::view::PageKind;
use crate::SqyreApp;

#[test]
fn data_editor_point_new_edit_and_save_in_its_bucket() {
    use sqyre_domain::ScalarValue;
    let (mut app, _dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    let resolution = Resolution::new(
        std::num::NonZeroU32::new(800).expect("800"),
        std::num::NonZeroU32::new(600).expect("600"),
    );
    let program_target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Program>(program_id)
        .expect("program target");
    let op = Op::create::<Point>(
        InProgram {
            program: program_target,
            at: resolution,
            name: EntityName::<kind::Point>::new("Close"),
        },
        Point::default(),
    );
    assert!(app.core.commit(vec![op], &Path::root()));
    app.refresh_derived();

    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    harness.click_label("Game");
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Points");
    harness.run_steps(2);
    assert!(
        harness.has_label_contains("Close"),
        "the recorded point lists in the active bucket"
    );
    harness.click_label("New points");
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    let (point_path, point_id) = {
        let state = harness.state();
        let Some(DataSelection::Point(id)) = state.data.selection.entity else {
            panic!("new point selected, got {:?}", state.data.selection.entity);
        };
        let recording = state.data.recording(&state.core.library);
        let bucket = recording.map(|(at, _)| at);
        assert_eq!(bucket, Some(resolution), "active bucket");
        (state.data.scope(), id)
    };
    {
        let state = harness.state_mut();
        edit_data(state, |draft| match draft {
            DataDraft::Point(open) => {
                open.draft.value.x = ScalarValue::Int(42);
            }
            _other => panic!("point draft open"),
        });
        state.apply(vec![Intent::Run(point_path, Command::Save)]);
    }
    harness.run_steps(2);
    let state = harness.state();
    let library = state.core.library.handle.library().clone();
    let (_, program) = library.programs().by_id(program_id).expect("Game");
    let point = program
        .coordinates
        .get(&resolution)
        .and_then(|coordinates| coordinates.points.by_id(point_id))
        .map(|(_, point)| point)
        .expect("point saved in its bucket");
    assert_eq!(point.x, ScalarValue::Int(42));
}

#[test]
fn data_editor_mask_form_edits_its_shape() {
    let (mut app, _dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    let program_target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Program>(program_id)
        .expect("program target");
    let op = Op::create::<Mask>(
        InProgram {
            program: program_target,
            at: (),
            name: EntityName::<kind::Mask>::new("Round"),
        },
        Mask::default(),
    );
    assert!(app.core.commit(vec![op], &Path::root()));
    app.refresh_derived();

    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    harness.click_label("Game");
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Masks");
    harness.run_steps(2);
    harness.click_label("Round");
    harness.run_steps(2);
    assert!(
        !harness.label_rects("Inverse").is_empty(),
        "the mask form renders"
    );
    let mask_path = {
        let state = harness.state_mut();
        edit_data(state, |draft| match draft {
            DataDraft::Mask(open) => {
                open.draft.value.inverse = true;
            }
            _other => panic!("mask draft open"),
        });
        let path = state.data.scope();
        state.apply(vec![Intent::Run(path.clone(), Command::Save)]);
        path
    };
    let _ = mask_path;
    harness.run_steps(2);
    let state = harness.state();
    let library = state.core.library.handle.library().clone();
    let (_, program) = library.programs().by_id(program_id).expect("Game");
    let (_, _, mask) = program
        .masks
        .entries()
        .find(|(_, name, _)| name.as_str() == "Round")
        .expect("Round mask");
    assert!(mask.inverse, "the shape edit saved");
}

/// The atlas add list offers every non-member of the active
/// bucket, 1x1 areas included, and Edit opens the member's own
/// tab (data-editor-forms.md).
#[test]
fn atlas_candidates_offer_every_non_member_and_edit_opens_its_tab() {
    let (mut app, _dir) = fixture_app();
    let (_program_id, _resolution, point_id, tiny_id) = commit_atlas_game(&mut app);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    harness.click_label("Game");
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Atlases");
    harness.run_steps(2);
    harness.click_label("Grid");
    harness.run_steps(2);
    assert!(
        !harness.rects_containing("Add search area Tiny").is_empty(),
        "the 1x1 search area is offered"
    );
    assert!(
        harness.rects_containing("Add point Close").is_empty(),
        "the existing member is not offered again"
    );
    harness.click_label("Edit point Close");
    harness.run_steps(2);
    assert_eq!(harness.state().data.tab, DataTab::Points);
    assert_eq!(
        harness.state().data.selection.entity,
        Some(DataSelection::Point(point_id))
    );
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Atlases");
    harness.run_steps(2);
    harness.click_label("Grid");
    harness.run_steps(2);
    harness.click_label("Edit search area Tiny");
    harness.run_steps(2);
    assert_eq!(harness.state().data.tab, DataTab::SearchAreas);
    assert_eq!(
        harness.state().data.selection.entity,
        Some(DataSelection::SearchArea(tiny_id))
    );
}

/// Removing an atlas member edits the draft only: the saved
/// atlas and the point itself stay until Save, and the search
/// area or point remains in the catalog after it
/// (data-editor-forms.md).
#[test]
fn atlas_member_remove_touches_only_the_draft() {
    let (mut app, _dir) = fixture_app();
    let (program_id, resolution, _point_id, _tiny_id) = commit_atlas_game(&mut app);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    harness.click_label("Game");
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Atlases");
    harness.run_steps(2);
    harness.click_label("Grid");
    harness.run_steps(2);
    harness.click_label("Remove point Close");
    harness.run_steps(2);
    {
        let state = harness.state();
        match state.data.edited() {
            Some(DataDraft::Atlas(open)) => {
                assert!(
                    open.draft.value.members.is_empty(),
                    "the draft no longer holds the member"
                );
            }
            _other => panic!("atlas draft open"),
        }
        assert!(
            state.data.is_unsaved(DataEdits::Form),
            "removing dirties the atlas draft"
        );
        let library = state.core.library.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        let (_, _, atlas) = program
            .atlases
            .entries()
            .find(|(_, name, _)| name.as_str() == "Grid")
            .expect("Grid atlas");
        assert_eq!(atlas.members.len(), 1, "the saved atlas is untouched");
    }
    {
        let state = harness.state_mut();
        let path = state.data.scope();
        state.apply(vec![Intent::Run(path, Command::Save)]);
    }
    harness.run_steps(2);
    let state = harness.state();
    let library = state.core.library.handle.library().clone();
    let (_, program) = library.programs().by_id(program_id).expect("Game");
    let (_, _, atlas) = program
        .atlases
        .entries()
        .find(|(_, name, _)| name.as_str() == "Grid")
        .expect("Grid atlas");
    assert!(atlas.members.is_empty(), "Save landed the removal");
    let bucket = program
        .coordinates
        .get(&resolution)
        .expect("the recorded bucket");
    assert!(
        bucket.points.id(&NameKey::of("Close")).is_some(),
        "the point itself remains in the program"
    );
}

#[test]
fn data_editor_atlas_adds_a_member_from_the_active_bucket() {
    let (mut app, _dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    let resolution = Resolution::new(
        std::num::NonZeroU32::new(800).expect("800"),
        std::num::NonZeroU32::new(600).expect("600"),
    );
    let program_target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Program>(program_id)
        .expect("program target");
    let point_op = Op::create::<Point>(
        InProgram {
            program: program_target,
            at: resolution,
            name: EntityName::<kind::Point>::new("Close"),
        },
        Point::default(),
    );
    assert!(app.core.commit(vec![point_op], &Path::root()));
    let atlas_op = Op::create::<Atlas>(
        InProgram {
            program: program_target,
            at: (),
            name: EntityName::<kind::Atlas>::new("Grid"),
        },
        Atlas::default(),
    );
    assert!(app.core.commit(vec![atlas_op], &Path::root()));
    app.refresh_derived();

    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    harness.click_label("Game");
    harness.run_steps(2);
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Atlases");
    harness.run_steps(2);
    harness.click_label("Grid");
    harness.run_steps(2);
    assert!(
        !harness.rects_containing("point Close").is_empty(),
        "the active bucket's non-member is offered"
    );
    harness.click_label("Add point Close");
    harness.run_steps(2);
    let atlas_path = {
        let state = harness.state_mut();
        match state.data.edited() {
            Some(DataDraft::Atlas(open)) => {
                assert_eq!(
                    open.draft.value.members.len(),
                    1,
                    "member added to the draft"
                );
                assert!(
                    state.data.is_unsaved(DataEdits::Form),
                    "adding dirties the atlas draft"
                );
            }
            _other => panic!("atlas draft open"),
        }
        let path = state.data.scope();
        state.apply(vec![Intent::Run(path.clone(), Command::Save)]);
        path
    };
    harness.run_steps(2);
    let state = harness.state();
    let library = state.core.library.handle.library().clone();
    let (_, program) = library.programs().by_id(program_id).expect("Game");
    let (_, _, atlas) = program
        .atlases
        .entries()
        .find(|(_, name, _)| name.as_str() == "Grid")
        .expect("Grid atlas");
    assert_eq!(atlas.members.len(), 1, "Save landed the member");
    assert_eq!(
        atlas.members[0].target,
        sqyre_domain::AtlasTarget::Point(EntityName::<kind::Point>::new("Close"))
    );
    let _ = atlas_path;
    assert!(
        harness.label_rects("Add point Close").is_empty(),
        "a member is no longer offered"
    );
}

#[test]
fn enter_adds_each_of_a_programs_tags() {
    let (mut app, _dir) = fixture_app();
    let _game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    let mut harness = open_data_editor(app);
    for tag in ["Big Farm", "raid"] {
        harness.type_into_text_box("Tags", tag);
        harness.press_test_key(sqyre_ui::test::TestKey::Enter);
        harness.run_steps(2);
    }
    let Some(DataDraft::Program(open)) = harness.state().data.edited() else {
        panic!("the program draft stays open");
    };
    let tags: Vec<&str> = open.draft.value.tags.iter().map(TagName::as_str).collect();
    assert_eq!(tags, ["Big Farm", "raid"]);
}

/// Change one field of the open draft, whichever kind it is.
fn edit(draft: &mut DataDraft) {
    use sqyre_domain::ScalarValue;
    match draft {
        DataDraft::Program(open) => open.draft.value.window_title = "Lobby".to_string(),
        DataDraft::Item(open) => open.draft.value.tags = vec![TagName::new("ore")],
        DataDraft::Point(open) => open.draft.value.x = ScalarValue::Int(7),
        DataDraft::SearchArea(open) => open.draft.value.right_x = ScalarValue::Int(70),
        DataDraft::Mask(open) => open.draft.value.shape = sqyre_domain::MaskShape::Circle,
        DataDraft::Atlas(open) => open.draft.value.members[0].enabled = false,
        DataDraft::OverlayButton(open) => open.draft.value.icon = "lightning".to_string(),
    }
}

/// The open draft's value as written.
fn text(draft: &DataDraft) -> String {
    match draft {
        DataDraft::Program(open) => serde_yaml::to_string(&open.draft.value),
        DataDraft::Item(open) => serde_yaml::to_string(&open.draft.value),
        DataDraft::Point(open) => serde_yaml::to_string(&open.draft.value),
        DataDraft::SearchArea(open) => serde_yaml::to_string(&open.draft.value),
        DataDraft::Mask(open) => serde_yaml::to_string(&open.draft.value),
        DataDraft::Atlas(open) => serde_yaml::to_string(&open.draft.value),
        DataDraft::OverlayButton(open) => serde_yaml::to_string(&open.draft.value),
    }
    .expect("encode")
}

/// Make an overlay button of `game` for the macro Farm.
fn commit_farm_button(
    app: &mut SqyreApp,
    game: EntityId<kind::Program>,
) -> EntityId<kind::OverlayButton> {
    let library = app.core.library.handle.library();
    let into = InProgram {
        program: library.target::<kind::Program>(game).expect("Game"),
        at: (),
        name: EntityName::new("Farm"),
    };
    let button = Op::create::<OverlayButton>(into, OverlayButton::default());
    assert!(app.core.commit(vec![button], &Path::root()));
    app.refresh_derived();
    let library = app.core.library.handle.library();
    let (_, program) = library.programs().by_id(game).expect("Game");
    let farm = program.overlay_buttons.id(&NameKey::of("Farm"));
    farm.expect("Farm's button")
}

/// An overlay button's items show as an Image Search's do, and the form
/// shows its own, not those of the action selected on the Macros page
/// (`fields.md`).
#[test]
fn an_overlay_buttons_items_are_icons() {
    use sqyre_domain::{ItemRef, ShowWhenFound};
    use sqyre_ui::ViewCx as _;
    let (mut app, _dir) = fixture_app();
    let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    commit_item(&mut app, game, "Gem");
    tagged_macro(&mut app, "Farm", &[]);
    let farm = commit_farm_button(&mut app, game);
    app.apply(vec![Intent::Select(PageKind::Data.path())]);
    let path = DataSelection::OverlayButton(farm).path(game);
    app.apply(vec![Intent::Select(path)]);
    app.sync_forms();
    app.sync_fields();
    assert!(app.core.cx.target_groups().is_empty());
    edit_data(&mut app, |draft| match draft {
        DataDraft::OverlayButton(open) => {
            open.draft.value.show_when_found = Some(ShowWhenFound {
                targets: vec![ItemRef::parse("Game~Gem")],
                ..ShowWhenFound::default()
            });
        }
        _ => panic!("the button's form is open"),
    });
    app.sync_fields();
    let groups = app.core.cx.target_groups();
    let [items] = &*groups else {
        panic!("one group, got {groups:?}");
    };
    assert_eq!(items.cells[0].1.name, "Gem");
}

/// Every kind the Data Editor edits keeps its edits over a save that
/// did not land.
#[test]
fn a_refused_save_keeps_every_data_editor_edit() {
    let (mut app, _dir) = fixture_app();
    let (game, _, point, area) = commit_atlas_game(&mut app);
    let item = commit_item(&mut app, game, "Gem");
    let mask = commit_mask(&mut app, game, "Rim", Mask::default());
    tagged_macro(&mut app, "Farm", &[]);
    let farm = commit_farm_button(&mut app, game);
    let library = app.core.library.handle.library().clone();
    let (_, program) = library.programs().by_id(game).expect("Game");
    let atlas = program.atlases.id(&NameKey::of("Grid")).expect("Grid");

    app.apply(vec![Intent::Select(PageKind::Data.path())]);
    let paths = [
        program_path(game),
        DataSelection::Item(item).path(game),
        DataSelection::Point(point).path(game),
        DataSelection::SearchArea(area).path(game),
        DataSelection::Mask(mask).path(game),
        DataSelection::Atlas(atlas).path(game),
        DataSelection::OverlayButton(farm).path(game),
    ];
    for path in paths {
        app.apply(vec![Intent::Select(path.clone())]);
        app.sync_forms();
        let draft = data_draft(&mut app);
        let before = text(draft);
        edit(draft);
        let after = text(draft);
        assert_ne!(before, after);
        edit_data(&mut app, |_| ());
        assert_refused_save_keeps_edits(&mut app, &path, |app| {
            let draft = app.data.edited().expect("draft");
            (app.data.is_unsaved(DataEdits::Form), text(draft) == after)
        });
    }
}
