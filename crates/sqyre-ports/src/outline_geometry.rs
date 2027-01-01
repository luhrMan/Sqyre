//! Outline and marker geometry shared by every platform's marks and the
//! selection cover.
//!
//! Pure logic only: the platform mark surfaces draw the rectangles.

use crate::DesktopRect;

/// How a pool of marks is painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkFill {
    /// Opaque.
    Solid,
    /// See-through, over what it marks.
    Wash,
}

/// Thickness (px) of each outline edge window.
pub const EDGE_PX: i32 = 2;

/// True when `rect` is empty or too small to draw a hollow outline (the outline should be
/// cleared instead).
pub fn outline_should_clear(rect: DesktopRect) -> bool {
    rect.is_empty() || rect.w < EDGE_PX * 2 || rect.h < EDGE_PX * 2
}

/// Side length of a recorded-point marker window, in desktop pixels.
pub const MARKER_PX: i32 = 12;

/// Cap on simultaneous marker windows. Longer recordings are sampled evenly.
pub const MARKER_CAP: usize = 256;

/// Cap on simultaneous outlines: their edges are marks too.
pub const OUTLINE_CAP: usize = MARKER_CAP / 4;

/// The square centered on a recorded point.
pub fn marker_rect(x: i32, y: i32) -> DesktopRect {
    let half = MARKER_PX / 2;
    DesktopRect {
        x: x - half,
        y: y - half,
        w: MARKER_PX,
        h: MARKER_PX,
    }
}

/// Keep every point up to [`MARKER_CAP`]; beyond that, sample the path evenly
/// including the first and last points.
pub fn sample_marker_points(points: &[(i32, i32)]) -> Vec<(i32, i32)> {
    if points.len() <= MARKER_CAP {
        return points.to_vec();
    }
    let last = points.len() - 1;
    let mut out = Vec::with_capacity(MARKER_CAP);
    for i in 0..MARKER_CAP {
        let idx = i * last / (MARKER_CAP - 1);
        out.push(points[idx]);
    }
    out
}

/// The four edge rectangles — top, bottom, left, right, in that order — that
/// together form a hollow rectangle outline around `rect`.
///
/// Left/right are inset so they do not overlap top/bottom. Full-height sides cover all
/// four corners of the horizontal bars; compositors then cull those bars (the top edge
/// is created first, so it is lowest in the stack and is the one that usually vanishes).
pub fn edge_placements(rect: DesktopRect) -> [DesktopRect; 4] {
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

/// The edges of the outlines around each of `rects`.
pub fn outline_edges(rects: &[DesktopRect]) -> Vec<DesktopRect> {
    rects.iter().copied().flat_map(edge_placements).collect()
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

    #[test]
    fn marker_rect_is_centered_on_the_point() {
        assert_eq!(
            marker_rect(100, 200),
            DesktopRect {
                x: 94,
                y: 194,
                w: MARKER_PX,
                h: MARKER_PX
            }
        );
    }

    #[test]
    fn sample_marker_points_keeps_ends_when_capped() {
        let points: Vec<(i32, i32)> = (0..500).map(|i| (i, i * 2)).collect();
        let sampled = sample_marker_points(&points);
        assert_eq!(sampled.len(), MARKER_CAP);
        assert_eq!(sampled[0], (0, 0));
        assert_eq!(*sampled.last().unwrap(), (499, 998));
        assert!(sampled.windows(2).all(|w| w[0].0 <= w[1].0));
    }

    fn aabb_overlap(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
        a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
    }

    fn aabb_contains_corner(bar: (i32, i32, i32, i32), x: i32, y: i32) -> bool {
        x >= bar.0 && x < bar.0 + bar.2 && y >= bar.1 && y < bar.1 + bar.3
    }
}
