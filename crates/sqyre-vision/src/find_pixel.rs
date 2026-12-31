use rayon::prelude::*;
use sqyre_domain::Rgb;
use sqyre_match::{cluster_runs, ImageBuf, Point, Run};

/// The pixels of `img` within `tolerance` of `color`, one per cluster: its
/// first, in row order.
///
/// A large flat-colored region matches on the order of `width * height` pixels
/// but collapses to a handful of clusters. Rows are scanned into runs, which
/// [`cluster_runs`] takes whole.
pub fn find_pixels_clustered(
    img: &ImageBuf,
    color: Rgb,
    tolerance: i32,
    close_matches_distance: i32,
) -> Vec<Point> {
    let Some(scan) = Scan::new(img, color, tolerance) else {
        return Vec::new();
    };
    let rows = scan.runs_by_row(img.height());
    cluster_runs(&rows, close_matches_distance)
}

/// Pixel predicate bound to one image + target color.
struct Scan<'a> {
    data: &'a [u8],
    width: usize,
    target: Rgb,
    tol: u8,
}

impl<'a> Scan<'a> {
    /// `None` when the image is not 3-channel RGB.
    fn new(img: &'a ImageBuf, color: Rgb, tolerance: i32) -> Option<Self> {
        if img.channels() != 3 {
            return None;
        }
        Some(Self {
            data: img.data(),
            width: img.width(),
            target: color,
            tol: tolerance.clamp(0, 255) as u8,
        })
    }

    fn matches(&self, y: usize, x: usize) -> bool {
        let o = (y * self.width + x) * 3;
        let Rgb { r, g, b } = self.target;
        self.data[o].abs_diff(r) <= self.tol
            && self.data[o + 1].abs_diff(g) <= self.tol
            && self.data[o + 2].abs_diff(b) <= self.tol
    }

    /// Matching spans per row. Runs keep a solid region to a couple of entries
    /// per row instead of one `Point` per pixel.
    ///
    /// Serial when already on a Rayon worker (Image Search nests find-pixel under
    /// an outer `par_iter`); off-pool callers keep row parallelism.
    fn runs_by_row(&self, height: usize) -> Vec<Vec<Run>> {
        // Off-pool: keep the pre-R1 `into_par_iter` body shape for dense flat scans.
        if rayon::current_thread_index().is_none() {
            return (0..height)
                .into_par_iter()
                .map(|y| self.row_runs(y))
                .collect();
        }
        (0..height).map(|y| self.row_runs(y)).collect()
    }

    /// Contiguous match runs `(start_x, end_x)` across row `y`.
    fn row_runs(&self, y: usize) -> Vec<Run> {
        let mut runs: Vec<Run> = Vec::new();
        let mut start: Option<usize> = None;
        for x in 0..self.width {
            if self.matches(y, x) {
                start.get_or_insert(x);
            } else if let Some(s) = start.take() {
                runs.push((s, x));
            }
        }
        if let Some(s) = start {
            runs.push((s, self.width));
        }
        runs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = Rgb::new(255, 0, 0);

    /// Every match: no pixel is near another at distance 0.
    fn find_pixels(img: &ImageBuf, color: Rgb, tolerance: i32) -> Vec<Point> {
        find_pixels_clustered(img, color, tolerance, 0)
    }

    #[test]
    fn finds_red_pixel() {
        let mut img = ImageBuf::new(4, 4, 3, 0);
        let o = img.pixel_offset(2, 1);
        img.data_mut()[o] = 255;
        img.data_mut()[o + 1] = 0;
        img.data_mut()[o + 2] = 0;
        let pts = find_pixels(&img, RED, 0);
        assert_eq!(pts, vec![Point { x: 2, y: 1 }]);
    }

    #[test]
    fn find_pixels_collects_all() {
        let mut img = ImageBuf::new(4, 2, 3, 0);
        for &(x, y) in &[(0, 0), (3, 0), (1, 1)] {
            let o = img.pixel_offset(x, y);
            img.data_mut()[o] = 255;
            img.data_mut()[o + 1] = 0;
            img.data_mut()[o + 2] = 0;
        }
        let pts = find_pixels(&img, RED, 0);
        assert_eq!(pts.len(), 3);
        assert_eq!((pts[0].x, pts[0].y), (0, 0));
        assert_eq!((pts[1].x, pts[1].y), (3, 0));
        assert_eq!((pts[2].x, pts[2].y), (1, 1));
    }

    #[test]
    fn a_solid_block_comes_to_one_pixel_per_cluster() {
        // Solid block plus a far-away speck.
        let mut img = ImageBuf::new(40, 30, 3, 0);
        for y in 4..20 {
            for x in 3..28 {
                let o = img.pixel_offset(x, y);
                img.data_mut()[o] = 255;
            }
        }
        let o = img.pixel_offset(37, 27);
        img.data_mut()[o] = 255;

        let found = |distance| -> Vec<(i32, i32)> {
            let points = find_pixels_clustered(&img, RED, 0, distance);
            points.into_iter().map(|p| (p.x, p.y)).collect()
        };
        assert_eq!(found(0).len(), 25 * 16 + 1);
        assert_eq!(found(12), [(3, 4), (16, 4), (3, 17), (16, 17), (37, 27)]);
        assert_eq!(found(50), [(3, 4)]);
    }

    #[test]
    fn find_pixels_row_major_order() {
        let mut img = ImageBuf::new(16, 16, 3, 0);
        for &(x, y) in &[(9, 2), (1, 2), (15, 0), (4, 11)] {
            let o = img.pixel_offset(x, y);
            img.data_mut()[o] = 255;
            img.data_mut()[o + 1] = 0;
            img.data_mut()[o + 2] = 0;
        }
        let pts = find_pixels(&img, RED, 0);
        assert_eq!(
            pts,
            vec![
                Point { x: 15, y: 0 },
                Point { x: 1, y: 2 },
                Point { x: 9, y: 2 },
                Point { x: 4, y: 11 },
            ]
        );
    }

    #[test]
    fn runs_span_whole_row_when_image_is_uniform() {
        let img = ImageBuf::new(6, 3, 3, 0);
        // Every pixel matches black, so each row is a single run.
        let pts = find_pixels(&img, Rgb::new(0, 0, 0), 0);
        assert_eq!(pts.len(), 18);
        assert_eq!((pts[0].x, pts[0].y), (0, 0));
        assert_eq!((pts[6].x, pts[6].y), (0, 1));
        assert_eq!((pts[17].x, pts[17].y), (5, 2));
    }

    #[test]
    fn find_pixels_respects_tolerance() {
        let mut img = ImageBuf::new(8, 8, 3, 10);
        let o = img.pixel_offset(4, 5);
        img.data_mut()[o] = 200;
        img.data_mut()[o + 1] = 10;
        img.data_mut()[o + 2] = 10;
        assert!(find_pixels(&img, Rgb::new(200, 0, 0), 0).is_empty());
        let pts = find_pixels(&img, Rgb::new(200, 0, 0), 15);
        assert_eq!(pts, vec![Point { x: 4, y: 5 }]);
    }

    #[test]
    fn nested_rayon_find_pixels_match_off_pool() {
        let mut img = ImageBuf::new(32, 24, 3, 0);
        for &(x, y) in &[(2, 3), (20, 10), (15, 20)] {
            let o = img.pixel_offset(x, y);
            img.data_mut()[o] = 255;
            img.data_mut()[o + 1] = 0;
            img.data_mut()[o + 2] = 0;
        }
        let off_pool = find_pixels(&img, RED, 0);
        let on_pool: Vec<_> = (0..4)
            .into_par_iter()
            .map(|_| {
                assert!(
                    rayon::current_thread_index().is_some(),
                    "expected Rayon worker"
                );
                find_pixels(&img, RED, 0)
            })
            .collect();
        for pts in &on_pool {
            assert_eq!(pts, &off_pool);
        }
    }
}
