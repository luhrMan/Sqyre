//! Tests of the Data Editor's images: what its canvases show.

use sqyre_domain::{kind, EntityId, EntityName, NameKey, Resolution, SearchArea};
use sqyre_persist::{InProgram, Op};
use sqyre_ui::Path;

use crate::data::ProgramId;
use crate::test_support::{commit_program, fixture_app, ONE_PIXEL_PNG};
use crate::view::data::{DataSelection, DataTab};
use crate::{PageKind, SqyreApp};

/// Search area `name` of `program`, at the resolution shown.
fn commit_area(app: &mut SqyreApp, program: ProgramId, name: &str) -> EntityId<kind::SearchArea> {
    let resolution = Resolution::new(
        std::num::NonZeroU32::new(800).expect("800"),
        std::num::NonZeroU32::new(600).expect("600"),
    );
    let library = app.core.library.handle.library();
    let place = InProgram {
        program: library.target(program).expect("program target"),
        at: resolution,
        name: EntityName::new(name),
    };
    let created = Op::create::<SearchArea>(place, SearchArea::default());
    assert!(app.core.commit(vec![created], &Path::root()));
    app.refresh_derived();
    let library = app.core.library.handle.library();
    let (_, program) = library.programs().by_id(program).expect("program");
    let areas = &program.coordinates[&resolution].search_areas;
    areas.id(&NameKey::of(name)).expect("area id")
}

/// A search area's saved example image is derived for its
/// canvases (data-editor-forms.md): selecting the area reads
/// its image bytes for the editor, and the walk's geometry
/// for the area carries the same image under its grid.
#[test]
fn a_search_areas_saved_image_reaches_its_canvases() {
    use sqyre_ui::ViewCx as _;
    let (mut app, dir) = fixture_app();
    let program_id = commit_program(&mut app, "Game");
    let image_dir = dir.path().join("data/images/SearchAreas/Game");
    std::fs::create_dir_all(&image_dir).expect("image dir");
    std::fs::write(image_dir.join("Inv.png"), b"area-bytes").expect("image file");
    let area_id = commit_area(&mut app, program_id, "Inv");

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
        state.data.images.open.area.as_deref(),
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
        geometry.image.as_deref(),
        Some(&b"area-bytes"[..]),
        "the walk's cell canvas carries the same image"
    );
}

/// What has a saved image shows it, with its size, in the tooltip of
/// its row and of its option in a picker (lists.md); a search area with
/// none shows its place on the screen.
#[test]
fn a_saved_image_shows_in_the_tooltip_of_its_row_and_option() {
    use sqyre_domain::{EntityKind, ProgramEntityKind};
    use sqyre_ui::ViewCx as _;
    let (mut app, dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    let areas = dir.path().join("data/images/SearchAreas/Game");
    std::fs::create_dir_all(&areas).expect("areas folder");
    std::fs::write(areas.join("Inv.png"), ONE_PIXEL_PNG).expect("area image");
    commit_area(&mut app, game, "Bare");
    commit_area(&mut app, game, "Inv");
    let kind = EntityKind::Of(ProgramEntityKind::SearchArea);
    let options = app.core.cx.ref_options(kind);
    let games = options.iter().filter(|area| area.wire.starts_with("Game~"));
    let images = games.map(|option| option.images.len());
    assert_eq!(images.collect::<Vec<_>>(), [0, 1], "Bare, then Inv");

    app.page = PageKind::Data;
    app.data.selection.program = Some(game);
    app.data.tab = DataTab::SearchAreas;
    app.refresh_derived();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::hide_left(&mut harness);
    harness.hover_label("Bare");
    harness.run();
    assert!(harness.has_label("100×100 px"), "its place, with no image");
    harness.hover_label("Inv");
    harness.run();
    assert!(harness.has_label("1×1 px"), "the row's tooltip");
}

/// The rows, atlas members and palette jumps that name a point or a
/// search area show its place in their tooltips (lists.md).
#[test]
fn points_and_atlas_members_show_their_place_in_a_tooltip() {
    use crate::test_support::{commit_atlas_game, search_palette};
    let (mut app, _dir) = fixture_app();
    let (game, _, _, _) = commit_atlas_game(&mut app);
    let jumps = search_palette(&mut app, "Point · Game");
    assert!(jumps.iter().any(|row| row.place.is_some()), "the jump's");

    app.page = PageKind::Data;
    app.data.selection.program = Some(game);
    app.data.tab = DataTab::Points;
    app.refresh_derived();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::hide_left(&mut harness);
    harness.hover_label("Close");
    harness.run();
    assert!(harness.has_label("0, 0"), "the point's row");

    let app = harness.state_mut();
    let library = app.core.library.handle.library();
    let (_, program) = library.programs().by_id(game).expect("Game");
    let grid = program.atlases.id(&NameKey::of("Grid")).expect("the atlas");
    app.data.tab = DataTab::Atlases;
    app.select(&DataSelection::Atlas(grid).path(game));
    harness.run_steps(2);
    for (member, place) in [("point Close", "0, 0"), ("search area Tiny", "1×1 px")] {
        assert!(!harness.has_label(place), "not before {member} is hovered");
        harness.hover_label(member);
        harness.run();
        assert!(harness.has_label(place), "{member}");
    }
}
