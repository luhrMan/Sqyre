use super::*;

#[test]
fn image_search_expands_target_tags_at_runtime() {
    let sword = patterned_rgba(10, 10, 40);
    let potion = patterned_rgba(10, 10, 200);
    let mut search = RgbaImage::from_pixel(50, 50, Rgba([20, 20, 20, 255]));
    stamp_rgba(&mut search, &sword, 12, 14);
    let run = SearchFixture::new(search)
        .item(
            "Game~Sword",
            &[&sword],
            Some(item_meta("Sword", 1, 1, 1, &["weapon"])),
        )
        .item(
            "Game~Potion",
            &[&potion],
            Some(item_meta("Potion", 20, 1, 1, &["heal"])),
        )
        .close_matches(8)
        .run(vec![image_search(sqyre_domain::ImageSearchData {
            name: "by-tag".into(),
            target_tags: vec!["+weapon".into()],
            detection: detection_branch(Some(3), None, Default::default(), Default::default()),
            ..search_data(&[], 0.7)
        })]);
    let (backend, macro_) = (&run.backend, &run.macro_);
    assert!(
        backend.has("sleep:3"),
        "expected tag-expanded Sword match: {:?}",
        backend.log
    );
    assert_eq!(
        macro_.variables.get("ItemName").map(|v| v.as_display()),
        Some("Sword".into())
    );

    // Structured find: one hit near the stamped template at (12,14),
    // screen box = local box + origin (100,200).
    let entries = run.entries();
    let (steps, finds) = entries
        .iter()
        .find_map(|e| match e {
            crate::ActionLogEntry::ItemPipeline { steps, finds, .. } => Some((steps, finds)),
            _ => None,
        })
        .expect("pipeline logged");
    assert_eq!(finds.len(), 1, "expected one structured find: {finds:?}");
    let f = &finds[0];
    assert_eq!(f.label, "Find #1");
    let (sl, st, sr, sb) = f.screen;
    assert!(
        (sl - 112).abs() <= 1 && (st - 214).abs() <= 1,
        "screen box near stamp+origin: {f:?}"
    );
    assert_eq!(sr - sl, 10);
    assert_eq!(sb - st, 10);
    let sqyre_ports::FindContext::Step { step, rect } =
        f.context.as_ref().expect("overlay context")
    else {
        unreachable!()
    };
    assert_eq!(
        steps[*step].label, "Where found (all matches)",
        "find context should point at the overlay step"
    );
    assert_eq!(
        *rect,
        (sl - 100, st - 200, sr - 100, sb - 200),
        "context rect mirrors the screen box in capture-local space"
    );
}

#[test]
fn image_search_crop_step_carries_its_match_mark() {
    let sword = patterned_rgba(10, 10, 40);
    let mut search = RgbaImage::from_pixel(50, 50, Rgba([20, 20, 20, 255]));
    stamp_rgba(&mut search, &sword, 12, 14);
    let run = SearchFixture::new(search)
        .item("Game~Sword", &[&sword], None)
        .run(vec![image_search(search_data(&["Game~Sword"], 0.7))]);
    let entries = run.entries();
    let (steps, finds) = entries
        .iter()
        .find_map(|e| match e {
            crate::ActionLogEntry::ItemPipeline { steps, finds, .. } => Some((steps, finds)),
            _ => None,
        })
        .expect("pipeline logged");
    let crop = steps
        .iter()
        .find(|s| s.label.starts_with("Find #1 — crop"))
        .expect("crop step");
    let [mark] = crop.annotations.as_slice() else {
        panic!("one mark on the crop: {:?}", crop.annotations);
    };
    assert_eq!(mark.screen, finds[0].screen, "the crop mark is the find");
    let (l, t, r, b) = mark.rect;
    assert_eq!((r - l, b - t), (10, 10), "mark spans the template");
    assert!(
        l > 0 && t > 0 && r < crop.width as i32 && b < crop.height as i32,
        "mark sits inside the padded crop: {mark:?}"
    );
}

#[test]
fn image_search_where_found_step_is_the_unmarked_capture() {
    let sword = patterned_rgba(10, 10, 40);
    let mut search = RgbaImage::from_pixel(50, 50, Rgba([20, 20, 20, 255]));
    stamp_rgba(&mut search, &sword, 12, 14);
    let run = SearchFixture::new(search.clone())
        .item("Game~Sword", &[&sword], None)
        .run(vec![image_search(search_data(&["Game~Sword"], 0.7))]);
    let entries = run.entries();
    let steps = entries
        .iter()
        .find_map(|e| match e {
            crate::ActionLogEntry::ItemPipeline { steps, .. } => Some(steps),
            _ => None,
        })
        .expect("pipeline logged");
    let found = steps.last().expect("steps");
    assert_eq!(found.label, "Where found (all matches)");
    assert_eq!((found.width, found.height), search.dimensions());
    assert!(
        found.pixels.as_slice() == search.as_raw().as_slice(),
        "the logged capture has no boxes drawn into it"
    );
}

#[test]
fn set_coord_outputs_writes_variables() {
    let mut macro_ = Macro::new("t", 0, vec![]);
    let coords = coords_xy("fx", "fy");
    set_coord_outputs(&mut macro_, &coords, 11, 22);
    assert_eq!(
        macro_.variables.get("fx").map(|v| v.as_display()),
        Some("11".into())
    );
    assert_eq!(
        macro_.variables.get("fy").map(|v| v.as_display()),
        Some("22".into())
    );
}

#[test]
fn image_search_no_find_runs_branch() {
    let img = RgbaImage::from_pixel(8, 8, Rgba([10, 20, 30, 255]));
    // Distinct template that will not match the solid search image well at high threshold.
    let mut tmpl = RgbaImage::new(4, 4);
    for (i, p) in tmpl.pixels_mut().enumerate() {
        *p = Rgba([(i as u8).wrapping_mul(37), 200, 50, 255]);
    }
    let run = SearchFixture::new(img)
        .item(
            "Prog~Item",
            &[&tmpl],
            Some(item_meta("Item", 99, 2, 2, &[])),
        )
        .run(vec![image_search(sqyre_domain::ImageSearchData {
            detection: sqyre_domain::DetectionBranch {
                else_actions: vec![sqyre_domain::Action::new(ActionKind::timed_wait(
                    ScalarValue::Int(13),
                ))],
                ..Default::default()
            },
            ..search_data(&["Prog~Item"], 0.99)
        })]);

    assert!(run.backend.has("sleep:13"));
    let lines = run.lines();
    assert!(
        lines.iter().any(|l| l.contains("Image Search: searching")),
        "expected search-area log before match: {lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.contains("matching")),
        "expected per-target match log: {lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.contains("Total # found: 0")),
        "{lines:?}"
    );
    let entries = run.entries();
    let image_labels: Vec<_> = entries
        .iter()
        .filter_map(|e| match e {
            crate::ActionLogEntry::Image(img) => Some(img.label.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        image_labels.iter().any(|l| l.contains("Capture")),
        "expected capture image in logs: {image_labels:?}"
    );
    let item_titles: Vec<_> = entries
        .iter()
        .filter_map(|e| match e {
            crate::ActionLogEntry::ItemPipeline { title, .. } => Some(title.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        item_titles
            .iter()
            .any(|t| t.contains("Prog~Item") || t.contains("Item")),
        "expected item pipeline card in logs: {item_titles:?}"
    );
}

#[test]
fn image_search_break_stops_match_loop() {
    // Two synthetic matches via run_matches directly.
    let mut backend = RecordingBackend::default();
    let mut exec = crate::run::Executor::new(&mut backend);
    let mut macro_ = Macro::new("t", 0, vec![]);
    macro_.keyboard_delay = 0;
    macro_.mouse_delay = 0;
    let results = vec![named("a", 1, 1, 0, 0), named("b", 2, 2, 0, 0)];
    let subactions = vec![
        Action::new(ActionKind::timed_wait(ScalarValue::Int(4))),
        Action::new(ActionKind::LoopJump {
            mode: LoopJumpMode::Break,
        }),
    ];
    let branch = sqyre_domain::DetectionBranch {
        subactions,
        ..Default::default()
    };
    let targets = ["a".into(), "b".into()];
    let area = CoordinateRef::default();
    let ctx = DetectionCtx::new(
        ActionId::new(),
        "test",
        &area,
        &targets,
        &branch,
        crate::run::run_children,
    );
    run_matches(&mut exec, &ctx, &results, &mut macro_).unwrap();
    assert_eq!(
        backend
            .log
            .iter()
            .filter(|e| e.as_str() == "sleep:4")
            .count(),
        1,
        "break should stop after first match: {:?}",
        backend.log
    );
}

#[test]
fn find_template_matches_exact_peak() {
    // blur=0 means no blur (kernel 0); pattern must still be found unblurred.
    let tmpl = patterned_imagebuf(10, 10);
    let mut search = ImageBuf::new(50, 50, 3, 30);
    search.stamp(&tmpl, 15, 18);
    let kernel = search_blur_kernel(0);
    let search_blurred = sqyre_match::blur_image_owned(search, kernel).unwrap();
    let hits = sqyre_match::find_template_matches(
        &search_blurred,
        &tmpl,
        None,
        0.7,
        0,
        DEFAULT_CLOSE_MATCHES_DISTANCE,
        sqyre_domain::MatchMethod::CcoeffNormed,
    )
    .unwrap();
    assert!(
        hits.iter()
            .any(|p| (p.x - 15).abs() <= 2 && (p.y - 18).abs() <= 2),
        "expected peak near (15,18), got {hits:?}"
    );
}

#[test]
fn find_template_matches_sqdiff_normed_peak() {
    let tmpl = patterned_imagebuf(10, 10);
    let mut search = ImageBuf::new(50, 50, 3, 30);
    search.stamp(&tmpl, 15, 18);
    let hits = sqyre_match::find_template_matches_preblurred(
        &search,
        &tmpl,
        None,
        0.1,
        DEFAULT_CLOSE_MATCHES_DISTANCE,
        sqyre_domain::MatchMethod::SqdiffNormed,
    )
    .unwrap();
    assert!(
        hits.iter()
            .any(|p| (p.x - 15).abs() <= 1 && (p.y - 18).abs() <= 1),
        "expected SQDIFF_NORMED peak near (15,18), got {hits:?}"
    );
}

#[test]
fn image_search_wait_until_found_retries_then_succeeds() {
    let tmpl = patterned_rgba(10, 10, 11);
    let miss = RgbaImage::from_pixel(50, 50, Rgba([0, 255, 0, 255]));
    let mut hit = RgbaImage::from_pixel(50, 50, Rgba([30, 30, 30, 255]));
    stamp_rgba(&mut hit, &tmpl, 15, 18);

    let run = SearchFixture::frames(vec![miss], Some(hit))
        .item("Prog~Item", &[&tmpl], None)
        .close_matches(8)
        .run(vec![image_search(sqyre_domain::ImageSearchData {
            detection: sqyre_domain::DetectionBranch {
                wait: wait_until_found(5, 1),
                coords: coords_xy("foundX", "foundY"),
                subactions: vec![sqyre_domain::Action::new(ActionKind::timed_wait(
                    ScalarValue::Int(3),
                ))],
                ..Default::default()
            },
            ..search_data(&["Prog~Item"], 0.7)
        })]);

    let lines = run.lines();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("waiting up to") && l.contains("until found")),
        "shared shell must log wait intent once when until-found arms: {lines:?}"
    );

    let capturer = &run.capturer;
    assert!(
        capturer.log.len() >= 2,
        "expected miss then hit capture: {:?}",
        capturer.log
    );
    assert!(
        capturer
            .log
            .iter()
            .filter(|e| e.starts_with("rgb_fresh:"))
            .count()
            >= 2,
        "image search should fresh-capture on first attempt and on wait retry: {:?}",
        capturer.log
    );
    assert!(
        run.backend.has("sleep:3"),
        "expected child on find: {:?}",
        run.backend.log
    );
    assert!(run.var("foundX").is_some());
}

#[test]
fn image_search_wait_until_found_stops_when_flag_set() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    let miss = RgbaImage::from_pixel(50, 50, Rgba([0, 255, 0, 255]));
    let stop = Arc::new(AtomicBool::new(false));
    let mut backend = StopAfterSleeps::new(Arc::clone(&stop), 1);
    SearchFixture::new(miss)
        .item("Prog~Item", &[&patterned_rgba(10, 10, 11)], None)
        .run_on(
            &mut backend,
            vec![image_search(sqyre_domain::ImageSearchData {
                detection: sqyre_domain::DetectionBranch {
                    wait: wait_until_found(30, 50),
                    subactions: vec![sqyre_domain::Action::new(ActionKind::timed_wait(
                        ScalarValue::Int(3),
                    ))],
                    ..Default::default()
                },
                ..search_data(&["Prog~Item"], 0.7)
            })],
            Some(stop.as_ref()),
        );

    assert!(stop.load(Ordering::SeqCst));
    assert!(backend.sleeps >= 1);
    assert!(
        !backend.inner.has("sleep:3"),
        "stop should abort before running find children: {:?}",
        backend.inner.log
    );
}

#[test]
fn image_search_wait_until_found_runs_final_search_on_timeout() {
    let tmpl = patterned_rgba(10, 10, 33);
    let miss = RgbaImage::from_pixel(50, 50, Rgba([0, 255, 0, 255]));
    let mut hit = RgbaImage::from_pixel(50, 50, Rgba([30, 30, 30, 255]));
    stamp_rgba(&mut hit, &tmpl, 15, 18);

    let run = SearchFixture::frames(
        vec![miss.clone(), miss.clone(), miss.clone(), miss, hit],
        None,
    )
    .item("Prog~Item", &[&tmpl], None)
    .close_matches(8)
    .run(vec![image_search(sqyre_domain::ImageSearchData {
        detection: sqyre_domain::DetectionBranch {
            wait: wait_until_found(0.15, 30),
            coords: coords_xy("foundX", "foundY"),
            subactions: vec![sqyre_domain::Action::new(ActionKind::timed_wait(
                ScalarValue::Int(3),
            ))],
            ..Default::default()
        },
        ..search_data(&["Prog~Item"], 0.7)
    })]);

    let fresh_captures = run
        .capturer
        .log
        .iter()
        .filter(|e| e.starts_with("rgb_fresh:"))
        .count();
    assert!(
        fresh_captures >= 2,
        "expected wait retries plus a final timeout search: {:?}",
        run.capturer.log
    );
    assert!(
        run.backend.has("sleep:3"),
        "final search should find the template after wait timeout: {:?}",
        run.backend.log
    );
    assert!(run.var("foundX").is_some());
}

#[test]
fn image_search_repeat_while_found_then_stops() {
    let tmpl = patterned_rgba(10, 10, 22);
    let mut hit = RgbaImage::from_pixel(50, 50, Rgba([10, 10, 10, 255]));
    stamp_rgba(&mut hit, &tmpl, 12, 14);
    let miss = RgbaImage::from_pixel(50, 50, Rgba([10, 10, 10, 255]));

    let run = SearchFixture::frames(vec![hit], Some(miss))
        .item("Prog~Item", &[&tmpl], None)
        .close_matches(8)
        .run(vec![image_search(sqyre_domain::ImageSearchData {
            name: "loop".into(),
            detection: sqyre_domain::DetectionBranch {
                wait: while_found(1, 5),
                subactions: vec![sqyre_domain::Action::new(ActionKind::timed_wait(
                    ScalarValue::Int(9),
                ))],
                ..Default::default()
            },
            ..search_data(&["Prog~Item"], 0.7)
        })]);

    let child_waits = run
        .backend
        .log
        .iter()
        .filter(|e| e.as_str() == "sleep:9")
        .count();
    assert_eq!(
        child_waits, 1,
        "expected one child run then stop: {:?}",
        run.backend.log
    );
}

#[test]
fn image_search_multi_variant_matches_either_template() {
    let first = patterned_rgba(10, 10, 1);
    let second = patterned_rgba(10, 10, 90);

    // Screen contains only the named Alt variant.
    let mut search = RgbaImage::from_pixel(50, 50, Rgba([40, 40, 40, 255]));
    stamp_rgba(&mut search, &second, 15, 18);

    let run = SearchFixture::new(search)
        .item(
            "Prog~Item",
            &[&first],
            Some(item_meta("Item", 3, 1, 1, &[])),
        )
        .variant("Prog~Item", "Alt", &second)
        .close_matches(8)
        .run(vec![image_search(sqyre_domain::ImageSearchData {
            name: "multi".into(),
            detection: sqyre_domain::DetectionBranch {
                coords: coords_xy("foundX", "foundY"),
                subactions: vec![sqyre_domain::Action::new(ActionKind::timed_wait(
                    ScalarValue::Int(2),
                ))],
                ..Default::default()
            },
            ..search_data(&["Prog~Item"], 0.7)
        })]);

    assert!(
        run.backend.has("sleep:2"),
        "expected match via Alt variant: {:?}",
        run.backend.log
    );
    assert_eq!(run.var("StackMax"), Some("3".into()));
    assert_eq!(run.var("VariantName"), Some("Alt".into()));
    let lines = run.lines();
    assert!(
        lines.iter().any(|l| l.contains("Prog~Item~Alt")),
        "expected named variant in logs: {lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.contains("Total # found:")),
        "{lines:?}"
    );
}

#[test]
fn image_search_uses_mask_path_when_present() {
    let tmpl = patterned_rgba(10, 10, 7);
    // Full-white mask (all pixels active) — exercises mask load/cache path.
    let mask = RgbaImage::from_pixel(10, 10, Rgba([255, 255, 255, 255]));
    let mut search = RgbaImage::from_pixel(50, 50, Rgba([20, 20, 20, 255]));
    stamp_rgba(&mut search, &tmpl, 15, 18);

    let run = SearchFixture::new(search)
        .item("Prog~Item", &[&tmpl], None)
        .mask("Prog~Item", &mask)
        .close_matches(8)
        .run(vec![image_search(sqyre_domain::ImageSearchData {
            name: "masked".into(),
            detection: sqyre_domain::DetectionBranch {
                coords: coords_xy("foundX", "foundY"),
                subactions: vec![sqyre_domain::Action::new(ActionKind::timed_wait(
                    ScalarValue::Int(5),
                ))],
                ..Default::default()
            },
            ..search_data(&["Prog~Item"], 0.7)
        })]);

    assert!(
        run.backend.has("sleep:5"),
        "match with mask path should succeed: {:?}",
        run.backend.log
    );
    assert!(run.var("foundX").is_some());
}

#[test]
fn image_search_variant_early_exit_skips_later_variants_after_hit() {
    let default_tmpl = patterned_rgba(10, 10, 11);
    let alt_tmpl = patterned_rgba(10, 10, 90);
    let mut search = RgbaImage::from_pixel(50, 50, Rgba([40, 40, 40, 255]));
    stamp_rgba(&mut search, &default_tmpl, 15, 18);

    let run = SearchFixture::new(search)
        .item(
            "Prog~Item",
            &[&default_tmpl],
            Some(item_meta("Item", 1, 1, 1, &[])),
        )
        .variant("Prog~Item", "Alt", &alt_tmpl)
        .close_matches(8)
        .run(vec![multi_variant_search()]);
    assert!(
        run.backend.has("sleep:2"),
        "Default variant should match: {:?}",
        run.backend.log
    );
    let lines = run.lines();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("Prog~Item") && l.contains("match")),
        "{lines:?}"
    );
    assert!(
        lines.iter().all(|l| !l.contains("Prog~Item~Alt")),
        "Alt must not run after Default hits: {lines:?}"
    );
}

#[test]
fn image_search_variant_exit_early_disabled_tries_all_variants() {
    let default_tmpl = patterned_rgba(10, 10, 11);
    let alt_tmpl = patterned_rgba(10, 10, 90);
    let mut search = RgbaImage::from_pixel(50, 50, Rgba([40, 40, 40, 255]));
    stamp_rgba(&mut search, &default_tmpl, 15, 18);

    let run = SearchFixture::new(search)
        .item(
            "Prog~Item",
            &[&default_tmpl],
            Some(item_meta("Item", 1, 1, 1, &[])),
        )
        .variant("Prog~Item", "Alt", &alt_tmpl)
        .close_matches(8)
        .variant_exit_early(false)
        .run(vec![multi_variant_search()]);
    assert!(
        run.backend.has("sleep:2"),
        "Default variant should match: {:?}",
        run.backend.log
    );
    let lines = run.lines();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("Prog~Item") && l.contains("match")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("Prog~Item~Alt") && l.contains("matching")),
        "Alt must still be tried when exit-early is off: {lines:?}"
    );
}

/// "multi" search on `Prog~Item` that writes foundX/foundY and waits 2 ms on a hit.
fn multi_variant_search() -> Action {
    image_search(sqyre_domain::ImageSearchData {
        name: "multi".into(),
        detection: sqyre_domain::DetectionBranch {
            coords: coords_xy("foundX", "foundY"),
            subactions: vec![wait_child(2)],
            ..Default::default()
        },
        ..search_data(&["Prog~Item"], 0.7)
    })
}

#[test]
fn image_search_plane_flip_horizontal_matches_mirrored_stamp() {
    // Asymmetric so upright ≠ horizontal mirror.
    let tmpl = patterned_rgba(12, 10, 77);
    let flipped = {
        let mut img = RgbaImage::new(tmpl.width(), tmpl.height());
        for (x, y, p) in tmpl.enumerate_pixels() {
            img.put_pixel(tmpl.width() - 1 - x, y, *p);
        }
        img
    };
    let mut search = RgbaImage::from_pixel(60, 50, Rgba([18, 18, 18, 255]));
    stamp_rgba(&mut search, &flipped, 20, 16);

    let run_flip = |name: &str, plane_flip| {
        SearchFixture::new(search.clone())
            .item(
                "Prog~Arrow",
                &[&tmpl],
                Some(item_meta("Arrow", 1, 1, 1, &[])),
            )
            .close_matches(8)
            .run(vec![image_search(sqyre_domain::ImageSearchData {
                name: name.into(),
                plane_flip,
                detection: sqyre_domain::DetectionBranch {
                    subactions: vec![wait_child(1)],
                    else_actions: vec![wait_child(9)],
                    ..Default::default()
                },
                ..search_data(&["Prog~Arrow"], 0.85)
            })])
    };

    // Upright template must miss the mirrored stamp.
    let miss = run_flip("no-flip", sqyre_domain::PlaneFlip::None);
    assert!(
        miss.backend.has("sleep:9"),
        "upright search should miss mirrored stamp: {:?}",
        miss.backend.log
    );

    // Flipped template should hit.
    let hit = run_flip("flip-h", sqyre_domain::PlaneFlip::Horizontal);
    assert!(
        hit.backend.has("sleep:1"),
        "horizontal plane flip should match mirrored stamp: {:?}",
        hit.backend.log
    );
}
