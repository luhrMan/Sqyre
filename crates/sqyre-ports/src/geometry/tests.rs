use super::*;

fn slot(n: u32) -> MonitorSlot {
    MonitorSlot::new(NonZeroU32::new(n).expect("slot from 1"))
}

#[test]
fn corners_in_either_order_make_one_rect() {
    let a = DesktopRect::from_corners(10, 20, 110, 70);
    assert_eq!(a, DesktopRect::new(10, 20, 100, 50));
    assert_eq!(DesktopRect::from_corners(110, 70, 10, 20), a);
    assert_eq!(a.right(), 110);
    assert_eq!(a.bottom(), 70);
    assert!(DesktopRect::from_corners(5, 5, 5, 9).is_empty());
}

#[test]
fn contains_is_inclusive_left_top_and_exclusive_right_bottom() {
    let r = DesktopRect::new(0, 0, 10, 10);
    assert!(r.contains(0, 0));
    assert!(r.contains(9, 9));
    assert!(!r.contains(10, 5));
    assert!(!r.contains(5, 10));
    assert!(!r.contains(-1, 0));
}

#[test]
fn overlap_needs_a_shared_pixel() {
    let a = DesktopRect::new(0, 0, 10, 10);
    assert!(a.overlaps(DesktopRect::new(9, 9, 5, 5)));
    assert!(!a.overlaps(DesktopRect::new(10, 0, 5, 5)));
    assert!(!a.overlaps(DesktopRect::new(2, 2, 0, 5)));
}

#[test]
fn intersection_and_union() {
    let a = DesktopRect::new(0, 0, 10, 10);
    let b = DesktopRect::new(5, 5, 10, 10);
    assert_eq!(a.intersection(b), DesktopRect::new(5, 5, 5, 5));
    assert!(a.intersection(DesktopRect::new(20, 20, 5, 5)).is_empty());
    assert_eq!(a.union(b), DesktopRect::new(0, 0, 15, 15));
    assert_eq!(
        DesktopRect::union_all([a, DesktopRect::default(), b]),
        Some(DesktopRect::new(0, 0, 15, 15))
    );
    assert_eq!(DesktopRect::union_all([DesktopRect::default()]), None);
}

#[test]
fn a_monitor_is_found_by_point_else_the_first() {
    let left = Monitor {
        slot: slot(1),
        rect: DesktopRect::new(0, 0, 1920, 1080),
    };
    let right = Monitor {
        slot: slot(2),
        rect: DesktopRect::new(1920, 0, 2560, 1440),
    };
    let both = [left, right];
    assert_eq!(Monitor::containing(&both, 2000, 10), Some(right));
    assert_eq!(Monitor::containing(&both, -50, -50), Some(left));
    assert_eq!(Monitor::containing(&[], 0, 0), None);
    assert_eq!(
        right.resolution().map(|r| r.to_string()).as_deref(),
        Some("2560x1440")
    );
    let empty = Monitor {
        slot: slot(1),
        rect: DesktopRect::default(),
    };
    assert_eq!(empty.resolution(), None);
}

#[test]
fn a_monitor_that_is_not_connected_starts_nowhere() {
    let right = Monitor {
        slot: slot(1),
        rect: DesktopRect::new(1920, 40, 2560, 1440),
    };
    assert_eq!(Monitor::origin(&[right], slot(1)), Some((1920, 40)));
    assert_eq!(Monitor::origin(&[right], slot(2)), None);
    assert_eq!(Monitor::origin(&[], slot(1)), Some((0, 0)), "none known");
    assert_eq!(Monitor::origin(&[], slot(2)), None);
}
