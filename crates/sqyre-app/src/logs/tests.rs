//! Tests of the Logs window: the action it follows and its rows.

use std::path::PathBuf;

use sqyre_ui::{App, Intent, Path, Segment};

use crate::test_support::app_with_macro;
use crate::view::overlays::LogDisplayRow;
use crate::{env, SqyreApp};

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
    if env::audit_requested() {
        let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/next-audit");
        std::fs::create_dir_all(&kept).expect("audit dir");
        harness
            .screenshot(&kept.join("logs-window.png"))
            .expect("page renders to a screenshot");
    }
    harness.click_label("Find #1 screen (10,20)-(40,60)");
    harness.run_steps(2);
    assert_eq!(
        shown(harness.state()).pinned,
        Some((2, 0)),
        "the find pinned (entry 2, find 0)"
    );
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
