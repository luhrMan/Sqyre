//! The selection cover's outline.

use sqyre_ports::DesktopRect;

/// Thickness (px) of each outline edge window.
pub(crate) const EDGE_PX: i32 = 2;

/// True when `rect` is empty or too small to draw a hollow outline (the outline should be
/// cleared instead).
pub(crate) fn outline_should_clear(rect: DesktopRect) -> bool {
    rect.is_empty() || rect.w < EDGE_PX * 2 || rect.h < EDGE_PX * 2
}

/// The four edge rectangles — top, bottom, left, right, in that order — that
/// together form a hollow rectangle outline around `rect`.
///
/// Left/right are inset so they do not overlap top/bottom. Full-height sides cover all
/// four corners of the horizontal bars; compositors then cull those bars (the top edge
/// is created first, so it is lowest in the stack and is the one that usually vanishes).
pub(crate) fn edge_placements(rect: DesktopRect) -> [DesktopRect; 4] {
    let w = rect.w.max(1);
    let h = rect.h.max(1);
    let t = EDGE_PX;
    let inner_h = (h - 2 * t).max(1);
    let r = |x, y, w, h| DesktopRect { x, y, w, h };
    [
        r(rect.x, rect.y, w, t),
        r(rect.x, rect.bottom() - t, w, t),
        r(rect.x, rect.y + t, t, inner_h),
        r(rect.right() - t, rect.y + t, t, inner_h),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_clear_when_empty_or_too_small() {
        assert!(outline_should_clear(DesktopRect::from_corners(0, 0, 0, 0)));
        assert!(outline_should_clear(DesktopRect::from_corners(0, 0, 3, 3)));
        assert!(!outline_should_clear(DesktopRect::from_corners(
            0, 0, 10, 10
        )));
    }

    /// Edge placements as `(x, y, w, h)` tuples.
    fn edges_of(rect: DesktopRect) -> [(i32, i32, i32, i32); 4] {
        edge_placements(rect).map(|r| (r.x, r.y, r.w, r.h))
    }

    #[test]
    fn edge_placements_match_rect_bounds() {
        let rect = DesktopRect::from_corners(10, 20, 110, 220);
        let edges = edges_of(rect);
        assert_eq!(edges[0], (10, 20, 100, EDGE_PX)); // top
        assert_eq!(edges[1], (10, 220 - EDGE_PX, 100, EDGE_PX)); // bottom
        assert_eq!(edges[2], (10, 20 + EDGE_PX, EDGE_PX, 200 - 2 * EDGE_PX)); // left
        assert_eq!(
            edges[3],
            (110 - EDGE_PX, 20 + EDGE_PX, EDGE_PX, 200 - 2 * EDGE_PX)
        ); // right
    }

    #[test]
    fn edge_placements_do_not_overlap() {
        let rect = DesktopRect::from_corners(10, 20, 110, 220);
        let edges = edges_of(rect);
        for i in 0..4 {
            for j in (i + 1)..4 {
                assert!(
                    !aabb_overlap(edges[i], edges[j]),
                    "edge {i} overlaps {j}: {:?} vs {:?}",
                    edges[i],
                    edges[j]
                );
            }
        }
    }

    #[test]
    fn full_height_sides_would_cover_top_corners() {
        // Old layout: left/right spanned the full height, covering every corner of the
        // 2px top bar. Compositors that cull on covered corners then drop that bar.
        let rect = DesktopRect::from_corners(10, 20, 110, 220);
        let t = EDGE_PX;
        let w = rect.w;
        let h = rect.h;
        let top = (rect.x, rect.y, w, t);
        let left = (rect.x, rect.y, t, h);
        let right = (rect.right() - t, rect.y, t, h);
        assert!(aabb_contains_corner(left, top.0, top.1));
        assert!(aabb_contains_corner(left, top.0, top.1 + t - 1));
        assert!(aabb_contains_corner(right, top.0 + w - 1, top.1));
        assert!(aabb_contains_corner(right, top.0 + w - 1, top.1 + t - 1));
        let edges = edges_of(rect);
        assert!(!aabb_contains_corner(edges[2], edges[0].0, edges[0].1));
        assert!(!aabb_contains_corner(
            edges[3],
            edges[0].0 + edges[0].2 - 1,
            edges[0].1
        ));
    }

    #[test]
    fn edge_placements_wide_and_tall() {
        let wide = DesktopRect::from_corners(0, 0, 400, 20);
        assert!(!outline_should_clear(wide));
        let [top, bottom, left, right] = edges_of(wide);
        assert_eq!(top, (0, 0, 400, EDGE_PX));
        assert_eq!(bottom, (0, 20 - EDGE_PX, 400, EDGE_PX));
        assert_eq!(left.2, EDGE_PX);
        assert_eq!(right.0, 400 - EDGE_PX);

        let tall = DesktopRect::from_corners(5, 5, 15, 505);
        assert!(!outline_should_clear(tall));
        let edges = edges_of(tall);
        assert_eq!(edges[0].2, 10);
        assert_eq!(edges[2].3, 500 - 2 * EDGE_PX);
    }

    #[test]
    fn edge_placements_minimum_drawable() {
        let rect = DesktopRect::from_corners(0, 0, EDGE_PX * 2, EDGE_PX * 2);
        assert!(!outline_should_clear(rect));
        let edges = edges_of(rect);
        assert_eq!(edges[0].2, EDGE_PX * 2);
        assert_eq!(edges[2].3, 1.max(rect.h - 2 * EDGE_PX));
    }

    fn aabb_overlap(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
        a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
    }

    fn aabb_contains_corner(bar: (i32, i32, i32, i32), x: i32, y: i32) -> bool {
        x >= bar.0 && x < bar.0 + bar.2 && y >= bar.1 && y < bar.1 + bar.3
    }
}
