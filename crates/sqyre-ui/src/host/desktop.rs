//! Desktop monitor geometry for placing overlay buttons.

use sqyre_ports::DesktopRect;

/// `(x, y, w, h)` as floats.
fn rect_f32(r: &DesktopRect) -> (f32, f32, f32, f32) {
    (r.x as f32, r.y as f32, r.w as f32, r.h as f32)
}

/// Monitor in `rects` containing `(x, y)`, else the first (primary), else the
/// overlay fallback screen at the origin.
fn monitor_for_point_in(rects: &[DesktopRect], x: f32, y: f32) -> (f32, f32, f32, f32) {
    rects
        .iter()
        .map(rect_f32)
        .find(|&(rx, ry, rw, rh)| x >= rx && x < rx + rw && y >= ry && y < ry + rh)
        .or_else(|| rects.first().map(rect_f32))
        .unwrap_or((
            0.0,
            0.0,
            sqyre_persist::DEFAULT_OVERLAY_FALLBACK_SCREEN_W,
            sqyre_persist::DEFAULT_OVERLAY_FALLBACK_SCREEN_H,
        ))
}

/// Live monitor containing `(x, y)`, or the primary; `(x, y, w, h)`.
pub fn monitor_for_point(x: f32, y: f32) -> (f32, f32, f32, f32) {
    monitor_for_point_in(&sqyre_ports::preferred_monitor_rects(), x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, w: i32, h: i32) -> DesktopRect {
        DesktopRect { x, y, w, h }
    }

    #[test]
    fn picks_containing_monitor_then_primary_then_fallback() {
        let rects = [r(0, 0, 1920, 1080), r(1920, 0, 2560, 1440)];
        assert_eq!(
            monitor_for_point_in(&rects, 2000.0, 10.0),
            (1920.0, 0.0, 2560.0, 1440.0)
        );
        assert_eq!(
            monitor_for_point_in(&rects, -50.0, 10.0),
            (0.0, 0.0, 1920.0, 1080.0)
        );
        assert_eq!(
            monitor_for_point_in(&[], 5.0, 5.0),
            (
                0.0,
                0.0,
                sqyre_persist::DEFAULT_OVERLAY_FALLBACK_SCREEN_W,
                sqyre_persist::DEFAULT_OVERLAY_FALLBACK_SCREEN_H
            )
        );
    }
}
