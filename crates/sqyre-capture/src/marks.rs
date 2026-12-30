//! Marks on the desktop: gold rectangles, solid or see-through.
//!
//! [`OsMarkSurface`] keeps the pool, the same on every platform; a
//! platform only draws one mark at a time ([`Marks`]). The overlay decides
//! which rectangles to show.

use crate::CaptureError;
use sqyre_domain::LogType;
use sqyre_ports::diag::cap_log;
use sqyre_ports::outline_geometry::{edge_placements, MarkFill};
use sqyre_ports::DesktopRect;

/// The gold every mark and the selection cover are drawn in.
pub(crate) const STROKE_R: u8 = 255;
pub(crate) const STROKE_G: u8 = 200;
pub(crate) const STROKE_B: u8 = 0;

/// How opaque `fill` is.
pub(crate) const fn alpha(fill: MarkFill) -> u8 {
    match fill {
        MarkFill::Solid => 255,
        MarkFill::Wash => 90,
    }
}

/// The gold at `alpha`, as `[r, g, b]` premultiplied by it.
#[cfg(target_os = "linux")]
pub(crate) fn premultiplied_stroke(alpha: u8) -> [u8; 3] {
    [STROKE_R, STROKE_G, STROKE_B].map(|c| (u16::from(c) * u16::from(alpha) / 255) as u8)
}

/// A platform's marks: one-color, click-through, topmost rectangles, by
/// their place in the pool.
pub(crate) trait Marks: Send {
    /// Create one more, hidden.
    fn add(&mut self) -> Result<(), CaptureError>;

    /// Show mark `index` at `rect`.
    fn place(&mut self, index: usize, rect: DesktopRect) -> Result<(), CaptureError>;

    /// Hide mark `index`.
    fn park(&mut self, index: usize) -> Result<(), CaptureError>;

    /// Send what changed. The first `raise` marks were all hidden before.
    fn send(&mut self, _raise: usize) {}

    /// Whether see-through marks show what is under them.
    fn blends(&self) -> bool {
        true
    }

    /// Log what was opened.
    fn log_open(&self) {}

    /// The monitors, cached at open.
    #[cfg(target_os = "linux")]
    fn virtual_rects(&self) -> Vec<DesktopRect>;

    /// The backend's name, for logs.
    fn backend(&self) -> &'static str;
}

/// The session's pool of marks.
pub struct OsMarkSurface {
    marks: Box<dyn Marks>,
    fill: MarkFill,
    /// Where each mark is, `None` while hidden.
    placed: Vec<Option<DesktopRect>>,
    shown: usize,
}

impl OsMarkSurface {
    /// Open the session's marks with `count` created up front.
    pub fn open(count: usize, fill: MarkFill) -> Result<Self, CaptureError> {
        Self::over(crate::platform_marks::open(fill)?, count, fill)
    }

    fn over(marks: Box<dyn Marks>, count: usize, fill: MarkFill) -> Result<Self, CaptureError> {
        let mut pool = Self {
            marks,
            fill,
            placed: Vec::new(),
            shown: 0,
        };
        pool.grow(count)?;
        pool.marks.send(0);
        pool.marks.log_open();
        Ok(pool)
    }

    fn grow(&mut self, count: usize) -> Result<(), CaptureError> {
        while self.placed.len() < count {
            self.marks.add()?;
            self.placed.push(None);
        }
        Ok(())
    }

    /// Show exactly `rects`, growing the pool as needed and hiding the rest.
    pub fn set_rects(&mut self, rects: &[DesktopRect]) {
        if rects.is_empty() && self.shown == 0 {
            // Callers clear every frame, and a round-trip would hitch overlay
            // buttons under a fullscreen XWayland game.
            return;
        }
        let edges: Vec<DesktopRect>;
        let rects = if self.fill == MarkFill::Wash && !self.marks.blends() {
            // A filled mark would hide what it marks.
            edges = rects.iter().copied().flat_map(edge_placements).collect();
            &edges
        } else {
            rects
        };
        let grown = self.grow(rects.len());
        self.log_failed("grow", grown);
        let from_hidden = self.shown == 0;
        let count = rects.len().min(self.placed.len());
        for (index, rect) in rects.iter().take(count).enumerate() {
            if self.placed[index] != Some(*rect) {
                let done = self.marks.place(index, *rect);
                if done.is_ok() {
                    self.placed[index] = Some(*rect);
                }
                self.log_failed("place", done);
            }
        }
        for index in count..self.shown {
            let done = self.marks.park(index);
            self.placed[index] = None;
            self.log_failed("park", done);
        }
        self.marks.send(if from_hidden { count } else { 0 });
        self.shown = count;
    }

    fn log_failed(&self, what: &str, done: Result<(), CaptureError>) {
        if let Err(e) = done {
            cap_log(
                LogType::DesktopMarks.failed(),
                "OUTLINE",
                self.backend(),
                &format!("{what}: {e}"),
            );
        }
    }

    /// The monitors, cached at open.
    #[cfg(target_os = "linux")]
    pub fn virtual_rects(&self) -> Vec<DesktopRect> {
        self.marks.virtual_rects()
    }

    /// The backend's name, for logs.
    pub fn backend(&self) -> &'static str {
        self.marks.backend()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;
    use std::sync::Arc;

    /// Writes down what it is told.
    struct Told {
        calls: Arc<Mutex<Vec<String>>>,
        blends: bool,
    }

    impl Marks for Told {
        fn add(&mut self) -> Result<(), CaptureError> {
            self.calls.lock().push("add".into());
            Ok(())
        }
        fn place(&mut self, index: usize, rect: DesktopRect) -> Result<(), CaptureError> {
            let at = (rect.x, rect.y, rect.w, rect.h);
            self.calls.lock().push(format!("place {index} {at:?}"));
            Ok(())
        }
        fn park(&mut self, index: usize) -> Result<(), CaptureError> {
            self.calls.lock().push(format!("park {index}"));
            Ok(())
        }
        fn blends(&self) -> bool {
            self.blends
        }
        #[cfg(target_os = "linux")]
        fn virtual_rects(&self) -> Vec<DesktopRect> {
            Vec::new()
        }
        fn backend(&self) -> &'static str {
            "test"
        }
    }

    /// What each of `sets` tells a pool's marks.
    fn told(fill: MarkFill, blends: bool, sets: &[&[DesktopRect]]) -> Vec<Vec<String>> {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let marks = Told {
            calls: Arc::clone(&calls),
            blends,
        };
        let mut pool = OsMarkSurface::over(Box::new(marks), 0, fill).expect("a pool");
        let each = sets.iter().map(|rects| {
            pool.set_rects(rects);
            std::mem::take(&mut *calls.lock())
        });
        each.collect()
    }

    #[test]
    fn only_marks_no_longer_used_are_parked() {
        let [a, b, c] = [0, 10, 20].map(|x| DesktopRect::new(x, 0, 5, 5));
        let sets: [&[DesktopRect]; 5] = [&[], &[a], &[a, b, c], &[a], &[]];
        let want: [&[&str]; 5] = [
            &[],
            &["add", "place 0 (0, 0, 5, 5)"],
            &[
                "add",
                "add",
                "place 1 (10, 0, 5, 5)",
                "place 2 (20, 0, 5, 5)",
            ],
            &["park 1", "park 2"],
            &["park 0"],
        ];
        assert_eq!(told(MarkFill::Solid, true, &sets), want);
    }

    #[test]
    fn a_wash_nothing_blends_is_outlined() {
        let cell = [DesktopRect::new(0, 0, 20, 10)];
        let placed = |fill, blends| {
            let calls = told(fill, blends, &[&cell]).concat();
            calls
                .iter()
                .filter(|call| call.starts_with("place"))
                .count()
        };
        assert_eq!(placed(MarkFill::Wash, true), 1);
        assert_eq!(placed(MarkFill::Wash, false), 4);
        assert_eq!(placed(MarkFill::Solid, false), 1);
    }
}
