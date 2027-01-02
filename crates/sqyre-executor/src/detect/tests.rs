use crate::test_support::{
    action, failed, ms, nz, with_general, Event, FlakyCapturer, Harness, DESKTOP,
};
use crate::ActionError;

use parking_lot::Mutex;
use sqyre_domain::{
    Action, ActionKind, ActionType, ColorSource, CoordRef, CoordinateOutputs, DetectionBranch,
    EntityName, GridSize, Item, ItemRef, Mask, MaskShape, Millis, Move, NameKey, RepeatMode, Rgb,
    ScalarValue, Seconds, SetVariable, VariableAssignment,
};
use sqyre_ports::test_support::{ScriptedOcr, ScriptedPixels, ScriptedSearch, SolidCapturer};
use sqyre_ports::{
    Capture, CaptureError, DesktopRect, Freshness, HeldSpan, Hit, ImageBuf, Ocr as OcrPort,
    OcrError, OcrFinds, OcrInput, OcrOutput, OcrTarget, OcrWord, PixelInput, PixelSearch,
    ScreenCapturer, SearchError,
};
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
            sqyre_domain::NameKey::of("Game"),
            sqyre_domain::NameKey::of("Gem"),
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
    let twice = action(ActionKind::Loop(sqyre_domain::Loop {
        count: Some(sqyre_domain::Count::Times(2)),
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
    let twice = action(ActionKind::Loop(sqyre_domain::Loop {
        count: Some(sqyre_domain::Count::Times(2)),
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

fn hit(x: i32, y: i32, size: (u32, u32)) -> sqyre_ports::SearchOutput {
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
fn a_masked_item_is_searched_with_its_mask_and_skipped_when_nothing_is_left() {
    let mut h = harness();
    let round = Mask {
        shape: MaskShape::Circle,
        ..Mask::default()
    };
    let game = h
        .catalog
        .programs
        .get_mut(&NameKey::of("Game"))
        .expect("Game");
    game.masks.insert(EntityName::new("Round"), round.clone());
    game.items.insert(
        EntityName::new("Gem"),
        Item {
            mask: EntityName::new("Round"),
            ..Item::default()
        },
    );
    let nothing_left = |icon: &str| {
        Err(SearchError::MaskLeavesNothing {
            path: PathBuf::from(icon),
        })
    };
    let search = Arc::new(ScriptedSearch::new(vec![
        nothing_left("Gem.png"),
        Ok(ScriptedSearch::nothing()),
        nothing_left("Gem.png"),
        Ok(hit(10, 20, (8, 6))),
    ]));
    h.templates = search.clone();
    let a = image(until(None, Some(10)));
    h.run(vec![start_count(), a.clone()]).expect("runs");
    assert_eq!(search.masks(), vec![Some(round); 4]);
    assert_eq!(h.var("VariantName").as_deref(), Some("Gold"));
    let lines = h.lines(&a);
    let said: Vec<_> = lines
        .iter()
        .filter(|l| l.contains("mask leaves nothing"))
        .collect();
    assert_eq!(
        said,
        ["Game~Gem: the item's mask leaves nothing of the icon Gem.png to look for"],
        "said once in two looks"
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

/// A desktop whose red tells the 20-pixel column a place is in.
struct Columns(SolidCapturer);

impl ScreenCapturer for Columns {
    fn hold(&self) -> HeldSpan {
        self.0.hold()
    }

    fn virtual_bounds(&self) -> Result<DesktopRect, CaptureError> {
        self.0.virtual_bounds()
    }

    fn capture(&self, rect: DesktopRect, freshness: Freshness) -> Result<Capture, CaptureError> {
        let mut capture = self.0.capture(rect, freshness)?;
        let columns = (0..rect.h).flat_map(|_| rect.x..rect.x + rect.w);
        let rgb: Vec<u8> = columns.flat_map(|x| [(x / 20) as u8, 0, 0]).collect();
        capture.image = ImageBuf::new(capture.image.width(), capture.image.height(), rgb)
            .expect("the same size");
        Ok(capture)
    }

    fn set_buttons_in_detection(&self, include: bool) {
        self.0.set_buttons_in_detection(include);
    }
}

/// An Image Search for `items`, one icon file each, over a row of `cols`
/// 20-pixel cells, answered by the icon and the column it is looked for in.
fn over_cells(
    items: &[&str],
    cols: u32,
    found: impl Fn(&str, u8) -> bool + Send + Sync + 'static,
) -> (Harness, Action) {
    let mut h = harness();
    let right = 20 * i32::try_from(cols).expect("few");
    h.program("Game", &[], &[("Bag", (0, 0, right, 20), (1, cols))]);
    h.capturer = Arc::new(Columns(SolidCapturer::new(DESKTOP, [0, 0, 0])));
    h.templates = Arc::new(ScriptedSearch::by(move |input| {
        let icon = input.template.file_stem().and_then(|stem| stem.to_str());
        let [column, ..] = input.region.pixel(0, 0).expect("a pixel");
        if found(icon.expect("a name"), column) {
            hit(1, 1, (4, 4))
        } else {
            ScriptedSearch::nothing()
        }
    }));
    let mut a = image(|_| {});
    let ActionKind::ImageSearch(s) = &mut a.kind else {
        unreachable!()
    };
    s.targets = Vec::new();
    for item in items {
        add_icon(&mut h, item);
        s.targets.push(ItemRef::parse(&format!("Game~{item}")));
    }
    s.detection.search_area = CoordRef::parse(&format!("Game~Bag@1,1-1,{cols}"));
    (h, a)
}

fn add_icon(h: &mut Harness, item: &str) {
    h.catalog.variant_files.insert(
        (
            sqyre_domain::NameKey::of("Game"),
            sqyre_domain::NameKey::of(item),
        ),
        vec![PathBuf::from(format!("{item}.png"))],
    );
}

#[test]
fn over_cells_a_found_block_claims_its_cells() {
    let (h, a) = over_cells(&["Gem", "Ore"], 2, |icon, column| {
        icon == "Gem" && column == 0
    });
    h.run(vec![start_count(), a]).expect("runs");
    assert_eq!(
        h.templates.asked(),
        [
            PathBuf::from("Gem.png"),
            PathBuf::from("Gem.png"),
            PathBuf::from("Ore.png")
        ],
        "two cells for the first item; the second skips the cell it claimed"
    );
    assert_eq!(h.var("Count").as_deref(), Some("1"));
    assert_eq!(h.var("X").as_deref(), Some("3"));
}

#[test]
fn every_item_is_looked_for_in_the_same_cut_of_a_cell() {
    let (mut h, a) = over_cells(&["Gem", "Ore", "Coal"], 4, |_, _| false);
    let regions = Arc::new(Mutex::new(Vec::<ImageBuf>::new()));
    let seen = Arc::clone(&regions);
    h.templates = Arc::new(ScriptedSearch::by(move |input| {
        seen.lock().push(input.region.clone());
        ScriptedSearch::nothing()
    }));
    h.run(vec![a]).expect("runs");
    let regions = regions.lock();
    assert_eq!(regions.len(), 12, "three items in four cells");
    let cuts: std::collections::HashSet<_> = regions.iter().map(ImageBuf::pixels_id).collect();
    assert_eq!(cuts.len(), 4, "one a cell");
}

#[test]
fn blocks_of_one_item_that_share_a_cell_are_one_find() {
    let (mut h, a) = over_cells(&["Gem"], 4, |_, column| column > 0);
    let wide = Item {
        cols: GridSize::new(nz(2)),
        ..Item::default()
    };
    let game = h
        .catalog
        .programs
        .get_mut(&sqyre_domain::NameKey::of("Game"));
    game.expect("the program")
        .items
        .insert(EntityName::new("Gem"), wide);
    h.run(vec![start_count(), a.clone()]).expect("runs");
    assert_eq!(h.var("Count").as_deref(), Some("1"));
    assert_eq!(h.var("X").as_deref(), Some("23"), "the first block found");
    let logged = h.lines(&a);
    let blocks = logged.iter().filter(|line| line.contains(" found, best"));
    assert_eq!(blocks.count(), 2, "none of the block it overlaps");
}

#[test]
fn items_searched_at_once_are_logged_and_found_in_their_order() {
    let mut h = harness();
    let names: Vec<String> = (10..30).map(|n| format!("Item{n}")).collect();
    let mut a = image(|_| {});
    let ActionKind::ImageSearch(s) = &mut a.kind else {
        unreachable!()
    };
    s.targets = Vec::new();
    for name in &names {
        add_icon(&mut h, name);
        s.targets.push(ItemRef::parse(&format!("Game~{name}")));
    }
    // The later an item, the sooner its search ends.
    h.templates = Arc::new(ScriptedSearch::by(|input| {
        let icon = input.template.to_string_lossy().into_owned();
        let at: u64 = icon[4..6].parse().expect("its number");
        std::thread::sleep(std::time::Duration::from_millis(30 - at));
        hit(0, 0, (4, 4))
    }));
    h.run(vec![start_count(), a.clone()]).expect("runs");
    let lines = h.lines(&a);
    let logged = lines.iter().filter_map(|line| {
        let (label, _) = line.split_once(" Original: ")?;
        label.strip_prefix("Game~")
    });
    assert_eq!(logged.collect::<Vec<_>>(), names);
    assert_eq!(h.var("Count").as_deref(), Some("20"));
}

#[test]
fn a_stop_during_an_image_search_ends_it_before_the_other_cells() {
    let (mut h, mut a) = over_cells(&["Gem"], 40, |_, _| false);
    let stop = Arc::clone(&h.stop);
    h.templates = Arc::new(ScriptedSearch::by(move |_| {
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        ScriptedSearch::nothing()
    }));
    let ActionKind::ImageSearch(s) = &mut a.kind else {
        unreachable!()
    };
    s.detection.else_actions = vec![count_up()];
    h.run(vec![start_count(), a.clone()])
        .expect("a stop is not an error");
    let begun = h.templates.asked().len();
    assert!(
        begun <= rayon::current_num_threads(),
        "only the searches already begun: {begun}"
    );
    assert_eq!(h.var("Count").as_deref(), Some("0"));
    let lines = h.lines(&a);
    let ended = |line: &String| line.contains("Miss") || line.contains("Found");
    assert!(!lines.iter().any(ended), "{lines:?}");
}

#[test]
fn a_stop_during_a_wait_until_gone_is_not_the_target_gone() {
    let mut h = harness();
    let (stop, looks) = (Arc::clone(&h.stop), std::sync::atomic::AtomicUsize::new(0));
    h.templates = Arc::new(ScriptedSearch::by(move |_| {
        use std::sync::atomic::Ordering::SeqCst;
        if looks.fetch_add(1, SeqCst) == 0 {
            return hit(0, 0, (4, 4));
        }
        stop.store(true, SeqCst);
        ScriptedSearch::nothing()
    }));
    let a = image(|d| {
        d.wait.repeat_mode = RepeatMode::WaitWhileFound;
        d.wait.wait_til_found_seconds = Seconds(Some(5.0));
        d.else_actions = vec![count_up()];
    });
    h.run(vec![start_count(), a.clone()]).expect("a stop");
    assert_eq!(h.templates.asked().len(), 2, "not the second variant");
    assert_eq!(h.var("Count").as_deref(), Some("0"));
    assert!(!h.lines(&a).iter().any(|l| l.contains("Found nothing")));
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

/// A search that keeps the images it was given and finds every place it is
/// told to.
#[derive(Default)]
struct Shown {
    images: Mutex<Vec<ImageBuf>>,
    finds: Vec<(i32, i32)>,
}

impl PixelSearch for Shown {
    fn find(&self, input: &PixelInput<'_>) -> Vec<(i32, i32)> {
        self.images.lock().push(input.region.clone());
        self.finds.clone()
    }
}

impl OcrPort for Shown {
    fn installed(&self) -> bool {
        true
    }

    fn recognize(&self, input: &OcrInput<'_>) -> Result<OcrOutput, OcrError> {
        self.images.lock().push(input.region.clone());
        Ok(OcrOutput {
            words: Vec::new(),
            steps: Vec::new(),
        })
    }

    fn find(&self, _words: &[OcrWord], _target: &OcrTarget<'_>) -> Result<OcrFinds, OcrError> {
        Ok(OcrFinds {
            rects: Vec::new(),
            in_text: false,
        })
    }
}

/// Cells 1 and 3 of a row of three are selected, 20 pixels each.
#[test]
fn ocr_and_find_pixel_leave_out_the_cells_between_the_selected_ones() {
    let shown = Arc::new(Shown {
        finds: vec![(5, 5), (25, 5), (45, 5)],
        ..Shown::default()
    });
    let mut h = harness();
    h.program("Game", &[], &[("Bag", (0, 0, 60, 20), (1, 3))]);
    h.capturer = Arc::new(Columns(SolidCapturer::new(DESKTOP, [0, 0, 0])));
    h.pixels = shown.clone();
    h.ocr = shown.clone();
    let over = |cells: &str| {
        let area = CoordRef::parse(&format!("Game~Bag@{cells}"));
        let find = pixel(|d| d.search_area = area.clone());
        vec![start_count(), find, ocr("x", |d| d.search_area = area)]
    };
    h.run(over("1,1+1,3")).expect("runs");
    assert_eq!(h.var("Count").as_deref(), Some("2"), "none in the hole");
    let column = |image: &ImageBuf, x| image.pixel(x, 5).expect("inside");
    let furthest_from_white = [0, 0, 0];
    for (image, hole) in shown
        .images
        .lock()
        .iter()
        .zip([furthest_from_white, [255; 3]])
    {
        assert_eq!(column(image, 5), [0, 0, 0]);
        assert_eq!(column(image, 25), hole);
        assert_eq!(column(image, 45), [2, 0, 0]);
    }

    shown.images.lock().clear();
    h.run(over("1,1-1,3")).expect("runs");
    assert_eq!(
        h.var("Count").as_deref(),
        Some("3"),
        "a filled block has no hole"
    );
    for image in shown.images.lock().iter() {
        assert_eq!(column(image, 25), [1, 0, 0]);
    }
}

#[test]
fn an_ocr_without_text_recognition_ends_the_run_instead_of_missing() {
    let mut h = harness();
    h.ocr = Arc::new(sqyre_ports::test_support::FakeParts::default());
    let error = h.run(vec![ocr("start", |_| {})]).expect_err("fails");
    let crate::RunError::Action { source, .. } = error else {
        panic!("{error}");
    };
    assert!(matches!(
        *source,
        crate::ActionError::Ocr(OcrError::NotInstalled)
    ));
}
