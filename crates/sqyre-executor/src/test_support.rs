//! A run kit of fakes: one timeline of inputs and sleeps, a clock that
//! never sleeps, and scripted searches.

use crate::{Clock, RunKit, RunServices};
use parking_lot::Mutex;
use sqyre_domain::{
    kind, Action, ActionKind, Coordinates, EntityName, GridSize, Key, Macro, MonitorSlot,
    MouseButton, Point, Program, Resolution, RunOptions, ScalarValue, ScrollDirection, SearchArea,
};
use sqyre_ports::test_support::{
    FixedMonitors, ListedWindows, MapCatalog, MapLookup, ScriptedOcr, ScriptedPixels,
    ScriptedPrompt, ScriptedSearch, ScriptedWaiter, Sent, SolidCapturer,
};
use sqyre_ports::{
    Capture, CaptureError, DesktopRect, Freshness, HeldInputs, HeldSpan, Input, InputError,
    LogEntry, Motion, ScreenCapturer, SharedActionLog, SharedClickFx, SharedHighlighter,
    SharedRuntimeVars, StopSignal, Stroke,
};
use sqyre_validate::RunnableMacro;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What happened, in order: an input sent or a sleep.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Event {
    Sent(Sent),
    Slept(Duration),
}

pub(crate) fn ms(n: u64) -> Event {
    Event::Slept(Duration::from_millis(n))
}

#[derive(Debug, Default)]
pub(crate) struct Timeline(Mutex<Vec<Event>>);

impl Timeline {
    pub(crate) fn events(&self) -> Vec<Event> {
        self.0.lock().clone()
    }

    pub(crate) fn sent(&self) -> Vec<Sent> {
        self.events()
            .into_iter()
            .filter_map(|e| match e {
                Event::Sent(s) => Some(s),
                Event::Slept(_) => None,
            })
            .collect()
    }

    fn push(&self, event: Event) {
        self.0.lock().push(event);
    }
}

/// Input that writes to the timeline and follows the pointer.
#[derive(Debug)]
pub(crate) struct TimedInput {
    timeline: Arc<Timeline>,
    cursor: Mutex<Option<(i32, i32)>>,
    /// The clock a move holds up, and for how long.
    clock: Arc<FakeClock>,
    move_takes: Duration,
    /// Nothing can be sent.
    broken: bool,
}

impl TimedInput {
    fn send(&self, sent: Sent) -> Result<(), InputError> {
        if self.broken {
            return Err(InputError::Unsupported { op: "send" });
        }
        self.timeline.push(Event::Sent(sent));
        Ok(())
    }
}

impl Input for TimedInput {
    fn move_to(&self, x: i32, y: i32, motion: Motion) -> Result<(), InputError> {
        *self.cursor.lock() = Some((x, y));
        *self.clock.elapsed.lock() += self.move_takes;
        self.send(Sent::Move { x, y, motion })
    }

    fn cursor(&self) -> Option<(i32, i32)> {
        *self.cursor.lock()
    }

    fn button(&self, button: MouseButton, stroke: Stroke) -> Result<(), InputError> {
        self.send(Sent::Button(button, stroke))
    }

    fn scroll(&self, direction: ScrollDirection) -> Result<(), InputError> {
        self.send(Sent::Scroll(direction))
    }

    fn key(&self, key: Key, stroke: Stroke) -> Result<(), InputError> {
        self.send(Sent::Key(key, stroke))
    }

    fn type_char(&self, ch: char) -> Result<(), InputError> {
        self.send(Sent::Char(ch))
    }

    fn write_clipboard(&self, text: &str) -> Result<(), InputError> {
        self.send(Sent::Clipboard(text.into()))
    }
}

impl HeldInputs for TimedInput {
    /// The app clears and settles before it launches; a run never does.
    fn clear_for_run(&self) {}

    fn settle_for_run(&self) {}

    fn release_all(&self) -> Result<(), InputError> {
        self.send(Sent::ReleaseAll)
    }
}

/// A clock whose sleeps pass at once; it can raise the stop after a
/// number of sleeps.
#[derive(Debug)]
pub(crate) struct FakeClock {
    start: Instant,
    elapsed: Mutex<Duration>,
    timeline: Arc<Timeline>,
    stop: Arc<AtomicBool>,
    stop_after: Mutex<Option<usize>>,
}

impl Clock for FakeClock {
    fn now(&self) -> Instant {
        self.start + *self.elapsed.lock()
    }

    fn sleep(&self, duration: Duration, stop: &StopSignal) -> bool {
        if stop.is_stopped() {
            return true;
        }
        *self.elapsed.lock() += duration;
        self.timeline.push(Event::Slept(duration));
        let mut left = self.stop_after.lock();
        if let Some(n) = left.as_mut() {
            if *n <= 1 {
                self.stop.store(true, Ordering::SeqCst);
                *left = None;
            } else {
                *n -= 1;
            }
        }
        stop.is_stopped()
    }
}

/// The fakes behind one kit, kept for the test to read.
pub(crate) struct Harness {
    pub(crate) timeline: Arc<Timeline>,
    pub(crate) clock: Arc<FakeClock>,
    pub(crate) log: SharedActionLog,
    pub(crate) vars: SharedRuntimeVars,
    pub(crate) highlights: SharedHighlighter,
    pub(crate) stop: Arc<AtomicBool>,
    pub(crate) options: RunOptions,
    pub(crate) templates: Arc<ScriptedSearch>,
    pub(crate) pixels: Arc<dyn sqyre_ports::PixelSearch>,
    pub(crate) ocr: Arc<dyn sqyre_ports::Ocr>,
    pub(crate) waiter: Arc<ScriptedWaiter>,
    pub(crate) prompt: Arc<ScriptedPrompt>,
    pub(crate) windows: Arc<ListedWindows>,
    pub(crate) lookup: MapLookup,
    pub(crate) catalog: MapCatalog,
    pub(crate) monitors: Vec<DesktopRect>,
    pub(crate) capturer: Arc<dyn ScreenCapturer>,
    /// Where the pointer is when a run starts.
    pub(crate) cursor: Option<(i32, i32)>,
    /// How long sending a move takes.
    pub(crate) move_takes: Duration,
    pub(crate) broken_input: bool,
    pub(crate) variables_dir: Option<PathBuf>,
}

/// A search area by name, edges (left, top, right, bottom) and grid (rows,
/// cols).
pub(crate) type TestArea<'a> = (&'a str, (i32, i32, i32, i32), (u32, u32));

/// The desktop the fakes show: one 1000×800 monitor.
pub(crate) const DESKTOP: DesktopRect = DesktopRect::new(0, 0, 1000, 800);

impl Harness {
    pub(crate) fn new() -> Self {
        let timeline = Arc::new(Timeline::default());
        let stop = Arc::new(AtomicBool::new(false));
        Self {
            clock: Arc::new(FakeClock {
                start: Instant::now(),
                elapsed: Mutex::new(Duration::ZERO),
                timeline: Arc::clone(&timeline),
                stop: Arc::clone(&stop),
                stop_after: Mutex::new(None),
            }),
            timeline,
            log: SharedActionLog::new(),
            vars: SharedRuntimeVars::new(),
            highlights: SharedHighlighter::new(),
            stop,
            options: RunOptions::default(),
            templates: Arc::new(ScriptedSearch::new(Vec::new())),
            pixels: Arc::new(ScriptedPixels::new(Vec::new())),
            ocr: Arc::new(ScriptedOcr::new(Vec::new())),
            waiter: Arc::new(ScriptedWaiter::new(Vec::new())),
            prompt: Arc::new(ScriptedPrompt::new(Vec::new())),
            windows: Arc::new(ListedWindows::new(Vec::new())),
            lookup: MapLookup::new(),
            catalog: MapCatalog::default(),
            monitors: vec![DESKTOP],
            capturer: Arc::new(SolidCapturer::new(DESKTOP, [0, 0, 0])),
            cursor: None,
            move_takes: Duration::ZERO,
            broken_input: false,
            variables_dir: None,
        }
    }

    /// Raise the stop on the `n`th sleep.
    pub(crate) fn stop_after_sleeps(&self, n: usize) {
        *self.clock.stop_after.lock() = Some(n);
    }

    /// Add a program with points and search areas recorded at 1000×800.
    pub(crate) fn program(
        &mut self,
        name: &str,
        points: &[(&str, i32, i32)],
        areas: &[TestArea<'_>],
    ) {
        let mut coords = Coordinates::default();
        for (n, x, y) in points {
            coords.points.insert(
                EntityName::new(*n),
                Point {
                    monitor: MonitorSlot::default(),
                    x: ScalarValue::Int((*x).into()),
                    y: ScalarValue::Int((*y).into()),
                },
            );
        }
        for (n, (l, t, r, b), (rows, cols)) in areas {
            coords.search_areas.insert(
                EntityName::new(*n),
                SearchArea {
                    monitor: MonitorSlot::default(),
                    left_x: ScalarValue::Int((*l).into()),
                    top_y: ScalarValue::Int((*t).into()),
                    right_x: ScalarValue::Int((*r).into()),
                    bottom_y: ScalarValue::Int((*b).into()),
                    rows: GridSize::new(NonZeroU32::new(*rows).expect("rows")),
                    cols: GridSize::new(NonZeroU32::new(*cols).expect("cols")),
                },
            );
        }
        let mut program = Program::default();
        program
            .coordinates
            .insert(Resolution::new(nz(1000), nz(800)), coords);
        self.catalog
            .programs
            .insert(EntityName::<kind::Program>::new(name), program);
    }

    /// The kit, its services the fakes.
    pub(crate) fn kit(&self) -> RunKit {
        let input = Arc::new(TimedInput {
            timeline: Arc::clone(&self.timeline),
            cursor: Mutex::new(self.cursor),
            clock: Arc::clone(&self.clock),
            move_takes: self.move_takes,
            broken: self.broken_input,
        });
        let services = RunServices {
            input: input.clone(),
            held: input,
            capturer: Arc::clone(&self.capturer),
            monitors: Arc::new(FixedMonitors::new(self.monitors.clone())),
            windows: self.windows.clone(),
            templates: self.templates.clone(),
            pixels: self.pixels.clone(),
            ocr: self.ocr.clone(),
            waiter: self.waiter.clone(),
            prompt: self.prompt.clone(),
            log: Arc::new(self.log.clone()),
            highlights: Arc::new(self.highlights.clone()),
            click_fx: Arc::new(SharedClickFx::new()),
            live_vars: Arc::new(self.vars.clone()),
            detection: Arc::new(sqyre_ports::SpanCounter::new(|| {}, || {})),
            clock: self.clock.clone(),
            stop: StopSignal::of(Arc::clone(&self.stop)),
            variables_dir: self.variables_dir.clone(),
            poll_interval: NonZeroU32::new(100).expect("non-zero"),
        };
        RunKit::new(
            self.options.clone(),
            services,
            Arc::new(self.lookup.clone()),
            Arc::new(self.catalog.clone()),
        )
    }

    /// Run `actions` as one macro's root, with no delays.
    pub(crate) fn run(&self, actions: Vec<Action>) -> Result<(), crate::RunError> {
        self.run_macro(macro_of(actions))
    }

    pub(crate) fn run_macro(&self, macro_: Macro) -> Result<(), crate::RunError> {
        let runnable = RunnableMacro::check(&macro_).expect("a valid macro");
        crate::run(&EntityName::new("Test"), &runnable, &self.kit())
    }

    /// The live variable `name`'s value, as the run last showed it.
    pub(crate) fn var(&self, name: &str) -> Option<String> {
        self.vars
            .snapshot()
            .into_iter()
            .find(|(n, _)| n.as_str().eq_ignore_ascii_case(name))
            .map(|(_, v)| v)
    }

    /// Every text line logged for `action`.
    pub(crate) fn lines(&self, action: &Action) -> Vec<String> {
        self.log
            .entries_for(action.id)
            .iter()
            .flat_map(LogEntry::lines)
            .collect()
    }
}

pub(crate) fn macro_of(actions: Vec<Action>) -> Macro {
    let mut m = Macro::new(0, Vec::new());
    m.meta.global_delay = 0;
    m.meta.mouse_delay = 0;
    m.meta.keyboard_delay = 0;
    if let ActionKind::Loop(root) = &mut m.root.kind {
        root.subactions = actions;
    }
    m
}

pub(crate) fn action(kind: ActionKind) -> Action {
    Action::new(kind)
}

pub(crate) fn nz(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n).expect("non-zero")
}

/// A capturer whose first `fails` captures fail; then a solid desktop.
#[derive(Debug)]
pub(crate) struct FlakyCapturer {
    pub(crate) fails: Mutex<usize>,
    pub(crate) inner: SolidCapturer,
    pub(crate) asked: Mutex<Vec<(DesktopRect, Freshness)>>,
    /// The closest looks of the run going on now, as it was paced.
    pub(crate) pace: Arc<Mutex<Option<Option<Duration>>>>,
    /// The pace each capture was made at.
    pub(crate) paced: Mutex<Vec<Option<Option<Duration>>>>,
}

impl FlakyCapturer {
    pub(crate) fn new(fails: usize) -> Self {
        Self {
            fails: Mutex::new(fails),
            inner: SolidCapturer::new(DESKTOP, [0, 0, 0]),
            asked: Mutex::default(),
            pace: Arc::default(),
            paced: Mutex::default(),
        }
    }
}

impl ScreenCapturer for FlakyCapturer {
    fn hold(&self) -> HeldSpan {
        self.inner.hold()
    }

    fn pace(&self, closest: Option<Duration>) -> HeldSpan {
        *self.pace.lock() = Some(closest);
        let pace = Arc::clone(&self.pace);
        HeldSpan::new(move || *pace.lock() = None)
    }

    fn virtual_bounds(&self) -> Result<DesktopRect, CaptureError> {
        Ok(DESKTOP)
    }

    fn capture(&self, rect: DesktopRect, freshness: Freshness) -> Result<Capture, CaptureError> {
        self.asked.lock().push((rect, freshness));
        self.paced.lock().push(*self.pace.lock());
        let mut fails = self.fails.lock();
        if *fails > 0 {
            *fails -= 1;
            return Err(CaptureError::Unsupported);
        }
        drop(fails);
        self.inner.capture(rect, freshness)
    }

    fn set_buttons_in_detection(&self, include: bool) {
        self.inner.set_buttons_in_detection(include);
    }
}

/// The General program's blank search area over the desktop's centre.
pub(crate) fn with_general(h: &mut Harness) {
    h.program(
        sqyre_domain::GENERAL_PROGRAM,
        &[],
        &[(
            sqyre_domain::DEFAULT_SEARCH_AREA,
            (250, 200, 750, 600),
            (1, 1),
        )],
    );
}

/// The action error a run failed with.
pub(crate) fn failed(err: &crate::RunError) -> &crate::ActionError {
    match err {
        crate::RunError::Action { source, .. } => source,
        other => panic!("not an action error: {other:?}"),
    }
}
