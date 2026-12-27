use crate::image::Point;
use rayon::prelude::*;
use sqyre_domain::MatchMap;
use sqyre_domain::MatchMethod;
use std::collections::HashMap;

/// Default distance for spatially deduplicating nearby match peaks.
pub const DEFAULT_CLOSE_MATCHES_DISTANCE: i32 = 10;

/// Accept scores `>= threshold`, reject NaN/Inf, then spatial-dedup.
/// Extract match peaks from a template-match result map (higher-is-better).
pub fn find_peaks(map: &MatchMap, threshold: f32, close_matches_distance: i32) -> Vec<Point> {
    find_peaks_polarity(map, threshold, close_matches_distance, true)
}

/// Method-aware peak extraction: `SQDIFF*` use `score <= threshold`.
pub fn find_peaks_for_method(
    map: &MatchMap,
    threshold: f32,
    close_matches_distance: i32,
    method: MatchMethod,
) -> Vec<Point> {
    find_peaks_polarity(
        map,
        threshold,
        close_matches_distance,
        method.higher_is_better(),
    )
}

/// True when this thread is already a Rayon pool worker.
///
/// Image Search outer `par_iter` over targets/placements already owns the pool;
/// nested row `par_iter` here would oversubscribe. Off-pool callers keep row
/// parallelism.
#[inline]
fn on_rayon_worker() -> bool {
    rayon::current_thread_index().is_some()
}

/// Half-open run of consecutive accepted cells or pixels in one row:
/// `[start, end)`.
pub type Run = (usize, usize);

fn row_peak_runs(
    scores: &[f32],
    w: usize,
    y: usize,
    threshold: f32,
    higher_is_better: bool,
) -> Vec<Run> {
    let row = y * w;
    let mut runs: Vec<Run> = Vec::new();
    let mut start: Option<usize> = None;
    for x in 0..w {
        let confidence = scores[row + x];
        let ok = confidence.is_finite()
            && if higher_is_better {
                confidence >= threshold
            } else {
                confidence <= threshold
            };
        if ok {
            start.get_or_insert(x);
        } else if let Some(s) = start.take() {
            runs.push((s, x));
        }
    }
    if let Some(s) = start {
        runs.push((s, w));
    }
    runs
}

fn find_peaks_polarity(
    map: &MatchMap,
    threshold: f32,
    close_matches_distance: i32,
    higher_is_better: bool,
) -> Vec<Point> {
    if map.width == 0 || map.height == 0 {
        return Vec::new();
    }
    let w = map.width;
    let scores = &map.scores;
    // Parallel per-row scan off-pool; serial when already on a Rayon worker.
    let row_runs: Vec<Vec<Run>> = if on_rayon_worker() {
        (0..map.height)
            .map(|y| row_peak_runs(scores, w, y, threshold, higher_is_better))
            .collect()
    } else {
        (0..map.height)
            .into_par_iter()
            .map(|y| row_peak_runs(scores, w, y, threshold, higher_is_better))
            .collect()
    };
    cluster_runs(&row_runs, close_matches_distance)
}

/// Keep the first point of each spatial cluster (scan order), dropping neighbors
/// within `close_matches_distance` (Chebyshev).
pub fn cluster_points(points: &[Point], close_matches_distance: i32) -> Vec<Point> {
    cluster_points_from(points.iter().copied(), close_matches_distance)
}

/// [`cluster_points`] over an iterator, so callers that can generate points
/// lazily never materialize the full pre-cluster list.
///
/// Yields the same result as `cluster_points` for the same point sequence:
/// clustering is greedy in iteration order, so the order must match.
pub fn cluster_points_from(
    points: impl IntoIterator<Item = Point>,
    close_matches_distance: i32,
) -> Vec<Point> {
    let mut dedup = PointClusterer::new(close_matches_distance);
    let mut out = Vec::new();
    for p in points {
        if dedup.add_if_far(p) {
            out.push(p);
        }
    }
    out
}

/// [`cluster_points`] of every point of `rows`, each a row's runs, top to
/// bottom, without testing each point: whole stretches of a run lie in a
/// cluster that is already open.
pub fn cluster_runs(rows: &[Vec<Run>], close_matches_distance: i32) -> Vec<Point> {
    let distance = usize::try_from(close_matches_distance).unwrap_or(0);
    let reach = distance.saturating_add(1);
    let width = rows.iter().flatten().map(|run| run.1).max().unwrap_or(0);
    // The last cluster opened in each band of `reach` columns. Two in one
    // band are at least `reach` rows apart, so the ones before the last are
    // too far above to take in anything more.
    let mut open: Vec<Option<(usize, usize)>> = vec![None; width.div_ceil(reach)];
    let mut out = Vec::new();
    for (y, runs) in rows.iter().enumerate() {
        for &(start, end) in runs {
            let mut x = start;
            while x < end {
                let band = x / reach;
                let near = &open[band.saturating_sub(1)..open.len().min(band + 2)];
                // How far along this row the clusters that hold `x` go.
                let covered = near
                    .iter()
                    .flatten()
                    .filter(|(cx, cy)| y - cy <= distance && cx.abs_diff(x) <= distance)
                    .map(|(cx, _)| cx.saturating_add(reach))
                    .max();
                x = covered.unwrap_or_else(|| {
                    open[band] = Some((x, y));
                    out.push(Point {
                        x: x as i32,
                        y: y as i32,
                    });
                    x.saturating_add(reach)
                });
            }
        }
    }
    out
}

/// Greedy spatial dedup: the first point of each cluster wins, and any later
/// point within `distance` (Chebyshev) of a kept point is dropped.
struct PointClusterer {
    distance: i32,
    buckets: HashMap<(i32, i32), Vec<Point>>,
}

impl PointClusterer {
    fn new(distance: i32) -> Self {
        Self {
            distance: distance.max(0),
            buckets: HashMap::new(),
        }
    }

    /// Record `point` and return whether it starts a new cluster.
    fn add_if_far(&mut self, point: Point) -> bool {
        if self.distance <= 0 {
            self.buckets.entry((0, 0)).or_default().push(point);
            return true;
        }
        let cell = self.distance + 1;
        let bx = point.x / cell;
        let by = point.y / cell;
        for dy in -1..=1 {
            for dx in -1..=1 {
                if let Some(existing) = self.buckets.get(&(bx + dx, by + dy)) {
                    for e in existing {
                        if (e.x - point.x).abs() <= self.distance
                            && (e.y - point.y).abs() <= self.distance
                        {
                            return false;
                        }
                    }
                }
            }
        }
        self.buckets.entry((bx, by)).or_default().push(point);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedup_rejects_nearby() {
        let mut d = PointClusterer::new(5);
        assert!(d.add_if_far(Point { x: 10, y: 10 }));
        assert!(!d.add_if_far(Point { x: 12, y: 12 }));
        assert!(d.add_if_far(Point { x: 20, y: 20 }));
    }

    #[test]
    fn finds_peak() {
        let mut scores = vec![0.0_f32; 100];
        scores[5 * 10 + 7] = 0.95;
        let map = MatchMap {
            width: 10,
            height: 10,
            scores,
        };
        let matches = find_peaks(&map, 0.9, 10);
        assert_eq!(matches, vec![Point { x: 7, y: 5 }]);
    }

    #[test]
    fn sqdiff_peaks_use_upper_bound() {
        let mut scores = vec![1.0_f32; 100];
        scores[5 * 10 + 7] = 0.05;
        let map = MatchMap {
            width: 10,
            height: 10,
            scores,
        };
        let matches = find_peaks_for_method(&map, 0.1, 10, MatchMethod::SqdiffNormed);
        assert_eq!(matches, vec![Point { x: 7, y: 5 }]);
    }

    #[test]
    fn dense_peaks_match_scan_then_cluster() {
        // Low threshold ⇒ nearly every cell is a hit; skip-while-clustering must
        // match materialize-then-cluster_points.
        let mut scores = vec![0.5_f32; 40 * 30];
        scores[2 * 40 + 3] = 0.99;
        scores[27 * 40 + 37] = 0.99;
        let map = MatchMap {
            width: 40,
            height: 30,
            scores,
        };
        for distance in [0, 1, 5, 12, 50] {
            let mut all = Vec::new();
            for y in 0..30 {
                for x in 0..40 {
                    let c = map.scores[y * 40 + x];
                    if c.is_finite() && c >= 0.4 {
                        all.push(Point {
                            x: x as i32,
                            y: y as i32,
                        });
                    }
                }
            }
            let want = cluster_points(&all, distance);
            let got = find_peaks(&map, 0.4, distance);
            assert_eq!(got, want, "distance={distance}");
        }
    }

    /// Ragged and broken shapes, where clusters open at every offset.
    #[test]
    fn clustered_runs_are_the_clustered_points() {
        let mut seed = 7_u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for density in [2, 30, 70, 97, 100] {
            for (width, height) in [(1, 40), (37, 29), (90, 60)] {
                let hit: Vec<bool> = (0..width * height)
                    .map(|_| next() % 100 < density)
                    .collect();
                let scores = hit.iter().map(|hit| f32::from(u8::from(*hit))).collect();
                let map = MatchMap {
                    width,
                    height,
                    scores,
                };
                let hits = (0..width * height).filter(|at| hit[*at]);
                let points: Vec<Point> = hits
                    .map(|at| Point {
                        x: (at % width) as i32,
                        y: (at / width) as i32,
                    })
                    .collect();
                for distance in [-1, 0, 1, 2, 7, 10, 45, i32::MAX - 1] {
                    let got = find_peaks(&map, 0.5, distance);
                    let want = cluster_points(&points, distance);
                    assert_eq!(got, want, "{width}x{height} {density}% at {distance}");
                }
            }
        }
    }

    #[test]
    fn nested_rayon_peaks_match_off_pool() {
        let mut scores = vec![0.0_f32; 64 * 48];
        scores[10 * 64 + 12] = 0.97;
        scores[22 * 64 + 40] = 0.93;
        scores[40 * 64 + 5] = 0.91;
        let map = MatchMap {
            width: 64,
            height: 48,
            scores,
        };
        let off_pool = find_peaks(&map, 0.9, 8);
        let on_pool: Vec<_> = (0..4)
            .into_par_iter()
            .map(|_| {
                assert!(
                    rayon::current_thread_index().is_some(),
                    "expected Rayon worker"
                );
                find_peaks(&map, 0.9, 8)
            })
            .collect();
        for peaks in &on_pool {
            assert_eq!(peaks, &off_pool);
        }
    }
}
