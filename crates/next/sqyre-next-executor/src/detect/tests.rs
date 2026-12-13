use crate::test_support::{action, failed, ms, nz, with_general, Event, FlakyCapturer, Harness};
use crate::ActionError;

use sqyre_next_domain::{
    Action, ActionKind, ActionType, ColorSource, CoordRef, CoordinateOutputs, DetectionBranch,
    EntityName, ItemRef, Millis, Move, RepeatMode, Rgb, ScalarValue, Seconds, SetVariable,
    VariableAssignment,
};
use sqyre_next_ports::test_support::{ScriptedOcr, ScriptedPixels, ScriptedSearch};
use sqyre_next_ports::{DesktopRect, Freshness, Hit, OcrOutput, OcrWord};
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::Arc;

fn count_up() -> Action {
    action(ActionKind::SetVariable(SetVariable {
        assignments: vec![VariableAssignment::new(
            "Count",
            ScalarValue::String("{Count} + 1".into()),
        )],
    }))
}

fn start_count() -> Action {
    action(ActionKind::SetVariable(SetVariable {
        assignments: vec![VariableAssignment::new("Count", ScalarValue::Int(0))],
    }))
}

/// A Find Pixel over the test area that counts its finds into `Count`.
fn pixel(wait: impl FnOnce(&mut DetectionBranch)) -> Action {
    let mut a = Action::blank(ActionType::FindPixel);
    let ActionKind::FindPixel(find) = &mut a.kind else {
        unreachable!("a Find Pixel")
    };
    find.target_color = ColorSource::Rgb(Rgb::WHITE);
    branch(&mut find.detection);
    wait(&mut find.detection);
    a
}

fn branch(d: &mut DetectionBranch) {
    d.search_area = CoordRef::parse("Game~Area");
    d.subactions = vec![count_up()];
    d.coords = CoordinateOutputs {
        output_x_variable: EntityName::new("X"),
        output_y_variable: EntityName::new("Y"),
    };
}

fn image(wait: impl FnOnce(&mut DetectionBranch)) -> Action {
    let mut a = Action::blank(ActionType::ImageSearch);
    let ActionKind::ImageSearch(search) = &mut a.kind else {
        unreachable!("an Image Search")
    };
    search.targets = vec![ItemRef::parse("Game~Gem")];
    branch(&mut search.detection);
    wait(&mut search.detection);
    a
}

fn ocr(target: &str, wait: impl FnOnce(&mut DetectionBranch)) -> Action {
    let mut a = Action::blank(ActionType::Ocr);
    let ActionKind::Ocr(o) = &mut a.kind else {
        unreachable!("an OCR")
    };
    o.target = target.into();
    o.output_variable = EntityName::new("Text");
    branch(&mut o.detection);
    wait(&mut o.detection);
    a
}

fn until(seconds: Option<f64>, interval: Option<u32>) -> impl FnOnce(&mut DetectionBranch) {
    move |d| {
        d.wait.repeat_mode = RepeatMode::WaitUntilFound;
        d.wait.wait_til_found_seconds = Seconds(seconds);
        d.wait.wait_til_found_interval_ms = Millis(interval.map(nz));
    }
}

fn repeat(mode: RepeatMode, max: Option<u32>) -> impl FnOnce(&mut DetectionBranch) {
    move |d| {
        d.wait.repeat_mode = mode;
        d.wait.wait_til_found_interval_ms = Millis(Some(nz(10)));
        d.wait.max_iterations = max.map(nz);
    }
}

fn harness() -> Harness {
    let mut h = Harness::new();
    h.program("Game", &[], &[("Area", (100, 100, 300, 200), (1, 1))]);
    h.catalog.variant_files.insert(
        (
            sqyre_next_domain::NameKey::of("Game"),
            sqyre_next_domain::NameKey::of("Gem"),
        ),
        vec![PathBuf::from("Gem.png"), PathBuf::from("Gem~Gold.png")],
    );
    h
}

fn attempts(h: &Harness, a: &Action) -> usize {
    h.lines(a).iter().filter(|l| l.contains("Attempt")).count()
}

fn sleeps(h: &Harness) -> Vec<Event> {
    h.timeline
        .events()
        .into_iter()
        .filter(|e| matches!(e, Event::Slept(_)))
        .collect()
}

fn pixels(answers: Vec<Vec<(i32, i32)>>) -> Arc<ScriptedPixels> {
    Arc::new(ScriptedPixels::new(answers))
}

#[test]
fn the_three_searches_wait_and_time_out_alike() {
    for a in [
        pixel(until(Some(0.5), Some(100))),
        image(until(Some(0.5), Some(100))),
        ocr("Start", until(Some(0.5), Some(100))),
    ] {
        let h = harness();
        h.run(vec![a.clone()]).expect("a miss is not an error");
        assert_eq!(
            sleeps(&h),
            [ms(100), ms(100), ms(100), ms(100), ms(100)],
            "{a:?}"
        );
        assert_eq!(
            attempts(&h, &a),
            6,
            "the first look, four more, one after the time out"
        );
    }
}

#[test]
fn a_timed_out_wait_looks_once_more() {
    let mut h = harness();
    h.pixels = pixels(vec![vec![]; 5].into_iter().chain([vec![(4, 6)]]).collect());
    let a = pixel(until(Some(0.5), Some(100)));
    h.run(vec![start_count(), a.clone()]).expect("runs");
    assert_eq!(
        h.var("Count").as_deref(),
        Some("1"),
        "the last look found it"
    );
    assert_eq!(
        (h.var("X").as_deref(), h.var("Y").as_deref()),
        (Some("104"), Some("106"))
    );
}

#[test]
fn an_empty_output_writes_nothing() {
    let mut h = harness();
    h.pixels = pixels(vec![vec![(1, 1)]]);
    let mut a = pixel(|_| {});
    let ActionKind::FindPixel(find) = &mut a.kind else {
        unreachable!()
    };
    find.detection.coords.output_y_variable = EntityName::new("");
    h.run(vec![start_count(), a]).expect("runs");
    assert_eq!(h.var("X").as_deref(), Some("101"));
    assert!(h.vars.snapshot().iter().all(|(n, _)| !n.is_empty()));

    let mut h = harness();
    let mut a = ocr("", |_| {});
    let ActionKind::Ocr(o) = &mut a.kind else {
        unreachable!()
    };
    o.output_variable = EntityName::new("");
    h.ocr = Arc::new(ScriptedOcr::new(Vec::new()));
    h.run(vec![start_count(), a]).expect("runs");
    assert!(h.vars.snapshot().iter().all(|(n, _)| !n.is_empty()));
}

#[test]
fn a_capture_or_resolve_failure_is_a_logged_miss_and_is_retried() {
    let mut h = harness();
    h.capturer = Arc::new(FlakyCapturer::new(2));
    h.pixels = pixels(vec![vec![(0, 0)]]);
    let a = pixel(until(None, Some(10)));
    h.run(vec![start_count(), a.clone()])
        .expect("a failure is a miss");
    assert_eq!(h.var("Count").as_deref(), Some("1"));
    assert_eq!(
        h.lines(&a)
            .iter()
            .filter(|l| l.starts_with("Miss:"))
            .count(),
        2
    );

    let h = harness();
    let mut a = pixel(|_| {});
    let ActionKind::FindPixel(find) = &mut a.kind else {
        unreachable!()
    };
    find.detection.search_area = CoordRef::parse("{Nowhere}");
    find.detection.else_actions = vec![count_up()];
    a.flags.else_enabled = Some(true);
    h.run(vec![start_count(), a.clone()]).expect("not an abort");
    assert_eq!(h.var("Count").as_deref(), Some("1"), "the miss ran else");
    assert!(h.lines(&a).iter().any(|l| l.contains("Nowhere")));
}

#[test]
fn a_blank_detection_searches_the_general_center_square() {
    let mut h = harness();
    with_general(&mut h);
    let capturer = Arc::new(FlakyCapturer::new(0));
    h.capturer = capturer.clone();
    h.run(vec![Action::blank(ActionType::FindPixel)])
        .expect("runs");
    let asked = capturer.asked.lock().clone();
    assert_eq!(asked[0].0, DesktopRect::new(250, 200, 500, 400));
}

#[test]
fn a_search_reuses_an_unchanged_frame_and_input_takes_a_fresh_one() {
    let mut h = harness();
    let capturer = Arc::new(FlakyCapturer::new(0));
    h.capturer = capturer.clone();
    h.pixels = pixels(vec![vec![(2, 2)]]);
    let a = pixel(|_| {});
    let twice = action(ActionKind::Loop(sqyre_next_domain::Loop {
        count: Some(sqyre_next_domain::Count::Times(2)),
        name: "twice".into(),
        condition: None,
        subactions: vec![a.clone()],
    }));
    h.run(vec![start_count(), twice]).expect("runs");
    assert_eq!(
        h.var("Count").as_deref(),
        Some("2"),
        "the second pass reused the find"
    );
    let fresh: Vec<Freshness> = capturer.asked.lock().iter().map(|(_, f)| *f).collect();
    assert_eq!(fresh, [Freshness::Fresh, Freshness::Latest]);
    assert!(h.lines(&a).iter().any(|l| l.contains("has not changed")));

    let mut h = harness();
    let capturer = Arc::new(FlakyCapturer::new(0));
    h.capturer = capturer.clone();
    h.pixels = pixels(vec![vec![(2, 2)]]);
    h.program(
        "Game",
        &[("Spot", 1, 1)],
        &[("Area", (100, 100, 300, 200), (1, 1))],
    );
    let moved = action(ActionKind::Move(Move {
        point: CoordRef::parse("Game~Spot"),
        smooth: false,
        smooth_low: 0.0,
        smooth_high: 0.0,
        smooth_delay_ms: Millis(0),
    }));
    let twice = action(ActionKind::Loop(sqyre_next_domain::Loop {
        count: Some(sqyre_next_domain::Count::Times(2)),
        name: "twice".into(),
        condition: None,
        subactions: vec![pixel(|_| {}), moved],
    }));
    h.run(vec![start_count(), twice]).expect("runs");
    let fresh: Vec<Freshness> = capturer.asked.lock().iter().map(|(_, f)| *f).collect();
    assert_eq!(
        fresh,
        [Freshness::Fresh, Freshness::Fresh],
        "the move may change the screen"
    );
    assert_eq!(
        h.var("Count").as_deref(),
        Some("1"),
        "the fresh frame was searched again"
    );
}

#[test]
fn a_colour_variable_that_holds_no_colour_is_a_run_error() {
    let h = harness();
    let mut a = pixel(|_| {});
    let ActionKind::FindPixel(find) = &mut a.kind else {
        unreachable!()
    };
    find.target_color = ColorSource::parse("{Shade}");
    let set = action(ActionKind::SetVariable(SetVariable {
        assignments: vec![VariableAssignment::new(
            "Shade",
            ScalarValue::String("red".into()),
        )],
    }));
    let err = h.run(vec![set, a]).expect_err("not a colour");
    assert!(
        matches!(failed(&err), ActionError::NotAColour { .. }),
        "{err:?}"
    );
}

#[test]
fn a_wait_without_seconds_has_no_limit_and_zero_seconds_looks_once() {
    let mut h = harness();
    h.pixels = pixels(vec![vec![]; 30].into_iter().chain([vec![(0, 0)]]).collect());
    let a = pixel(until(None, Some(10)));
    h.run(vec![start_count(), a.clone()]).expect("runs");
    assert_eq!(h.var("Count").as_deref(), Some("1"));
    assert_eq!(
        sleeps(&h).len(),
        30,
        "it kept looking past any default limit"
    );

    let h = harness();
    let a = pixel(until(Some(0.0), Some(10)));
    h.run(vec![a.clone()]).expect("runs");
    assert_eq!(attempts(&h, &a), 1);
    assert!(sleeps(&h).is_empty());
}

#[test]
fn the_pause_between_looks_is_the_actions_else_the_platforms() {
    let h = harness();
    h.run(vec![pixel(until(Some(0.09), Some(30)))])
        .expect("runs");
    assert_eq!(sleeps(&h), [ms(30), ms(30), ms(30)]);

    let h = harness();
    h.run(vec![pixel(until(Some(0.2), None))]).expect("runs");
    assert_eq!(
        sleeps(&h),
        [ms(100), ms(100)],
        "the harness platform's 100 ms"
    );
}

#[test]
fn a_repeat_makes_at_most_its_max_iterations_else_the_loop_limit() {
    let h = harness();
    let a = pixel(repeat(RepeatMode::RepeatUntilFound, Some(3)));
    h.run(vec![a.clone()]).expect("runs");
    assert_eq!(attempts(&h, &a), 3);

    let mut h = harness();
    h.options.loop_limit = NonZeroU32::new(4).expect("4");
    let a = pixel(repeat(RepeatMode::RepeatUntilFound, None));
    h.run(vec![a.clone()]).expect("runs");
    assert_eq!(attempts(&h, &a), 4);
}

#[test]
fn repeat_while_found_runs_the_branch_per_pass_and_else_once_at_the_miss() {
    let mut h = harness();
    h.pixels = pixels(vec![vec![(0, 0)], vec![(0, 0)]]);
    let mut a = pixel(repeat(RepeatMode::RepeatWhileFound, None));
    let ActionKind::FindPixel(find) = &mut a.kind else {
        unreachable!()
    };
    find.detection.else_actions = vec![action(ActionKind::SetVariable(SetVariable {
        assignments: vec![VariableAssignment::new("Gone", ScalarValue::Int(1))],
    }))];
    a.flags.else_enabled = Some(true);
    h.run(vec![start_count(), a.clone()]).expect("runs");
    assert_eq!(h.var("Count").as_deref(), Some("2"));
    assert_eq!(h.var("Gone").as_deref(), Some("1"));
    assert_eq!(h.var("X"), None, "a miss clears the outputs");
    assert_eq!(attempts(&h, &a), 3);
}

#[test]
fn a_stop_ends_a_detection_wait_promptly() {
    let h = harness();
    h.stop_after_sleeps(3);
    let a = pixel(until(None, Some(10)));
    h.run(vec![a.clone(), start_count()])
        .expect("a stop is not an error");
    assert_eq!(attempts(&h, &a), 3);
    assert_eq!(h.var("Count"), None);
}

#[test]
fn finds_run_the_branch_in_row_order_and_the_outputs_end_at_the_first() {
    let mut h = harness();
    h.pixels = pixels(vec![vec![(50, 10), (10, 12), (30, 40)]]);
    let mut a = pixel(|_| {});
    let ActionKind::FindPixel(find) = &mut a.kind else {
        unreachable!()
    };
    find.detection.subactions = vec![action(ActionKind::SetVariable(SetVariable {
        assignments: vec![VariableAssignment::new(
            "Seen",
            ScalarValue::String("{Seen}{X},".into()),
        )],
    }))];
    let seen = action(ActionKind::SetVariable(SetVariable {
        assignments: vec![VariableAssignment::new(
            "Seen",
            ScalarValue::String(String::new()),
        )],
    }));
    h.run(vec![seen, a]).expect("runs");
    assert_eq!(h.var("Seen").as_deref(), Some("110,150,130,"));
    assert_eq!(h.var("X").as_deref(), Some("110"));
}

fn hit(x: i32, y: i32, size: (u32, u32)) -> sqyre_next_ports::SearchOutput {
    let mut out = ScriptedSearch::nothing();
    out.hits = vec![Hit { x, y, score: 0.9 }];
    out.template_size = size;
    out
}

#[test]
fn an_image_find_lies_at_the_icons_centre_with_its_item_builtins() {
    let mut h = harness();
    h.options.variant_exit_early = false;
    let search = Arc::new(ScriptedSearch::new(vec![
        Ok(ScriptedSearch::nothing()),
        Ok(hit(10, 20, (8, 6))),
    ]));
    h.templates = search.clone();
    let a = image(|_| {});
    h.run(vec![start_count(), a]).expect("runs");
    assert_eq!(
        (h.var("X").as_deref(), h.var("Y").as_deref()),
        (Some("114"), Some("123"))
    );
    assert_eq!(h.var("VariantName").as_deref(), Some("Gold"));
    assert_eq!(h.var("ItemName").as_deref(), Some("Gem"));
    assert_eq!(h.var("ImagePixelWidth").as_deref(), Some("8"));
    assert_eq!(
        search.asked(),
        [PathBuf::from("Gem.png"), PathBuf::from("Gem~Gold.png")]
    );
}

#[test]
fn variant_early_exit_ends_an_items_search_at_its_first_find() {
    let mut h = harness();
    let search = Arc::new(ScriptedSearch::new(vec![Ok(hit(0, 0, (4, 4)))]));
    h.templates = search.clone();
    h.run(vec![start_count(), image(|_| {})]).expect("runs");
    assert_eq!(search.asked(), [PathBuf::from("Gem.png")]);
    assert_eq!(h.var("VariantName").as_deref(), Some("Original"));
}

#[test]
fn a_named_variant_searches_only_its_file() {
    let mut h = harness();
    let search = Arc::new(ScriptedSearch::new(Vec::new()));
    h.templates = search.clone();
    let mut a = image(|_| {});
    let ActionKind::ImageSearch(s) = &mut a.kind else {
        unreachable!()
    };
    s.targets = vec![ItemRef::parse("Game~Gem~gold")];
    h.run(vec![a]).expect("runs");
    assert_eq!(search.asked(), [PathBuf::from("Gem~Gold.png")]);
}

#[test]
fn over_cells_a_found_block_claims_its_cells() {
    let mut h = harness();
    h.program(
        "Game",
        &[],
        &[
            ("Area", (100, 100, 300, 200), (1, 1)),
            ("Bag", (0, 0, 40, 20), (1, 2)),
        ],
    );
    for item in ["Gem", "Ore"] {
        h.catalog.variant_files.insert(
            (
                sqyre_next_domain::NameKey::of("Game"),
                sqyre_next_domain::NameKey::of(item),
            ),
            vec![PathBuf::from(format!("{item}.png"))],
        );
    }
    let search = Arc::new(ScriptedSearch::new(vec![Ok(hit(1, 1, (4, 4)))]));
    h.templates = search.clone();
    let mut a = image(|_| {});
    let ActionKind::ImageSearch(s) = &mut a.kind else {
        unreachable!()
    };
    s.targets = vec![ItemRef::parse("Game~Gem"), ItemRef::parse("Game~Ore")];
    s.detection.search_area = CoordRef::parse("Game~Bag@1,1-1,2");
    h.run(vec![start_count(), a]).expect("runs");
    assert_eq!(
        search.asked().len(),
        3,
        "two cells for the first item; the second skips the cell it claimed"
    );
    assert_eq!(
        search.asked(),
        [
            PathBuf::from("Gem.png"),
            PathBuf::from("Gem.png"),
            PathBuf::from("Ore.png")
        ]
    );
    assert_eq!(h.var("Count").as_deref(), Some("1"));
    assert_eq!(h.var("X").as_deref(), Some("3"));
}

fn word(text: &str, x: i32) -> OcrWord {
    OcrWord {
        text: text.into(),
        rect: DesktopRect::new(x, 2, 10, 4),
    }
}

#[test]
fn ocr_finds_its_target_in_word_boxes_or_at_the_centre() {
    let read = |words: Vec<OcrWord>| {
        Ok(OcrOutput {
            words,
            steps: Vec::new(),
        })
    };
    let mut h = harness();
    h.ocr = Arc::new(ScriptedOcr::new(vec![read(vec![
        word("Start", 0),
        word("start", 20),
    ])]));
    h.run(vec![start_count(), ocr("start", |_| {})])
        .expect("runs");
    assert_eq!(h.var("Count").as_deref(), Some("2"), "each word box");
    assert_eq!(h.var("X").as_deref(), Some("105"));
    assert_eq!(h.var("Text").as_deref(), Some("Start start"));

    let mut h = harness();
    h.ocr = Arc::new(ScriptedOcr::new(vec![read(vec![
        word("Sta", 0),
        word("rt", 20),
    ])]));
    h.run(vec![start_count(), ocr("a r", |_| {})])
        .expect("runs");
    assert_eq!(
        h.var("X").as_deref(),
        Some("200"),
        "read across boxes: the centre"
    );

    let mut h = harness();
    h.ocr = Arc::new(ScriptedOcr::new(Vec::new()));
    h.run(vec![start_count(), ocr("", |_| {})]).expect("runs");
    assert_eq!(
        (h.var("X").as_deref(), h.var("Y").as_deref()),
        (Some("200"), Some("150"))
    );

    let mut h = harness();
    h.ocr = Arc::new(ScriptedOcr::new(vec![
        read(vec![word("Start", 0)]),
        read(Vec::new()),
    ]));
    h.run(vec![
        start_count(),
        ocr("Start", |_| {}),
        ocr("Start", |_| {}),
    ])
    .expect("runs");
    assert_eq!(h.var("Text"), None, "a miss deletes the text");
}

#[test]
fn a_target_variable_expands_before_the_search() {
    let mut h = harness();
    h.ocr = Arc::new(ScriptedOcr::new(vec![Ok(OcrOutput {
        words: vec![word("Gold", 0)],
        steps: Vec::new(),
    })]));
    let set = action(ActionKind::SetVariable(SetVariable {
        assignments: vec![VariableAssignment::new(
            "Want",
            ScalarValue::String("gold".into()),
        )],
    }));
    h.run(vec![start_count(), set, ocr("{Want}", |_| {})])
        .expect("runs");
    assert_eq!(h.var("Count").as_deref(), Some("1"));
}
