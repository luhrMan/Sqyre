//! The one detection shell Image Search, OCR and Find Pixel share
//! (`docs/examples/runtime/search-detection.md`, `waiting-actions.md`).
//!
//! An action looks once, then waits until its target appears or goes, or
//! repeats its branch while or until the target is found. Each look
//! captures its area and searches it; a capture or resolve failure is a
//! logged miss. The branch runs once per find, in the action's order, with
//! the find's centre in the X and Y outputs.

mod image;
mod ocr;
mod pixel;

use crate::coords::{rect, Coords, Grid};
use crate::run::{Flow, Frame, Runner, Step};
use crate::CoordError;
use sqyre_domain::{
    cell_containing, kind, Action, AreaTarget, CellSelection, CoordinateOutputs, DetectionBranch,
    EntityId, HorizontalOrder, MatchGrouping, MatchOrder, ScalarValue, VariableStore,
    VerticalOrder, IMAGE_SEARCH_BUILTIN_VARS,
};
use sqyre_ports::{
    capture_area, Capture, CaptureError, DesktopRect, FindContext, FrameToken, Freshness, ImageBuf,
    LogEntry, LogFind, LogImage, OcrError, SearchError,
};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;

/// An Image Search find's item, for the image builtins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ItemFind {
    pub(crate) item: String,
    pub(crate) variant: String,
    pub(crate) stack_max: i64,
    pub(crate) rows: i64,
    pub(crate) cols: i64,
    pub(crate) width: i64,
    pub(crate) height: i64,
}

/// One find on the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Find {
    /// Where it lies; the outputs get its centre.
    pub(crate) rect: DesktopRect,
    /// What was found: an item, the OCR target, a colour.
    pub(crate) name: String,
    pub(crate) item: Option<ItemFind>,
}

impl Find {
    pub(crate) fn plain(rect: DesktopRect, name: impl Into<String>) -> Self {
        Self {
            rect,
            name: name.into(),
            item: None,
        }
    }

    pub(crate) fn center(&self) -> (i32, i32) {
        (self.rect.x + self.rect.w / 2, self.rect.y + self.rect.h / 2)
    }
}

/// What one look found, and the text it read (OCR's).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Looked {
    pub(crate) finds: Vec<Find>,
    pub(crate) text: Option<String>,
}

impl From<Vec<Find>> for Looked {
    fn from(finds: Vec<Find>) -> Self {
        Self { finds, text: None }
    }
}

/// Why one look found nothing: it is logged, and the look is a miss. A stop
/// is neither: it ends the action.
#[derive(Debug, Error)]
pub(crate) enum Miss {
    #[error(transparent)]
    Coord(#[from] CoordError),
    #[error(transparent)]
    Capture(#[from] CaptureError),
    #[error(transparent)]
    Search(#[from] SearchError),
    #[error(transparent)]
    Ocr(#[from] OcrError),
    #[error("the run was stopped")]
    Stopped,
}

/// The last look at one frame, so a look at the same frame and area
/// reuses it.
#[derive(Debug, Default)]
pub(crate) struct FrameMemo {
    last: Option<(EntityId<kind::Action>, FrameToken, DesktopRect, Looked)>,
}

impl FrameMemo {
    fn get(
        &self,
        action: EntityId<kind::Action>,
        frame: FrameToken,
        rect: DesktopRect,
    ) -> Option<&Looked> {
        match &self.last {
            Some((a, f, r, looked)) if *a == action && *f == frame && *r == rect => Some(looked),
            _ => None,
        }
    }

    fn put(
        &mut self,
        action: EntityId<kind::Action>,
        frame: FrameToken,
        rect: DesktopRect,
        looked: Looked,
    ) {
        self.last = Some((action, frame, rect, looked));
    }
}

/// The cells of an area whose selection leaves holes in the block that is
/// captured for it.
pub(crate) struct Cells {
    grid: Grid,
    selection: CellSelection,
    /// Where the selected cells lie, in desktop pixels.
    rects: Vec<DesktopRect>,
}

impl Cells {
    /// `None` when the whole of `target` is searched.
    fn of(
        target: &AreaTarget,
        coords: &Coords<'_>,
        vars: &VariableStore,
    ) -> Result<Option<Self>, CoordError> {
        let Some(selection) = target.cells.as_ref().filter(|c| !c.is_filled_rect()) else {
            return Ok(None);
        };
        let grid = coords.grid(&target.area, vars)?;
        let cell = |(row, col)| {
            grid.cells(&target.area.name, (row, col, row, col))
                .map(rect)
        };
        Ok(Some(Self {
            rects: selection.iter().map(cell).collect::<Result<_, _>>()?,
            selection: selection.clone(),
            grid,
        }))
    }

    /// Whether the desktop pixel lies in a selected cell.
    pub(crate) fn contains(&self, (x, y): (i32, i32)) -> bool {
        cell_containing(self.grid.edges, self.grid.rows, self.grid.cols, x, y)
            .is_some_and(|(row, col)| self.selection.contains(row, col))
    }

    /// What `capture` shows of the selected cells, `fill` elsewhere.
    pub(crate) fn image(&self, capture: &Capture, fill: [u8; 3]) -> ImageBuf {
        let local = |r: &DesktopRect| {
            DesktopRect::new(r.x - capture.rect.x, r.y - capture.rect.y, r.w, r.h)
        };
        let rects: Vec<DesktopRect> = self.rects.iter().map(local).collect();
        capture.image.only(&rects, fill)
    }
}

/// What a detection action searches a captured area with.
pub(crate) trait Searcher {
    /// What `capture` holds: the finds, in desktop pixels. Of a selection
    /// with holes only `cells` count.
    fn search(
        &mut self,
        runner: &Runner<'_>,
        capture: &Capture,
        cells: Option<&Cells>,
        vars: &VariableStore,
    ) -> Result<Looked, Miss>;

    /// Write what a look read into the action's own outputs, before its
    /// branch runs: OCR's text. Image Search and Find Pixel have none.
    fn outputs(&self, vars: &mut VariableStore, looked: &Looked);
}

/// Finds closer than this along a row (or column) sort as one row.
const ORDER_BAND_PX: i32 = 5;

fn band(v: i32) -> i32 {
    v.saturating_add(ORDER_BAND_PX)
        .div_euclid(ORDER_BAND_PX + 1)
}

/// `finds` in the action's order: by row band (or column band), then along
/// it, then by name.
pub(crate) fn sort_finds(finds: &mut [Find], order: &MatchOrder) {
    let h_rev = order.horizontal == HorizontalOrder::RightToLeft;
    let v_rev = order.vertical == VerticalOrder::BottomToTop;
    finds.sort_by(|a, b| {
        let (ax, ay) = a.center();
        let (bx, by) = b.center();
        let x = if h_rev { bx.cmp(&ax) } else { ax.cmp(&bx) };
        let y = if v_rev { by.cmp(&ay) } else { ay.cmp(&by) };
        let name = a.name.cmp(&b.name);
        match order.grouping {
            MatchGrouping::Row => band(ay).cmp(&band(by)).then(x).then(name),
            MatchGrouping::Column => band(ax).cmp(&band(bx)).then(y).then(name),
            MatchGrouping::None => y.then(x).then(name),
        }
    });
}

fn set_coords(vars: &mut VariableStore, coords: &CoordinateOutputs, (x, y): (i32, i32)) {
    crate::text::set_output(vars, &coords.output_x_variable, ScalarValue::Int(x.into()));
    crate::text::set_output(vars, &coords.output_y_variable, ScalarValue::Int(y.into()));
}

fn clear_coords(vars: &mut VariableStore, coords: &CoordinateOutputs) {
    for name in [&coords.output_x_variable, &coords.output_y_variable] {
        if !name.is_empty() {
            vars.delete(name.key());
        }
    }
}

fn set_item(vars: &mut VariableStore, item: &ItemFind) {
    let [stack_max, cols, rows, item_name, variant, width, height] =
        IMAGE_SEARCH_BUILTIN_VARS.map(|(name, _)| name);
    vars.set(stack_max, ScalarValue::Int(item.stack_max));
    vars.set(cols, ScalarValue::Int(item.cols));
    vars.set(rows, ScalarValue::Int(item.rows));
    vars.set(item_name, ScalarValue::String(item.item.clone()));
    vars.set(variant, ScalarValue::String(item.variant.clone()));
    vars.set(width, ScalarValue::Int(item.width));
    vars.set(height, ScalarValue::Int(item.height));
}

/// `image` as RGBA, its longer edge at most `edge` pixels.
pub(crate) fn log_image(label: String, image: &ImageBuf, edge: u32) -> Option<LogImage> {
    let (w, h) = (image.width(), image.height());
    let long = w.max(h);
    let (tw, th) = if long > edge && long > 0 {
        (
            (u64::from(w) * u64::from(edge) / u64::from(long)).max(1) as u32,
            (u64::from(h) * u64::from(edge) / u64::from(long)).max(1) as u32,
        )
    } else {
        (w, h)
    };
    let mut rgba = Vec::with_capacity(tw as usize * th as usize * 4);
    for y in 0..th {
        for x in 0..tw {
            let sx = (u64::from(x) * u64::from(w) / u64::from(tw)) as u32;
            let sy = (u64::from(y) * u64::from(h) / u64::from(th)) as u32;
            let [r, g, b] = image.pixel(sx, sy).unwrap_or([0, 0, 0]);
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    LogImage::from_rgba(label, tw, th, rgba)
}

/// Which pass the shell applies finds for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pass {
    RepeatWhile,
    RepeatUntil,
    Final,
}

/// How a wait's polling ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Polled {
    Done,
    TimedOut,
    Stopped,
}

/// One detection action's looks: its area, its searcher, the frame memo.
struct Looks<'a, 's> {
    action: EntityId<kind::Action>,
    branch: &'a DetectionBranch,
    searcher: &'s mut dyn Searcher,
    attempt: u32,
}

impl Looks<'_, '_> {
    /// Capture the area and search it, or reuse the finds of the last look
    /// at the same frame and area. A failure is a logged miss; `None` when
    /// a stop ended the search.
    fn look(
        &mut self,
        runner: &mut Runner<'_>,
        vars: &VariableStore,
        again: bool,
    ) -> Option<Looked> {
        self.attempt += 1;
        let s = &runner.kit.services;
        s.log.log(
            self.action,
            LogEntry::Section(format!("Attempt {}", self.attempt)),
        );
        match self.try_look(runner, vars, again) {
            Ok(looked) => Some(looked),
            Err(Miss::Stopped) => None,
            Err(miss) => {
                runner.log(self.action, format!("Miss: {miss}"));
                Some(Looked::default())
            }
        }
    }

    fn try_look(
        &mut self,
        runner: &mut Runner<'_>,
        vars: &VariableStore,
        again: bool,
    ) -> Result<Looked, Miss> {
        let target = Coords::target(&self.branch.search_area, vars, "search area")?;
        let edges = runner.coords.area(&target, vars)?;
        let freshness = if again || runner.screen_changed {
            Freshness::Fresh
        } else {
            Freshness::Latest
        };
        let capture = {
            let s = &runner.kit.services;
            let _span = s.detection.enter();
            capture_area(&*s.capturer, rect(edges), freshness)?
        };
        runner.screen_changed = false;
        if let Some(looked) = runner.memo.get(self.action, capture.frame, capture.rect) {
            runner.log(
                self.action,
                "The frame has not changed: the last finds stand",
            );
            return Ok(looked.clone());
        }
        let cells = Cells::of(&target, &runner.coords, vars)?;
        let looked = self
            .searcher
            .search(runner, &capture, cells.as_ref(), vars)?;
        runner
            .memo
            .put(self.action, capture.frame, capture.rect, looked.clone());
        runner.log_finds(self.action, &capture, &looked.finds);
        Ok(looked)
    }
}

impl Runner<'_> {
    /// The finds, with the capture they lie on.
    fn log_finds(&self, action: EntityId<kind::Action>, capture: &Capture, finds: &[Find]) {
        let s = &self.kit.services;
        let image = log_image(
            "Search area".into(),
            &capture.image,
            self.kit.options.log_image_edge.get(),
        )
        .map(Arc::new);
        let finds = finds
            .iter()
            .enumerate()
            .map(|(i, f)| LogFind {
                label: format!("Find #{}", i + 1),
                detail: Some(f.name.clone()),
                screen: f.rect,
                context: image.as_ref().map(|image| FindContext::Image {
                    image: Arc::clone(image),
                    rect: scaled(f.rect, capture, image),
                }),
            })
            .collect::<Vec<_>>();
        s.log.log(
            action,
            LogEntry::Finds {
                text: format!("Found {}", finds.len()),
                finds,
            },
        );
    }

    /// Look again every `interval` until `done`, the time limit or a stop,
    /// which `done` answers with `None`.
    fn poll(
        &mut self,
        limit: Option<Duration>,
        interval: Duration,
        mut done: impl FnMut(&mut Self) -> Option<bool>,
    ) -> Polled {
        let clock = Arc::clone(&self.kit.services.clock);
        let deadline = limit.map(|l| clock.now() + l);
        loop {
            let pause = match deadline {
                Some(d) => interval.min(d.saturating_duration_since(clock.now())),
                None => interval,
            };
            if clock.sleep(pause, &self.kit.services.stop) {
                return Polled::Stopped;
            }
            if deadline.is_some_and(|d| clock.now() >= d) {
                return Polled::TimedOut;
            }
            match done(self) {
                None => return Polled::Stopped,
                Some(true) => return Polled::Done,
                Some(false) => {}
            }
        }
    }

    /// Run a detection action: look, wait or repeat as its wait says, then
    /// run its branch per find, or its else branch on a miss.
    pub(crate) fn detect(
        &mut self,
        action: &Action,
        branch: &DetectionBranch,
        frame: &mut Frame<'_>,
        searcher: &mut dyn Searcher,
    ) -> Step {
        let wait = &branch.wait;
        let mut looks = Looks {
            action: action.id,
            branch,
            searcher,
            attempt: 0,
        };
        if self.stopped() {
            return Ok(Flow::Stopped);
        }
        let interval = Duration::from_millis(u64::from(
            wait.interval_ms(self.kit.services.poll_interval).get(),
        ));
        let limit = wait.time_limit();
        let Some(mut looked) = looks.look(self, &frame.vars, false) else {
            return Ok(Flow::Stopped);
        };
        let waits_for = if wait.wait_until_found_active() && looked.finds.is_empty() {
            Some(true)
        } else if wait.wait_while_found_active() && !looked.finds.is_empty() {
            Some(false)
        } else {
            None
        };
        if let Some(appear) = waits_for {
            let how_long = match limit {
                Some(l) => format!("up to {}s", l.as_secs_f64()),
                None => "with no time limit".into(),
            };
            let until = if appear { "appears" } else { "goes" };
            self.log(
                action.id,
                format!("Waiting {how_long} until the target {until}"),
            );
            let vars = &frame.vars;
            let polled = self.poll(limit, interval, |r| {
                looked = looks.look(r, vars, true)?;
                Some(looked.finds.is_empty() != appear)
            });
            match polled {
                Polled::Stopped => return Ok(Flow::Stopped),
                Polled::TimedOut => {
                    self.log(action.id, "The wait timed out: one last look");
                    let Some(last) = looks.look(self, &frame.vars, true) else {
                        return Ok(Flow::Stopped);
                    };
                    looked = last;
                }
                Polled::Done => {}
            }
        }
        let pass = if wait.is_repeat_while_found() {
            Pass::RepeatWhile
        } else if wait.is_repeat_until_found() {
            Pass::RepeatUntil
        } else {
            looks.searcher.outputs(&mut frame.vars, &looked);
            return self
                .apply(action, branch, frame, looked.finds, Pass::Final)
                .map(|(flow, _)| flow);
        };
        let clock = Arc::clone(&self.kit.services.clock);
        let max = wait.max_iterations_or(self.kit.options.loop_limit).get();
        let deadline = limit.map(|l| clock.now() + l);
        for i in 0..max {
            if i > 0 {
                if clock.sleep(interval, &self.kit.services.stop) {
                    return Ok(Flow::Stopped);
                }
                if deadline.is_some_and(|d| clock.now() >= d) {
                    self.log(action.id, "The repeat reached its time limit");
                    break;
                }
                let Some(next) = looks.look(self, &frame.vars, true) else {
                    return Ok(Flow::Stopped);
                };
                looked = next;
            }
            looks.searcher.outputs(&mut frame.vars, &looked);
            let finds = std::mem::take(&mut looked.finds);
            let (flow, again) = self.apply(action, branch, frame, finds, pass)?;
            if flow != Flow::Next {
                return Ok(flow);
            }
            if !again {
                break;
            }
        }
        Ok(Flow::Next)
    }

    /// Run the branch once per find, or the else branch on a miss; then
    /// whether a repeat goes on.
    fn apply(
        &mut self,
        action: &Action,
        branch: &DetectionBranch,
        frame: &mut Frame<'_>,
        mut finds: Vec<Find>,
        pass: Pass,
    ) -> Result<(Flow, bool), crate::error::Failure> {
        let id = action.id;
        if finds.is_empty() {
            self.log(id, "Found nothing");
            clear_coords(&mut frame.vars, &branch.coords);
            let flow = if action.else_folder_visible() {
                self.children(&branch.else_actions, frame)?
            } else {
                Flow::Next
            };
            return Ok((flow, pass == Pass::RepeatUntil));
        }
        sort_finds(&mut finds, &branch.order);
        let total = finds.len();
        for (i, find) in finds.iter().enumerate() {
            if self.stopped() {
                return Ok((Flow::Stopped, false));
            }
            self.progress(frame, id, i as f64 / total as f64);
            set_coords(&mut frame.vars, &branch.coords, find.center());
            if let Some(item) = &find.item {
                set_item(&mut frame.vars, item);
            }
            match self.pass(&branch.subactions, frame)? {
                None => {}
                Some(Flow::Stopped) => return Ok((Flow::Stopped, false)),
                Some(_) => break,
            }
        }
        set_coords(&mut frame.vars, &branch.coords, finds[0].center());
        Ok((Flow::Next, pass != Pass::RepeatUntil))
    }
}

/// `screen`, a rectangle of the capture, in the log image's pixels.
fn scaled(screen: DesktopRect, capture: &Capture, image: &LogImage) -> DesktopRect {
    let sx = f64::from(image.width) / f64::from(capture.image.width().max(1));
    let sy = f64::from(image.height) / f64::from(capture.image.height().max(1));
    let x = f64::from(screen.x - capture.rect.x) * sx;
    let y = f64::from(screen.y - capture.rect.y) * sy;
    DesktopRect::new(
        x.round() as i32,
        y.round() as i32,
        ((f64::from(screen.w) * sx).round() as i32).max(1),
        ((f64::from(screen.h) * sy).round() as i32).max(1),
    )
}

#[cfg(test)]
mod tests;
