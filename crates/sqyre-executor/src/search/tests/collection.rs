use super::*;

/// "bag" search data on `area` that writes foundX/foundY and waits `wait_ms` on a hit.
fn bag_search_data(
    targets: &[&str],
    area: CoordinateRef,
    wait_ms: i64,
) -> sqyre_domain::ImageSearchData {
    sqyre_domain::ImageSearchData {
        name: "bag".into(),
        search_area: area,
        detection: sqyre_domain::DetectionBranch {
            coords: coords_xy("foundX", "foundY"),
            subactions: vec![wait_child(wait_ms)],
            ..Default::default()
        },
        ..search_data(targets, 0.7)
    }
}

/// The [`bag_search_data`] action.
fn bag_search(targets: &[&str], area: CoordinateRef, wait_ms: i64) -> Action {
    image_search(bag_search_data(targets, area, wait_ms))
}

#[test]
fn image_search_collection_matches_inside_cell_not_across() {
    let tmpl = patterned_rgba(12, 12, 21);
    let search_area = CoordinateRef::collection("Demo", "bag", 1, 1, 2, 2);
    let run_on = |screen: RgbaImage| {
        SearchFixture::new(screen)
            .item("Prog~Item", &[&tmpl], Some(item_meta("Item", 1, 1, 1, &[])))
            .resolver(bag_2x2_resolver())
            .close_matches(8)
            .run(vec![bag_search(&["Prog~Item"], search_area.clone(), 4)])
    };

    let mut in_cell = RgbaImage::from_pixel(40, 40, Rgba([20, 20, 20, 255]));
    stamp_rgba(&mut in_cell, &tmpl, 4, 4);
    let run = run_on(in_cell);
    assert!(
        run.backend.has("sleep:4"),
        "in-cell 1x1 item should match: {:?}",
        run.backend.log
    );
    let (fx, fy) = found_xy(&run);
    assert!(
        (0..20).contains(&fx) && (0..20).contains(&fy),
        "expected hit in cell 1,1, got ({fx},{fy})"
    );
    let lines = run.lines();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("footprint 1x1 → 4 placement(s)")),
        "{lines:?}"
    );

    let mut straddle = RgbaImage::from_pixel(40, 40, Rgba([20, 20, 20, 255]));
    stamp_rgba(&mut straddle, &tmpl, 14, 4);
    let run = run_on(straddle);
    assert!(
        run.var("foundX").is_none(),
        "straddling template should not match a 1x1 cell search"
    );
    assert_did_not_sleep(&run.backend, 4);
}

/// The Int `foundX` / `foundY` a hit wrote.
fn found_xy(run: &fixture::SearchRun) -> (i64, i64) {
    let vars = &run.macro_.variables;
    let Some(ScalarValue::Int(fx)) = vars.get("foundX").cloned() else {
        panic!("expected foundX int, got {:?}", vars.get("foundX"));
    };
    let Some(ScalarValue::Int(fy)) = vars.get("foundY").cloned() else {
        panic!("expected foundY int, got {:?}", vars.get("foundY"));
    };
    (fx, fy)
}

#[test]
fn image_search_collection_uses_item_grid_footprint() {
    // Larger than one 20×20 cell; fits the 2×2 (40×40) footprint.
    let tmpl = patterned_rgba(28, 28, 33);
    let mut screen = RgbaImage::from_pixel(40, 40, Rgba([20, 20, 20, 255]));
    stamp_rgba(&mut screen, &tmpl, 6, 6);
    let run = SearchFixture::new(screen)
        .item("Prog~Item", &[&tmpl], Some(item_meta("Item", 1, 2, 2, &[])))
        .resolver(bag_2x2_resolver())
        .close_matches(8)
        .run(vec![bag_search(
            &["Prog~Item"],
            CoordinateRef::collection("Demo", "bag", 1, 1, 2, 2),
            6,
        )]);
    assert!(
        run.backend.has("sleep:6"),
        "2x2 item should match its 2x2 footprint: {:?}",
        run.backend.log
    );
    let lines = run.lines();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("footprint 2x2 → 1 placement(s)")),
        "{lines:?}"
    );
    let (fx, fy) = found_xy(&run);
    assert!(
        (0..40).contains(&fx) && (0..40).contains(&fy),
        "expected hit in 2x2 footprint, got ({fx},{fy})"
    );
}

#[test]
fn image_search_collection_prunes_occupied_cells() {
    // Identical templates: without pruning both would claim the same cell.
    let tmpl = patterned_rgba(12, 12, 44);
    let mut screen = RgbaImage::from_pixel(40, 40, Rgba([20, 20, 20, 255]));
    stamp_rgba(&mut screen, &tmpl, 4, 4); // cell 1,1
    let run = two_items_on(&tmpl, screen).run(vec![bag_search(
        &["Prog~ItemA", "Prog~ItemB"],
        CoordinateRef::collection("Demo", "bag", 1, 1, 2, 2),
        3,
    )]);
    // Only one occupant: first target claims the cell; second is pruned.
    assert_eq!(
        count_sleeps(&run.backend, 3),
        1,
        "expected a single hit after cell claim: {:?}",
        run.backend.log
    );
    let lines = run.lines();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("Prog~ItemB") && l.contains("skipped") && l.contains("occupied")),
        "expected occupied-cell prune log for ItemB: {lines:?}"
    );
}

/// `Prog~ItemA` and `Prog~ItemB`, both 1x1 with template `tmpl`, in the 2x2 bag.
fn two_items_on(tmpl: &RgbaImage, screen: RgbaImage) -> SearchFixture {
    SearchFixture::new(screen)
        .item(
            "Prog~ItemA",
            &[tmpl],
            Some(item_meta("ItemA", 1, 1, 1, &[])),
        )
        .item(
            "Prog~ItemB",
            &[tmpl],
            Some(item_meta("ItemB", 1, 1, 1, &[])),
        )
        .resolver(bag_2x2_resolver())
        .close_matches(8)
}

#[test]
fn image_search_collection_respects_manual_search_order() {
    let tmpl = patterned_rgba(12, 12, 44);
    let mut screen = RgbaImage::from_pixel(40, 40, Rgba([20, 20, 20, 255]));
    stamp_rgba(&mut screen, &tmpl, 4, 4);
    let run = two_items_on(&tmpl, screen).run(vec![image_search(sqyre_domain::ImageSearchData {
        sort_by: sqyre_domain::ItemSortBy::Manual,
        // Manual order: B before A (NameAsc would be A then B).
        ..bag_search_data(
            &["Prog~ItemB", "Prog~ItemA"],
            CoordinateRef::collection("Demo", "bag", 1, 1, 2, 2),
            3,
        )
    })]);
    assert_eq!(count_sleeps(&run.backend, 3), 1, "{:?}", run.backend.log);
    let lines = run.lines();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("Prog~ItemA") && l.contains("skipped") && l.contains("occupied")),
        "Manual order should let ItemB claim first: {lines:?}"
    );
}

#[test]
fn image_search_collection_variant_early_exit_is_per_placement() {
    let default_tmpl = patterned_rgba(12, 12, 11);
    let alt_tmpl = patterned_rgba(12, 12, 77);
    // Cell 1,1 = Default; cell 2,2 = Alt. Early-exit must not be global:
    // finding Default in one cell must still allow Alt in another.
    let mut screen = RgbaImage::from_pixel(40, 40, Rgba([20, 20, 20, 255]));
    stamp_rgba(&mut screen, &default_tmpl, 4, 4);
    stamp_rgba(&mut screen, &alt_tmpl, 24, 24);
    let run = SearchFixture::new(screen)
        .item(
            "Prog~Item",
            &[&default_tmpl],
            Some(item_meta("Item", 1, 1, 1, &[])),
        )
        .variant("Prog~Item", "Alt", &alt_tmpl)
        .resolver(bag_2x2_resolver())
        .close_matches(8)
        .run(vec![bag_search(
            &["Prog~Item"],
            CoordinateRef::collection("Demo", "bag", 1, 1, 2, 2),
            5,
        )]);
    assert_eq!(
        count_sleeps(&run.backend, 5),
        2,
        "expected Default and Alt hits in separate cells: {:?}",
        run.backend.log
    );
    let lines = run.lines();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("Prog~Item~Alt") && l.contains("match")),
        "Alt must still be searched on other cells: {lines:?}"
    );
}

#[test]
fn image_search_sparse_cells_skip_the_hole() {
    let tmpl = patterned_rgba(12, 12, 21);
    let cells = sqyre_domain::CellSelection::parse_suffix("1,1+2,2").unwrap();
    let search_area = CoordinateRef::collection_cells("Demo", "bag", &cells);

    let mut hole = RgbaImage::from_pixel(40, 40, Rgba([20, 20, 20, 255]));
    stamp_rgba(&mut hole, &tmpl, 22, 2);
    let run = SearchFixture::new(hole)
        .item("Prog~Item", &[&tmpl], Some(item_meta("Item", 1, 1, 1, &[])))
        .resolver(bag_2x2_resolver())
        .close_matches(8)
        .run(vec![bag_search(&["Prog~Item"], search_area, 4)]);
    assert!(
        !run.backend.has("sleep:4"),
        "template in an unselected cell must not match: {:?}",
        run.backend.log
    );
}
