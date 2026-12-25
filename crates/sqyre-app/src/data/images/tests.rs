//! Tests of the Data Editor's images: what its canvases show, and picking a new one.

use std::path::PathBuf;
use std::sync::Arc;

use sqyre_domain::{kind, EntityName, Mask, NameKey, SearchArea};
use sqyre_persist::Op;
use sqyre_ports::{FileFilter, FilePickError, PickOutcome};
use sqyre_ui::{App, Command, Intent, Path};

use crate::data::draft::DataDraft;
use crate::test_support::{
    commit_item, commit_mask, commit_program, commit_variant, edit_data, fixture_app, problems_at,
    settle, ONE_PIXEL_PNG,
};
use crate::view::data::DataSelection;
use crate::SqyreApp;

/// A file a scripted pick can answer with, outside the data dir.
fn write_pick(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let incoming = dir.path().join("incoming");
    std::fs::create_dir_all(&incoming).expect("incoming folder");
    let path = incoming.join(name);
    std::fs::write(&path, bytes).expect("picked file written");
    path
}

/// Press the pick button `label` and draw until the picked file, read on a
/// job, has landed in the form.
fn pick(harness: &mut sqyre_ui::test::Harness<SqyreApp>, label: &str) {
    harness.click_label(label);
    harness.run_steps(2);
    settle(harness, "the picked file", |app| app.image_pick.is_none());
    harness.run_steps(2);
}

/// The Data Editor on `item` of `program`, its form showing.
fn data_editor_on_item(
    app: SqyreApp,
    program: &str,
    item: &str,
) -> sqyre_ui::test::Harness<SqyreApp> {
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    harness.click_label(program);
    harness.run_steps(2);
    harness.click_label("Items");
    harness.run_steps(2);
    harness.click_label(item);
    harness.run_steps(2);
    harness
}

/// The Data Editor on `mask` of `program`, its form showing.
fn data_editor_on_mask(
    app: SqyreApp,
    program: &str,
    mask: &str,
) -> sqyre_ui::test::Harness<SqyreApp> {
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    harness.click_label(program);
    harness.run_steps(2);
    harness.click_label("Masks");
    harness.run_steps(2);
    harness.click_label(mask);
    harness.run_steps(2);
    harness
}

#[test]
fn picking_an_image_creates_and_selects_a_variant_with_the_picked_bytes() {
    use sqyre_domain::StackSize;
    use sqyre_ports::test_support::ScriptedPicker;
    let (mut app, dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    let item_id = commit_item(&mut app, program_id, "Bag");
    commit_variant(&mut app, item_id, "Original", b"one");
    let picked = write_pick(&dir, "gold.png", &ONE_PIXEL_PNG);
    let picker = Arc::new(ScriptedPicker::new(vec![Ok(PickOutcome::Picked(picked))]));
    app.core.platform.adapters.picker = picker.clone();

    let mut harness = data_editor_on_item(app, "Game", "Bag");
    assert!(
        harness.has_label("Pick variant image"),
        "the item form offers the pick beside its variants"
    );
    pick(&mut harness, "Pick variant image");

    let asked = picker.asked();
    assert_eq!(asked.len(), 1, "one pick asked");
    assert_eq!(asked[0].filter, FileFilter::Images, "an images pick");
    let gold_file = dir.path().join("data/images/icons/Game/Bag~gold.png");
    assert_eq!(
        std::fs::read(&gold_file).expect("the variant file was written"),
        ONE_PIXEL_PNG.to_vec(),
        "the picked bytes are the variant's"
    );
    {
        let state = harness.state();
        let names: Vec<&str> = state
            .data
            .images
            .open
            .variants
            .iter()
            .map(|row| row.name.as_str())
            .collect();
        assert_eq!(names.len(), 2, "the new variant lists: {names:?}");
        assert!(names.contains(&"gold"), "gold lists: {names:?}");
        let gold_id = state
            .data
            .images
            .open
            .variants
            .iter()
            .find(|row| row.name == "gold")
            .map(|row| row.id)
            .expect("gold row");
        assert_eq!(
            state.data.selection.variant,
            Some(gold_id),
            "the picked variant is selected afterwards"
        );
        assert_eq!(
            state.data.images.open.item.as_deref(),
            Some(&ONE_PIXEL_PNG[..]),
            "the form shows the picked image"
        );
    }
    // Saving the item's own edits leaves the variant standing.
    let item_path = DataSelection::Item(item_id).path(program_id);
    {
        let state = harness.state_mut();
        edit_data(state, |draft| match draft {
            DataDraft::Item(open) => {
                open.draft.value.stack_max =
                    StackSize::new(std::num::NonZeroU32::new(3).expect("3"));
            }
            _other => panic!("item draft open"),
        });
        state.apply(vec![Intent::Run(item_path.clone(), Command::Save)]);
    }
    harness.run_steps(2);
    assert!(
        harness
            .state()
            .data
            .images
            .open
            .variants
            .iter()
            .any(|row| row.name == "gold"),
        "the variant survives the item's Save"
    );
    // Undo walks the Save back, then the pick's commit: the
    // variant and its file go; redo brings both back.
    {
        let state = harness.state_mut();
        state.apply(vec![
            Intent::Run(Path::root(), Command::Undo),
            Intent::Run(Path::root(), Command::Undo),
        ]);
    }
    harness.run_steps(4);
    {
        let state = harness.state();
        let names: Vec<&str> = state
            .data
            .images
            .open
            .variants
            .iter()
            .map(|row| row.name.as_str())
            .collect();
        assert_eq!(names, ["Original"], "undo took the picked variant");
    }
    assert!(!gold_file.is_file(), "undo took its file");
    {
        let state = harness.state_mut();
        state.apply(vec![
            Intent::Run(Path::root(), Command::Redo),
            Intent::Run(Path::root(), Command::Redo),
        ]);
    }
    harness.run_steps(4);
    assert!(
        harness
            .state()
            .data
            .images
            .open
            .variants
            .iter()
            .any(|row| row.name == "gold"),
        "redo brought the picked variant back"
    );
    assert_eq!(
        std::fs::read(&gold_file).expect("redo restored the file"),
        ONE_PIXEL_PNG.to_vec()
    );
}

#[test]
fn a_first_picked_variant_is_original_with_the_picked_bytes() {
    use sqyre_ports::test_support::ScriptedPicker;
    let (mut app, dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    let item_id = commit_item(&mut app, program_id, "Bag");
    let picked = write_pick(&dir, "gold.png", &ONE_PIXEL_PNG);
    let picker = Arc::new(ScriptedPicker::new(vec![Ok(PickOutcome::Picked(picked))]));
    app.core.platform.adapters.picker = picker;

    let mut harness = data_editor_on_item(app, "Game", "Bag");
    pick(&mut harness, "Pick variant image");
    let state = harness.state();
    let names: Vec<&str> = state
        .data
        .images
        .open
        .variants
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(names, ["Original"], "an item's first variant is Original");
    assert_eq!(
        state.data.selection.variant,
        state.data.images.open.variants.first().map(|row| row.id),
        "the picked variant is selected"
    );
    assert_eq!(
        state.data.images.open.item.as_deref(),
        Some(&ONE_PIXEL_PNG[..]),
        "the variant starts from the picked image, not a blank"
    );
    let file = dir.path().join("data/images/icons/Game/Bag~Original.png");
    assert_eq!(
        std::fs::read(&file).expect("the variant file was written"),
        ONE_PIXEL_PNG.to_vec()
    );
    let _ = item_id;
}

#[test]
fn picking_a_mask_image_hides_the_shape_and_removing_it_falls_back() {
    use sqyre_domain::{Percent, ScalarValue};
    use sqyre_ports::test_support::ScriptedPicker;
    let (mut app, dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    let mask_id = commit_mask(&mut app, program_id, "Round", Mask::default());
    let picked = write_pick(&dir, "ring.png", &ONE_PIXEL_PNG);
    let picker = Arc::new(ScriptedPicker::new(vec![Ok(PickOutcome::Picked(picked))]));
    app.core.platform.adapters.picker = picker.clone();

    let mut harness = data_editor_on_mask(app, "Game", "Round");
    assert!(harness.has_label("Centre x"), "the shape fields stand");
    assert!(
        !harness.has_label("Remove mask image"),
        "no image, no remove"
    );
    // A saved shape edit the image must not lose.
    let mask_path = DataSelection::Mask(mask_id).path(program_id);
    {
        let state = harness.state_mut();
        edit_data(state, |draft| match draft {
            DataDraft::Mask(open) => {
                open.draft.value.base = Percent(ScalarValue::Int(25));
            }
            _other => panic!("mask draft open"),
        });
        state.apply(vec![Intent::Run(mask_path.clone(), Command::Save)]);
    }
    harness.run_steps(2);

    pick(&mut harness, "Pick mask image");
    let asked = picker.asked();
    assert_eq!(asked.len(), 1, "one pick asked");
    assert_eq!(asked[0].filter, FileFilter::Images, "an images pick");
    let mask_file = dir.path().join("data/images/masks/Game/Round.png");
    assert_eq!(
        std::fs::read(&mask_file).expect("the mask image was written"),
        ONE_PIXEL_PNG.to_vec()
    );
    {
        let state = harness.state();
        assert!(
            state.data.images.open.mask_has_image,
            "the mask has its picked image"
        );
        assert_eq!(
            state.data.images.open.mask.as_deref(),
            Some(&ONE_PIXEL_PNG[..]),
            "the editor previews over the picked image"
        );
    }
    assert!(
        !harness.has_label("Centre x"),
        "the shape geometry hides while the image stands"
    );
    assert!(
        harness.has_label_contains("Shape settings are kept"),
        "the form says the shape settings stay"
    );
    assert!(harness.has_label("Remove mask image"));

    harness.click_label("Remove mask image");
    harness.run_steps(6);
    assert!(
        harness.has_label_contains("Remove the mask image"),
        "removing asks first"
    );
    assert!(mask_file.is_file(), "nothing removed before confirming");
    harness.click_label("Remove");
    harness.run_steps(4);
    {
        let state = harness.state();
        assert!(!state.data.images.open.mask_has_image, "the image is gone");
        assert_eq!(state.data.images.open.mask, None);
        let library = state.core.library.handle.library().clone();
        let (_, program) = library.programs().by_id(program_id).expect("Game");
        let (_, mask) = program.masks.by_id(mask_id).expect("Round kept");
        assert_eq!(
            mask.base,
            Percent(ScalarValue::Int(25)),
            "the stored shape settings survive beneath the image"
        );
    }
    assert!(!mask_file.is_file(), "the image file left with the removal");
    assert!(
        harness.has_label("Centre x"),
        "removal falls back to the shape fields"
    );
}

#[test]
fn cancelling_a_variant_image_pick_changes_nothing() {
    use sqyre_ports::test_support::ScriptedPicker;
    let (mut app, dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    let item_id = commit_item(&mut app, program_id, "Bag");
    commit_variant(&mut app, item_id, "Original", b"one");
    let picker = Arc::new(ScriptedPicker::new(vec![Ok(PickOutcome::Cancelled)]));
    app.core.platform.adapters.picker = picker.clone();

    let mut harness = data_editor_on_item(app, "Game", "Bag");
    pick(&mut harness, "Pick variant image");
    assert_eq!(picker.asked().len(), 1, "the pick was asked");
    let state = harness.state();
    let names: Vec<&str> = state
        .data
        .images
        .open
        .variants
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(names, ["Original"], "cancel created nothing");
    let item_path = DataSelection::Item(item_id).path(program_id);
    assert!(
        problems_at(state, &item_path).is_empty(),
        "cancel reports nothing"
    );
    let gold = dir.path().join("data/images/icons/Game/Bag~gold.png");
    assert!(!gold.is_file());
}

#[test]
fn a_cancelled_or_failed_mask_image_pick_changes_nothing() {
    use sqyre_ports::test_support::ScriptedPicker;
    let (mut app, dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    let mask_id = commit_mask(&mut app, program_id, "Round", Mask::default());
    let picker = Arc::new(ScriptedPicker::new(vec![
        Ok(PickOutcome::Cancelled),
        Err(FilePickError::Unsupported),
    ]));
    app.core.platform.adapters.picker = picker.clone();

    let mut harness = data_editor_on_mask(app, "Game", "Round");
    let mask_path = DataSelection::Mask(mask_id).path(program_id);
    pick(&mut harness, "Pick mask image");
    {
        let state = harness.state();
        assert!(
            !state.data.images.open.mask_has_image,
            "cancel set no image"
        );
        assert!(
            problems_at(state, &mask_path).is_empty(),
            "cancel reports nothing at the mask form"
        );
    }
    pick(&mut harness, "Pick mask image");
    assert_eq!(picker.asked().len(), 2, "both picks were asked");
    {
        let state = harness.state();
        assert!(
            !state.data.images.open.mask_has_image,
            "a failed pick set no image"
        );
        let problems = problems_at(state, &mask_path);
        assert!(
            problems.iter().any(|message| {
                message.contains("Could not pick an image") && message.contains("not available")
            }),
            "the failure is a problem at the mask form: {problems:?}"
        );
    }
    let file = dir.path().join("data/images/masks/Game/Round.png");
    assert!(!file.is_file(), "nothing was created");
    assert!(harness.has_label("Centre x"), "the shape fields stand");
}

#[test]
fn a_failed_variant_image_pick_is_a_problem_at_the_item_form_and_creates_nothing() {
    use sqyre_ports::test_support::ScriptedPicker;
    let (mut app, _dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    let item_id = commit_item(&mut app, program_id, "Bag");
    commit_variant(&mut app, item_id, "Original", b"one");
    let picker = Arc::new(ScriptedPicker::new(vec![Err(FilePickError::Unsupported)]));
    app.core.platform.adapters.picker = picker;

    let mut harness = data_editor_on_item(app, "Game", "Bag");
    pick(&mut harness, "Pick variant image");
    let state = harness.state();
    let names: Vec<&str> = state
        .data
        .images
        .open
        .variants
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(names, ["Original"], "a failed pick created nothing");
    let item_path = DataSelection::Item(item_id).path(program_id);
    let problems = problems_at(state, &item_path);
    assert!(
        problems.iter().any(|message| {
            message.contains("Could not pick an image") && message.contains("not available")
        }),
        "the failure is a problem at the item form: {problems:?}"
    );
}

#[test]
fn an_unreadable_picked_file_is_a_problem_at_the_item_form_and_creates_nothing() {
    use sqyre_ports::test_support::ScriptedPicker;
    let (mut app, dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    let item_id = commit_item(&mut app, program_id, "Bag");
    commit_variant(&mut app, item_id, "Original", b"one");
    let missing = dir.path().join("incoming/gone.png");
    let picker = Arc::new(ScriptedPicker::new(vec![Ok(PickOutcome::Picked(missing))]));
    app.core.platform.adapters.picker = picker;

    let mut harness = data_editor_on_item(app, "Game", "Bag");
    pick(&mut harness, "Pick variant image");
    let state = harness.state();
    let names: Vec<&str> = state
        .data
        .images
        .open
        .variants
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(names, ["Original"], "an unreadable pick created nothing");
    let item_path = DataSelection::Item(item_id).path(program_id);
    let problems = problems_at(state, &item_path);
    assert!(
        problems
            .iter()
            .any(|message| message.contains("could not read")),
        "the unreadable file is a problem at the item form: {problems:?}"
    );
}

#[test]
fn a_non_image_pick_is_a_problem_at_the_item_form_and_creates_nothing() {
    use sqyre_ports::test_support::ScriptedPicker;
    let (mut app, dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    let item_id = commit_item(&mut app, program_id, "Bag");
    commit_variant(&mut app, item_id, "Original", b"one");
    let picked = write_pick(&dir, "notes.png", b"not an image");
    let picker = Arc::new(ScriptedPicker::new(vec![Ok(PickOutcome::Picked(picked))]));
    app.core.platform.adapters.picker = picker;

    let mut harness = data_editor_on_item(app, "Game", "Bag");
    pick(&mut harness, "Pick variant image");
    let state = harness.state();
    let names: Vec<&str> = state
        .data
        .images
        .open
        .variants
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(names, ["Original"], "a non-image pick created nothing");
    let item_path = DataSelection::Item(item_id).path(program_id);
    let problems = problems_at(state, &item_path);
    assert!(
        problems
            .iter()
            .any(|message| message.contains("could not decode")),
        "the non-image file is a problem at the item form: {problems:?}"
    );
}

/// A search area's saved example image is derived for its
/// canvases (data-editor-forms.md): selecting the area reads
/// its image bytes for the editor, and the walk's geometry
/// for the area carries the same image under its grid.
#[test]
fn a_search_areas_saved_image_reaches_its_canvases() {
    use sqyre_domain::Resolution;
    use sqyre_ui::ViewCx as _;
    let (mut app, dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    let target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Program>(program_id)
        .expect("program target");
    let resolution = Resolution::new(
        std::num::NonZeroU32::new(800).expect("800"),
        std::num::NonZeroU32::new(600).expect("600"),
    );
    let image_dir = dir.path().join("data/images/SearchAreas/Game");
    std::fs::create_dir_all(&image_dir).expect("image dir");
    std::fs::write(image_dir.join("Inv.png"), b"area-bytes").expect("image file");
    let created = Op::create::<SearchArea>(
        sqyre_persist::InProgram {
            program: target,
            at: resolution,
            name: EntityName::<kind::SearchArea>::new("Inv"),
        },
        SearchArea::default(),
    );
    assert!(app.core.commit(vec![created], &Path::root()));
    app.refresh_derived();
    let area_id = app
        .core
        .library
        .handle
        .library()
        .program(&NameKey::of("Game"))
        .expect("program")
        .coordinates
        .values()
        .next()
        .expect("bucket")
        .search_areas
        .entries()
        .next()
        .map(|(id, _, _)| id)
        .expect("area id");

    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        state.data.selection.program = Some(program_id);
        state.data.selection.entity = Some(DataSelection::SearchArea(area_id));
    }
    harness.run_steps(2);
    let state = harness.state();
    assert_eq!(
        state.data.images.open.area.as_ref().map(|v| v.as_slice()),
        Some(&b"area-bytes"[..]),
        "the editor's canvas image derived from disk"
    );
    let coord = sqyre_domain::CoordRef::Entity(sqyre_domain::AreaTarget {
        area: sqyre_domain::EntityRef::new("Game", "Inv"),
        cells: None,
    });
    let geometry = state
        .core
        .cx
        .area_geometry(&coord)
        .expect("the area's geometry");
    assert_eq!(
        geometry.image.as_ref().map(|v| v.as_slice()),
        Some(&b"area-bytes"[..]),
        "the walk's cell canvas carries the same image"
    );
}
