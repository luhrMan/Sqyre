//! Tests of places on the desktop as the catalog stores them.

use std::num::NonZeroU32;

use sqyre_domain::MonitorSlot;
use sqyre_ports::{DesktopRect, Monitor};

use super::monitor_relative;

/// With a small monitor beside a large one, a place on neither goes
/// to the one it is next to, at that monitor's edge (`recording-input.md`).
#[test]
fn a_place_off_every_monitor_goes_to_the_nearest_one() {
    let slot = |n| MonitorSlot::new(NonZeroU32::new(n).expect("slot from 1"));
    let monitors = [
        Monitor {
            slot: slot(1),
            rect: DesktopRect::new(0, 0, 1920, 1080),
        },
        Monitor {
            slot: slot(2),
            rect: DesktopRect::new(1920, 0, 3840, 2160),
        },
    ];
    let placed = |x, y| {
        let (monitor, x, y) = monitor_relative(&monitors, x, y);
        (monitor.slot.get(), x, y)
    };
    assert_eq!(placed(1919, 500), (1, 1919, 500), "held by the first");
    assert_eq!(placed(1920, 500), (2, 0, 500), "held by the second");
    assert_eq!(placed(2000, -10), (2, 80, 0), "above the second");
    assert_eq!(placed(1900, 1500), (2, 0, 1500), "left of the second");
    assert_eq!(placed(100, 1090), (1, 100, 1079), "below the first");
}
