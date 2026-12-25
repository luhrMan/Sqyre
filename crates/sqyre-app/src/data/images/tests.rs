//! Tests of the Data Editor's images: what its canvases show.

use sqyre_domain::{kind, EntityName, NameKey, SearchArea};
use sqyre_persist::Op;
use sqyre_ui::Path;

use crate::test_support::{commit_program, fixture_app};
use crate::view::data::DataSelection;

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
