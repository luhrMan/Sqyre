//! Tests of the Logs window: the action it follows and its rows.

use sqyre_ui::{App, Intent, Path, Segment};

use crate::test_support::{app_with_macro, macros_view};
use crate::view::overlays::LogDisplayRow;
use crate::SqyreApp;

/// The log being followed.
fn shown(app: &SqyreApp) -> &super::Following {
    app.logs.following.as_ref().expect("the window is open")
}

/// The Logs window follows its action: sections collapse,
/// finds pin, and Clear empties it (action-logs.md).
#[test]
fn logs_window_sections_finds_and_clear() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    use sqyre_ports::{ActionLogger, DesktopRect, LogEntry, LogFind};
    use sqyre_ui::test::TestKey;
    app.core
        .platform
        .shared
        .log
        .log(action_id, LogEntry::Section("Attempt 1".into()));
    app.core
        .platform
        .shared
        .log
        .log(action_id, LogEntry::Text("looking".into()));
    app.core.platform.shared.log.log(
        action_id,
        LogEntry::Finds {
            text: "found:".into(),
            finds: vec![LogFind {
                label: "Find #1".into(),
                detail: None,
                screen: DesktopRect::new(10, 20, 30, 40),
                context: None,
            }],
        },
    );
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.state_mut().apply(vec![Intent::Open(
        Path::action(action_id).child(Segment::Named("logs")),
    )]);
    harness.run_steps(3);
    assert!(
        harness.has_label_contains("Attempt 1"),
        "the attempt section shows"
    );
    assert!(harness.has_label("looking"), "its lines show");
    assert!(
        harness.has_label("Find #1 screen (10,20)-(40,60)"),
        "the find row shows"
    );
    harness.audit_shot("logs-window");
    harness.click_label("Find #1 screen (10,20)-(40,60)");
    harness.run_steps(2);
    assert_eq!(
        shown(harness.state()).pinned,
        Some((2, 0)),
        "the find pinned (entry 2, find 0)"
    );
    harness.focus_label("Attempt 1 (2)");
    harness.run_steps(2);
    for (key, open) in [(TestKey::ArrowLeft, false), (TestKey::ArrowRight, true)] {
        harness.press_test_key(key);
        harness.run_steps(2);
        assert_eq!(harness.has_label("looking"), open, "{key:?}");
    }
    harness.click_label("Attempt 1 (2)");
    harness.run_steps(2);
    assert!(
        !harness.has_label("looking"),
        "collapsing the section hides its lines"
    );
    harness.click_label("Clear log");
    harness.run_steps(2);
    assert!(
        harness.has_label("No logs yet"),
        "Clear emptied the log: {:?}",
        shown(harness.state()).rows
    );
}

/// With lines before the first attempt and two attempts, only
/// Start and the latest attempt start open (action-logs.md).
#[test]
fn logs_window_only_start_and_the_latest_attempt_start_open() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    use sqyre_ports::{ActionLogger, LogEntry};
    app.core
        .platform
        .shared
        .log
        .log(action_id, LogEntry::Text("booting".into()));
    app.core
        .platform
        .shared
        .log
        .log(action_id, LogEntry::Section("Attempt 1".into()));
    app.core
        .platform
        .shared
        .log
        .log(action_id, LogEntry::Text("first look".into()));
    app.core
        .platform
        .shared
        .log
        .log(action_id, LogEntry::Section("Attempt 2".into()));
    app.core
        .platform
        .shared
        .log
        .log(action_id, LogEntry::Text("second look".into()));
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.state_mut().apply(vec![Intent::Open(
        Path::action(action_id).child(Segment::Named("logs")),
    )]);
    harness.run_steps(3);
    assert!(harness.has_label_contains("Start"), "the Start group shows");
    assert!(harness.has_label("booting"), "Start's lines are open");
    assert!(
        harness.has_label("second look"),
        "the latest attempt is open"
    );
    assert!(
        !harness.has_label("first look"),
        "the earlier attempt starts collapsed"
    );
}

/// Clicking a log image expands it to its zoom view, and
/// clicking again collapses it (action-logs.md).
#[test]
fn logs_image_click_expands_it() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    use sqyre_ports::{ActionLogger, LogEntry, LogImage};
    app.core
        .platform
        .shared
        .log
        .log(action_id, LogEntry::Section("Attempt 1".into()));
    app.core.platform.shared.log.log(
        action_id,
        LogEntry::Image(
            LogImage::from_rgba("region".into(), 2, 2, vec![255; 16]).expect("2x2 RGBA"),
        ),
    );
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.state_mut().apply(vec![Intent::Open(
        Path::action(action_id).child(Segment::Named("logs")),
    )]);
    harness.run_steps(3);
    assert_eq!(
        shown(harness.state()).expanded,
        None,
        "nothing expanded yet"
    );
    harness.click_largest_label_containing("region");
    harness.run_steps(2);
    assert_eq!(
        shown(harness.state()).expanded,
        Some(0),
        "the image expanded to its zoom view"
    );
}

/// Hovering a log thumbnail or a find row shows the shared
/// tooltip preview: the image with its marks, the hovered find
/// on top and its screen rect in words (action-logs.md).
#[test]
fn logs_hover_shows_the_image_tooltip() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    use sqyre_ports::{ActionLogger, DesktopRect, FindContext, LogEntry, LogFind, LogImage};
    let image = LogImage::from_rgba("region".into(), 4, 2, vec![255; 32]).expect("4x2 RGBA");
    app.core
        .platform
        .shared
        .log
        .log(action_id, LogEntry::Section("Attempt 1".into()));
    app.core
        .platform
        .shared
        .log
        .log(action_id, LogEntry::Image(image.clone()));
    app.core.platform.shared.log.log(
        action_id,
        LogEntry::Finds {
            text: "found:".into(),
            finds: vec![LogFind {
                label: "Find #1".into(),
                detail: None,
                screen: DesktopRect::new(10, 20, 30, 40),
                context: Some(FindContext::Image {
                    image: std::sync::Arc::new(image),
                    rect: DesktopRect::new(1, 0, 2, 2),
                }),
            }],
        },
    );
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.state_mut().apply(vec![Intent::Open(
        Path::action(action_id).child(Segment::Named("logs")),
    )]);
    harness.run_steps(3);
    let before = harness.label_rects("region").len();
    assert!(!harness.has_label_contains("30×40"), "no tooltip yet");
    harness.hover_largest_label_containing("region");
    harness.run();
    assert!(
        harness.label_rects("region").len() > before,
        "hovering the thumbnail shows its tooltip caption"
    );
    harness.hover_label("Find #1 screen (10,20)-(40,60)");
    harness.run();
    assert!(
        harness.has_label_contains("30×40"),
        "hovering the find shows its screen rect in the tooltip"
    );
    harness.hover_largest_label_containing("region");
    harness.run();
    assert!(
        !harness.has_label_contains("30×40"),
        "the find tooltip leaves with the hover"
    );
}

/// Hovering a find row outlines it on the desktop and marks
/// it hot in its image's zoom view (action-logs.md): the
/// hovered find is the outlined one, its rect rides the
/// image row as `hot`, and pinning it keeps both after the
/// hover leaves.
#[test]
fn hovering_a_find_outlines_it_and_marks_it_in_the_zoom() {
    let (app, _dir, _macro_id, action_id) = app_with_macro();
    use sqyre_ports::{ActionLogger, DesktopRect, FindContext, LogEntry, LogFind, LogImage};
    let image = LogImage::from_rgba("region".into(), 4, 2, vec![255; 32]).expect("4x2 RGBA");
    app.core
        .platform
        .shared
        .log
        .log(action_id, LogEntry::Section("Attempt 1".into()));
    app.core
        .platform
        .shared
        .log
        .log(action_id, LogEntry::Image(image.clone()));
    app.core.platform.shared.log.log(
        action_id,
        LogEntry::Finds {
            text: "found:".into(),
            finds: vec![LogFind {
                label: "Find #1".into(),
                detail: None,
                screen: DesktopRect::new(10, 20, 30, 40),
                context: Some(FindContext::Image {
                    image: std::sync::Arc::new(image),
                    rect: DesktopRect::new(1, 0, 2, 2),
                }),
            }],
        },
    );
    let hot_rect = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
        shown(harness.state())
            .rows
            .iter()
            .find_map(|row| match row {
                LogDisplayRow::Image { hot, .. } => *hot,
                _ => None,
            })
    };
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.state_mut().apply(vec![Intent::Open(
        Path::action(action_id).child(Segment::Named("logs")),
    )]);
    harness.run_steps(3);
    assert_eq!(shown(harness.state()).hovered, None, "nothing hovered yet");
    assert_eq!(hot_rect(&harness), None, "no find marked hot yet");

    harness.hover_label("Find #1 screen (10,20)-(40,60)");
    harness.run_steps(2);
    assert_eq!(
        shown(harness.state()).hovered,
        Some((2, 0)),
        "the hovered find is tracked for its desktop outline"
    );
    assert_eq!(
        hot_rect(&harness),
        Some(DesktopRect::new(1, 0, 2, 2)),
        "its rect rides the image row for the zoom view"
    );

    harness.hover_largest_label_containing("region");
    harness.run_steps(2);
    assert_eq!(
        shown(harness.state()).hovered,
        None,
        "the outline leaves with the hover when nothing is pinned"
    );

    harness.hover_label("Find #1 screen (10,20)-(40,60)");
    harness.run_steps(2);
    harness.click_label("Find #1 screen (10,20)-(40,60)");
    harness.run_steps(2);
    assert_eq!(
        shown(harness.state()).pinned,
        Some((2, 0)),
        "the find pinned on click"
    );
    harness.hover_largest_label_containing("region");
    harness.run_steps(2);
    assert_eq!(shown(harness.state()).hovered, None, "hover left");
    assert_eq!(
        hot_rect(&harness),
        Some(DesktopRect::new(1, 0, 2, 2)),
        "the pinned find stays marked hot in the zoom view"
    );
}

/// Farm with two actions, a picture in the log of each: "first shot" and
/// "second shot".
fn two_logged_images() -> (SqyreApp, tempfile::TempDir, [super::ActionId; 2]) {
    use sqyre_domain::{Action, ActionKind, InsertSlot, TreeNodeRef, Wait};
    use sqyre_ports::{ActionLogger, LogEntry, LogImage};
    let (mut app, dir, macro_id, first) = app_with_macro();
    let library = app.core.library.handle.library();
    let (_, farm) = library.macros().by_id(macro_id).expect("Farm");
    let place = sqyre_persist::InTree {
        parent: TreeNodeRef::Action(farm.root.id),
        slot: InsertSlot::Last,
    };
    let wait = Action::new(ActionKind::Wait(Wait::default()));
    let made = sqyre_persist::Op::create::<Action>(place, wait);
    assert!(app.core.commit(vec![made], &Path::root()));
    app.refresh_derived();
    let rows = macros_view(&mut app).rows;
    let second = rows.last().expect("the new action's row").node.owner();
    assert_ne!(first, second);
    for (action, label) in [(first, "first shot"), (second, "second shot")] {
        let image = LogImage::from_rgba(label.into(), 4, 4, vec![255; 64]).expect("4x4 RGBA");
        let log = &app.core.platform.shared.log;
        log.log(action, LogEntry::Section("Attempt 1".into()));
        log.log(action, LogEntry::Image(image));
    }
    (app, dir, [first, second])
}

/// Open `action`'s log.
fn open_log(harness: &mut sqyre_ui::test::Harness<SqyreApp>, action: super::ActionId) {
    harness.state_mut().apply(vec![Intent::Open(
        Path::action(action).child(Segment::Named("logs")),
    )]);
    harness.run_steps(3);
}

/// Open `action`'s log, expand its picture `label` and zoom into it with
/// the wheel.
fn zoom_into(
    harness: &mut sqyre_ui::test::Harness<SqyreApp>,
    action: super::ActionId,
    label: &str,
) {
    open_log(harness, action);
    harness.click_largest_label_containing(label);
    harness.run_steps(2);
    assert_eq!(shown(harness.state()).expanded, Some(0), "expanded");
    assert!(!harness.state().logs.zoom_states[0].is_zoomed());
    harness.wheel_largest_label_containing(label, 1000.0);
    assert!(
        harness.state().logs.zoom_states[0].is_zoomed(),
        "the wheel zoomed the picture"
    );
}

/// A log opens with its images whole, however they or another log's
/// were zoomed before (action-logs.md).
#[test]
fn a_log_opens_with_its_images_unzoomed() {
    let (app, _dir, [first, second]) = two_logged_images();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    zoom_into(&mut harness, first, "first shot");
    open_log(&mut harness, second);
    assert_eq!(shown(harness.state()).action, second);
    assert!(harness.has_label("second shot"), "the second log shows");
    assert_eq!(shown(harness.state()).expanded, None, "nothing expanded");
    assert!(
        !harness.state().logs.zoom_states[0].is_zoomed(),
        "the second log's picture is shown whole"
    );
    open_log(&mut harness, first);
    assert!(
        !harness.state().logs.zoom_states[0].is_zoomed(),
        "and so is the first's, opened again"
    );
}

/// Sorted, each attempt keeps its place and its lines go by name.
#[test]
fn a_log_sorts_inside_each_attempt() {
    use sqyre_domain::OwnSort;
    use sqyre_ports::{ActionLogger, LogEntry};
    let (mut app, _dir, _macro_id, action_id) = app_with_macro();
    let log = |entry| app.core.platform.shared.log.log(action_id, entry);
    for (attempt, lines) in [
        ("Second", ["seen", "looking"]),
        ("First", ["wait", "click"]),
    ] {
        log(LogEntry::Section(attempt.into()));
        for line in lines {
            log(LogEntry::Text(line.into()));
        }
    }
    let logs = Path::action(action_id).child(Segment::Named("logs"));
    app.apply(vec![Intent::Open(logs)]);
    let mut lines = |sort| {
        app.logs.sort = sort;
        app.logs.sync(&app.core);
        let rows = shown(&app).rows.iter();
        rows.map(|row| match row {
            LogDisplayRow::Section { label, .. } => label.clone(),
            LogDisplayRow::Text(text) => text.clone(),
            other => panic!("unexpected {other:?}"),
        })
        .collect::<Vec<_>>()
    };
    let own = ["Second", "seen", "looking", "First", "wait", "click"];
    assert_eq!(lines(OwnSort::Own), own);
    let sorted = ["Second", "looking", "seen", "First", "click", "wait"];
    assert_eq!(lines(OwnSort::Ascending), sorted);
    assert_eq!(lines(OwnSort::Own), own);
}
