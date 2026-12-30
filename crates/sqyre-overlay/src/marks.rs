//! Marks on the desktop: the selection outline and recorded-point
//! markers, as policy over a [`MarkSurface`] pool.
//!
//! Both are gold rectangles and only decide which rectangles to
//! show; the platform windows stay capture's (`MarkPool`, wrapped
//! here as [`PoolSurface`]). Copied from `sqyre-capture`'s `marks.rs`
//! at `f40e66e1`, over the ports crate's outline geometry and
//! rect/diag.

use sqyre_domain::LogType;
use sqyre_ports::diag::{cap_log, event_log};
use sqyre_ports::outline_geometry::{
    edge_placements, marker_rect, outline_should_clear, sample_marker_points,
};
use sqyre_ports::DesktopRect;
use std::time::Instant;

/// A pool of gold, click-through, topmost rectangles.
pub trait MarkSurface {
    /// Show exactly `rects`, growing the pool as needed and hiding the rest.
    /// Cheap when nothing is shown and `rects` is empty, so callers may clear
    /// every frame.
    fn set_rects(&mut self, rects: &[DesktopRect]);

    /// The backend's name, for logs.
    fn backend(&self) -> &'static str;
}

/// Log a rectangle that took longer than a frame to place.
pub(crate) fn log_if_slow(category: &str, ms: u128) {
    if ms >= 16 {
        let detail = format!("set_rect_ms={ms}");
        cap_log(LogType::DesktopMarks, category, "slow", &detail);
    }
}

/// Hollow selection rectangle over the desktop: four edge rectangles.
pub struct SelectionOutline<S: MarkSurface> {
    surface: S,
    last: Option<DesktopRect>,
    /// Whether its edges are on the screen: a blinking one goes out.
    lit: bool,
}

impl<S: MarkSurface> SelectionOutline<S> {
    pub fn over(surface: S) -> Self {
        Self {
            surface,
            last: None,
            lit: false,
        }
    }

    /// Show/update the outline for absolute desktop corners.
    pub fn set_rect(&mut self, left: i32, top: i32, right: i32, bottom: i32) {
        let rect = DesktopRect::from_corners(left, top, right, bottom);
        if outline_should_clear(rect) {
            self.clear();
            return;
        }
        if self.last == Some(rect) {
            return;
        }
        if self.last.is_none() {
            event_log(
                LogType::DesktopMarks,
                "SQYRE_OUTLINE",
                &[
                    ("op", "show"),
                    (
                        "rect",
                        &format!("{},{}-{},{}", rect.x, rect.y, rect.right(), rect.bottom()),
                    ),
                    ("backend", self.surface.backend()),
                ],
            );
        }
        let start = Instant::now();
        self.surface.set_rects(&edge_placements(rect));
        log_if_slow("OUTLINE", start.elapsed().as_millis());
        self.last = Some(rect);
        self.lit = true;
    }

    /// Put the edges out, or show them again where they were.
    pub fn light(&mut self, lit: bool) {
        let Some(rect) = self.last.filter(|_| self.lit != lit) else {
            return;
        };
        if lit {
            self.surface.set_rects(&edge_placements(rect));
        } else {
            self.surface.set_rects(&[]);
        }
        self.lit = lit;
    }

    pub fn clear(&mut self) {
        if self.last.take().is_some() {
            self.surface.set_rects(&[]);
        }
    }

    /// True while there is a rectangle, lit or not.
    pub fn is_active(&self) -> bool {
        self.last.is_some()
    }

    /// The surface drawing the edges.
    pub fn surface(&self) -> &S {
        &self.surface
    }
}

/// One gold square per recorded point, positioned in virtual-desktop pixels.
pub struct PointMarkerOverlay<S: MarkSurface> {
    surface: S,
}

impl<S: MarkSurface> PointMarkerOverlay<S> {
    pub fn over(surface: S) -> Self {
        Self { surface }
    }

    /// Place a square on each point (sampled evenly past the cap).
    pub fn set_points(&mut self, points: &[(i32, i32)]) {
        let rects: Vec<DesktopRect> = sample_marker_points(points)
            .into_iter()
            .map(|(x, y)| marker_rect(x, y))
            .collect();
        self.surface.set_rects(&rects);
    }

    pub fn clear(&mut self) {
        self.surface.set_rects(&[]);
    }

    /// The surface drawing the markers.
    pub fn surface(&self) -> &S {
        &self.surface
    }
}

/// The kept capture crate's marks pool, as this crate's [`MarkSurface`].
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub struct PoolSurface(pub crate::kept_marks::MarkPool);

#[cfg(any(target_os = "linux", target_os = "windows"))]
impl PoolSurface {
    /// Open the session pool with `count` rectangles created up front.
    pub fn open(
        count: usize,
        fill: sqyre_ports::outline_geometry::MarkFill,
    ) -> Result<Self, sqyre_ports::CaptureError> {
        crate::kept_marks::MarkPool::open(count, fill).map(Self)
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
impl MarkSurface for PoolSurface {
    fn set_rects(&mut self, rects: &[DesktopRect]) {
        self.0.set_rects(rects);
    }

    fn backend(&self) -> &'static str {
        self.0.backend()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_ports::outline_geometry::{EDGE_PX, MARKER_CAP, MARKER_PX};

    /// Records every `set_rects` call.
    #[derive(Default)]
    struct Recording(Vec<Vec<DesktopRect>>);

    impl MarkSurface for Recording {
        fn set_rects(&mut self, rects: &[DesktopRect]) {
            self.0.push(rects.to_vec());
        }

        fn backend(&self) -> &'static str {
            "test"
        }
    }

    /// An outline is four edges; the same rect again sends nothing, a
    /// too-small one clears, and clearing twice hides once.
    #[test]
    fn the_outline_sends_its_four_edges_once() {
        let mut outline = SelectionOutline::over(Recording::default());
        outline.set_rect(10, 20, 110, 220);
        outline.set_rect(10, 20, 110, 220);
        assert!(outline.is_active());
        outline.set_rect(0, 0, EDGE_PX, EDGE_PX);
        outline.clear();
        let sent = &outline.surface().0;
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert_eq!(
            sent[0],
            edge_placements(DesktopRect::from_corners(10, 20, 110, 220))
        );
        assert!(sent[1].is_empty());
        assert!(!outline.is_active());
    }

    /// A blinking outline goes out and comes back where it was; one that
    /// moves while out shows at once, and one that is gone stays gone.
    #[test]
    fn a_blinking_outline_goes_out_and_comes_back() {
        let mut outline = SelectionOutline::over(Recording::default());
        for lit in [true, false, false, true, false] {
            outline.set_rect(10, 20, 110, 220);
            outline.light(lit);
        }
        outline.set_rect(30, 20, 130, 220);
        outline.clear();
        outline.light(true);
        let shown = |left| edge_placements(DesktopRect::from_corners(left, 20, left + 100, 220));
        let want = [
            shown(10).to_vec(),
            vec![],
            shown(10).to_vec(),
            vec![],
            shown(30).to_vec(),
            vec![],
        ];
        assert_eq!(outline.surface().0, want);
    }

    /// Point markers are squares centered on the points, capped by sampling.
    #[test]
    fn markers_are_squares_on_the_points() {
        let mut markers = PointMarkerOverlay::over(Recording::default());
        markers.set_points(&[(100, 200), (-50, 5)]);
        let many: Vec<(i32, i32)> = (0..1000).map(|i| (i, i)).collect();
        markers.set_points(&many);
        markers.clear();
        let sent = &markers.surface().0;
        let half = MARKER_PX / 2;
        assert_eq!(
            sent[0],
            [
                DesktopRect {
                    x: 100 - half,
                    y: 200 - half,
                    w: MARKER_PX,
                    h: MARKER_PX
                },
                DesktopRect {
                    x: -50 - half,
                    y: 5 - half,
                    w: MARKER_PX,
                    h: MARKER_PX
                },
            ]
        );
        assert_eq!(sent[1].len(), MARKER_CAP);
        assert!(sent[2].is_empty());
    }
}
