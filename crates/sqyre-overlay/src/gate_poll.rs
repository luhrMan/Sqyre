//! The overlay visibility gate (`show when found` buttons), rebuilt on
//! the ports (Decision 4, simplified from today's state machine).
//!
//! One rule per gated button: look on its interval (round-robin across
//! gated buttons) only while no macro run holds the session and the
//! button is focus-eligible against the *current* active window
//! (General buttons always; a bound program's button only when its
//! binding owns that window). A look captures through the port inside
//! an `OverlayDetection` span and searches the target variants through
//! the one template search; a frame token unchanged since the last
//! look reuses that result, and found/not-found applies immediately.
//! There is no anti-stuck hold, no stale lane, and no carried foreign
//! window: a paused poller does not look, and its found-map is cleared
//! on pause so nothing resurfaces stale.
//!
//! The worker thread drives [`GatePoller::tick_once`] on the host
//! clock; tests drive it directly with a fake clock.

use crate::focus_gate::{button_is_focus_gated, program_owns_focus};
use parking_lot::Mutex;
use sqyre_domain::LogType;
use sqyre_domain::{
    kind, variant_name, EntityName, Mask, MatchMethod, NameKey, Percent, PlaneFlip,
};
use sqyre_ports::diag::{event_log, mark_site, note};
use sqyre_ports::{
    DesktopRect, FrameToken, Freshness, ImageBuf, OverlayDetection, RunCatalog, ScreenCapturer,
    SearchInput, SpanCounter, TemplateSearch, WindowBinding, WindowFocuser,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// One gated button's scheduling row: its id, poll interval, and whether
/// this tick may look at it (focus eligibility is the poller's to decide).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateButton {
    pub id: String,
    pub interval_ms: u64,
    pub eligible: bool,
}

/// The next due eligible button, scanning round-robin from `start`.
pub fn next_due<'a>(
    buttons: &'a [GateButton],
    last_poll: &HashMap<String, Instant>,
    now: Instant,
    start: usize,
) -> Option<(usize, &'a GateButton)> {
    let n = buttons.len();
    if n == 0 {
        return None;
    }
    let start = start % n;
    for k in 0..n {
        let i = (start + k) % n;
        let btn = &buttons[i];
        if btn.eligible && is_due(btn, last_poll, now) {
            return Some((i, btn));
        }
    }
    None
}

/// How long until the next eligible button is due (at least 16 ms, so
/// the worker never busy-spins; 50 ms when nothing is eligible).
pub fn next_wait(
    buttons: &[GateButton],
    last_poll: &HashMap<String, Instant>,
    now: Instant,
) -> Duration {
    let mut soonest: Option<Duration> = None;
    for btn in buttons {
        if !btn.eligible {
            continue;
        }
        if last_poll.get(&btn.id).is_none() {
            return Duration::ZERO;
        }
        if !is_due(btn, last_poll, now) {
            let remain = remain_until_due(btn, last_poll, now);
            soonest = Some(match soonest {
                Some(s) => s.min(remain),
                None => remain,
            });
        }
    }
    soonest
        .unwrap_or(Duration::from_millis(50))
        .max(Duration::from_millis(16))
}

fn remain_until_due(
    btn: &GateButton,
    last_poll: &HashMap<String, Instant>,
    now: Instant,
) -> Duration {
    match last_poll.get(&btn.id) {
        None => Duration::ZERO,
        Some(t) => Duration::from_millis(btn.interval_ms.max(1))
            .saturating_sub(now.saturating_duration_since(*t)),
    }
}

fn is_due(btn: &GateButton, last_poll: &HashMap<String, Instant>, now: Instant) -> bool {
    match last_poll.get(&btn.id) {
        None => true,
        Some(t) => {
            now.saturating_duration_since(*t) >= Duration::from_millis(btn.interval_ms.max(1))
        }
    }
}

/// One item a gated button waits for, as the look resolves it against
/// the catalog snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateTarget {
    /// Program owning the item, by key.
    pub program: NameKey,
    /// Item name, by key.
    pub item: NameKey,
    /// Item name as spelled (the variant file stem derivation keys on it).
    pub item_name: String,
    /// One named variant only, when the target names one.
    pub variant: Option<NameKey>,
}

/// One gated button's look: where to capture and what to search for.
/// Built by the façade from the app-resolved snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct GateWatch {
    /// Host spec id (`program~macro`).
    pub id: String,
    /// Owning program (`General` buttons ignore focus).
    pub program: String,
    /// The program's recorded window binding, when it has one.
    pub binding: Option<WindowBinding>,
    /// Poll interval in milliseconds.
    pub interval_ms: u64,
    /// Resolved search rectangle in desktop pixels.
    pub rect: DesktopRect,
    /// Items to look for (any hit shows the button).
    pub targets: Vec<GateTarget>,
    /// Least score a hit needs (0 to 1).
    pub tolerance: f64,
    /// Blur applied before matching.
    pub blur: u32,
    /// Match scale, percent of full size.
    pub scale: Percent<u32>,
    /// Score comparison.
    pub method: MatchMethod,
}

/// Worker-local scheduling state (kept off the shared poller so tests
/// drive it directly).
#[derive(Default)]
pub struct GateState {
    last_poll: HashMap<String, Instant>,
    /// Last `(frame token, found)` per button: an unchanged token
    /// reuses its result without searching again.
    token_cache: HashMap<String, (FrameToken, bool)>,
    cursor: usize,
    was_paused: bool,
}

/// The visibility gate worker: polls gated buttons on a background
/// thread and writes the shared found-map the hosts read.
pub struct GatePoller {
    capturer: Arc<dyn ScreenCapturer>,
    search: Arc<dyn TemplateSearch>,
    focuser: Arc<dyn WindowFocuser>,
    detection: Arc<SpanCounter>,
    running: Arc<Mutex<Option<EntityName<kind::Macro>>>>,
    catalog: Arc<Mutex<Arc<dyn RunCatalog>>>,
    watches: Arc<Mutex<Vec<GateWatch>>>,
    found_map: Arc<Mutex<HashMap<String, bool>>>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl GatePoller {
    /// Build (but do not start) a poller over shared slots. The façade
    /// starts it on the first sync that shows gated buttons.
    pub fn new(
        capturer: Arc<dyn ScreenCapturer>,
        search: Arc<dyn TemplateSearch>,
        catalog: Arc<dyn RunCatalog>,
        focuser: Arc<dyn WindowFocuser>,
        detection: Arc<SpanCounter>,
        running: Arc<Mutex<Option<EntityName<kind::Macro>>>>,
        found_map: Arc<Mutex<HashMap<String, bool>>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            capturer,
            search,
            focuser,
            detection,
            running,
            catalog: Arc::new(Mutex::new(catalog)),
            watches: Arc::new(Mutex::new(Vec::new())),
            found_map,
            stop: Arc::new(AtomicBool::new(false)),
            thread: Mutex::new(None),
        })
    }

    /// Replace the catalog snapshot looks resolve against (on commit).
    pub fn set_catalog(&self, catalog: Arc<dyn RunCatalog>) {
        *self.catalog.lock() = catalog;
    }

    /// Replace the watched gated buttons. Found-map entries for
    /// buttons no longer watched are dropped.
    pub fn set_watches(&self, watches: Vec<GateWatch>) {
        let mut slot = self.watches.lock();
        if *slot == watches {
            return;
        }
        let ids: std::collections::HashSet<&str> = watches.iter().map(|w| w.id.as_str()).collect();
        self.found_map
            .lock()
            .retain(|id, _| ids.contains(id.as_str()));
        *slot = watches;
    }

    /// Start the worker thread once.
    pub fn start(self: &Arc<Self>) {
        let mut slot = self.thread.lock();
        if slot.is_some() {
            return;
        }
        let poller = Arc::clone(self);
        let stop = Arc::clone(&self.stop);
        let join = thread::Builder::new()
            .name("sqyre-overlay-gate".into())
            .spawn(move || {
                let mut state = GateState::default();
                while !stop.load(Ordering::Relaxed) {
                    let wait = poller.tick_once(&mut state, Instant::now());
                    let deadline = Instant::now() + wait;
                    while Instant::now() < deadline {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(10));
                    }
                }
            })
            .ok();
        *slot = join.map(Some).unwrap_or(None);
        if slot.is_none() {
            note(
                LogType::OverlayVisibility.failed(),
                "overlay-gate: worker spawn failed",
            );
        }
    }

    /// Stop and join the worker.
    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(join) = self.thread.lock().take() {
            let _ = join.join();
        }
    }

    /// One worker step at `now`: pause, look at the next due eligible
    /// button, or report how long to sleep. Returns the sleep hint.
    pub fn tick_once(&self, state: &mut GateState, now: Instant) -> Duration {
        if self.running.lock().is_some() {
            if !state.was_paused {
                state.was_paused = true;
                state.last_poll.clear();
                state.token_cache.clear();
                let mut map = self.found_map.lock();
                if !map.is_empty() {
                    map.clear();
                    note(
                        LogType::OverlayVisibility,
                        "overlay-gate: paused (run active), found map cleared",
                    );
                    event_log(
                        LogType::OverlayVisibility,
                        "SQYRE_OVERLAY",
                        &[("gate", "paused_cleared")],
                    );
                }
            }
            return Duration::from_millis(50);
        }
        state.was_paused = false;
        let watches = self.watches.lock().clone();
        if watches.is_empty() {
            return Duration::from_millis(50);
        }
        state
            .last_poll
            .retain(|id, _| watches.iter().any(|w| &w.id == id));
        state
            .token_cache
            .retain(|id, _| watches.iter().any(|w| &w.id == id));
        let active = self.focuser.active().ok().flatten();
        let rows: Vec<GateButton> = watches
            .iter()
            .map(|w| GateButton {
                id: w.id.clone(),
                interval_ms: w.interval_ms,
                eligible: eligible(w, active.as_ref()),
            })
            .collect();
        let Some((idx, _)) = next_due(&rows, &state.last_poll, now, state.cursor) else {
            return next_wait(&rows, &state.last_poll, now);
        };
        let watch = &watches[idx];
        let found = self.look(watch, &mut state.token_cache);
        state.last_poll.insert(watch.id.clone(), now);
        state.cursor = idx + 1;
        let prev = self.found_map.lock().insert(watch.id.clone(), found);
        if prev != Some(found) {
            let tag = if found { "found" } else { "miss" };
            note(
                LogType::OverlayVisibility,
                &format!("overlay-gate: {tag} id={}", watch.id),
            );
            mark_site(&format!("overlay-gate:{tag}:{}", watch.id));
            event_log(
                LogType::OverlayVisibility,
                "SQYRE_OVERLAY",
                &[("gate", tag), ("id", watch.id.as_str())],
            );
        }
        next_wait(&rows, &state.last_poll, now)
    }

    /// Capture the watch rect inside a detection span and search it.
    /// An unchanged frame token reuses the last result for this button.
    fn look(
        &self,
        watch: &GateWatch,
        token_cache: &mut HashMap<String, (FrameToken, bool)>,
    ) -> bool {
        let capture = {
            let _span = self.detection.enter();
            self.capturer.capture(watch.rect, Freshness::Latest)
        };
        let capture = match capture {
            Ok(c) => c,
            Err(e) => {
                note(
                    LogType::OverlayVisibility.failed(),
                    &format!("overlay-gate: capture id={}: {e}", watch.id),
                );
                return false;
            }
        };
        if let Some((token, found)) = token_cache.get(&watch.id) {
            if *token == capture.frame {
                return *found;
            }
        }
        let found = self.search_found(watch, &capture.image);
        token_cache.insert(watch.id.clone(), (capture.frame, found));
        found
    }

    /// Any target variant hitting in `image` shows the button. A
    /// variant that cannot be searched is skipped (today's behaviour);
    /// variable/malformed targets never reach a watch.
    fn search_found(&self, watch: &GateWatch, image: &ImageBuf) -> bool {
        let catalog = Arc::clone(&self.catalog.lock());
        for target in &watch.targets {
            let (files, mask) = target_files(catalog.as_ref(), target);
            for path in &files {
                let input = SearchInput {
                    region: image,
                    template: path,
                    mask,
                    blur: watch.blur,
                    flip: PlaneFlip::None,
                    method: watch.method,
                    scale: watch.scale,
                    threshold: watch.tolerance,
                    close_distance: None,
                };
                match self.search.search(&input) {
                    Ok(out) if !out.hits.is_empty() => return true,
                    Ok(_) => {}
                    Err(e) => note(
                        LogType::OverlayVisibility.failed(),
                        &format!("overlay-gate: search {} failed: {e}", path.display()),
                    ),
                }
            }
        }
        false
    }
}

/// Eligibility against the current active window: `General` (and the
/// empty program) always; a bound program only when its binding owns
/// the active window now.
fn eligible(watch: &GateWatch, active: Option<&sqyre_ports::WindowInfo>) -> bool {
    if !button_is_focus_gated(&watch.program) {
        return true;
    }
    program_owns_focus(watch.binding.as_ref(), &watch.program, active)
}

/// Variant file paths for one target (all variants, or the one named), and
/// its item's mask.
pub fn target_files<'a>(
    catalog: &'a dyn RunCatalog,
    target: &GateTarget,
) -> (Vec<PathBuf>, Option<&'a Mask>) {
    let files = catalog.variant_files(&target.program, &target.item);
    let mask = catalog.programs().get(&target.program).and_then(|p| {
        let item = p.items.get(&target.item)?;
        p.mask_of(item)
    });
    let files = match &target.variant {
        None => files,
        Some(want) => files
            .into_iter()
            .filter(|path| NameKey::of(&variant_name(path, &target.item_name)) == *want)
            .collect(),
    };
    (files, mask)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::Program;
    use sqyre_ports::test_support::{window, ListedWindows, MapCatalog, ScriptedSearch};
    use sqyre_ports::{CaptureError, DesktopRect, Hit, SearchOutput};
    use std::collections::BTreeMap;

    /// Capturer answering scripted frame tokens (one per capture, the
    /// last repeating), so token reuse is observable.
    struct SeqCapturer {
        tokens: Mutex<std::collections::VecDeque<u64>>,
        last: Mutex<u64>,
    }

    impl SeqCapturer {
        fn new(tokens: Vec<u64>) -> Self {
            Self {
                tokens: Mutex::new(tokens.into()),
                last: Mutex::new(0),
            }
        }
    }

    impl ScreenCapturer for SeqCapturer {
        fn hold(&self) -> sqyre_ports::HeldSpan {
            sqyre_ports::HeldSpan::none()
        }

        fn virtual_bounds(&self) -> Result<DesktopRect, CaptureError> {
            Ok(DesktopRect {
                x: 0,
                y: 0,
                w: 100,
                h: 100,
            })
        }

        fn capture(
            &self,
            rect: DesktopRect,
            _freshness: Freshness,
        ) -> Result<sqyre_ports::Capture, CaptureError> {
            let token = self
                .tokens
                .lock()
                .pop_front()
                .unwrap_or_else(|| *self.last.lock());
            *self.last.lock() = token;
            let (w, h) = (rect.w.max(0) as u32, rect.h.max(0) as u32);
            let image = ImageBuf::new(w, h, vec![7u8; (w * h * 3) as usize]).map_err(|e| {
                CaptureError::Backend {
                    op: "test fill",
                    source: Arc::new(e),
                }
            })?;
            Ok(sqyre_ports::Capture {
                image,
                rect,
                frame: FrameToken::new(token),
            })
        }

        /// Its frames are scripted, buttons or not.
        fn set_buttons_in_detection(&self, _include: bool) {}
    }

    fn hit() -> SearchOutput {
        let mut out = ScriptedSearch::nothing();
        out.hits = vec![Hit {
            x: 1,
            y: 2,
            score: 0.9,
        }];
        out
    }

    fn watch(id: &str, program: &str) -> GateWatch {
        GateWatch {
            id: id.into(),
            program: program.into(),
            binding: None,
            interval_ms: 1_000,
            rect: DesktopRect {
                x: 0,
                y: 0,
                w: 10,
                h: 10,
            },
            targets: vec![GateTarget {
                program: NameKey::of(program),
                item: NameKey::of("Gem"),
                item_name: "Gem".into(),
                variant: None,
            }],
            tolerance: 0.8,
            blur: 0,
            scale: Percent(100),
            method: MatchMethod::default(),
        }
    }

    fn catalog_with(files: Vec<PathBuf>) -> MapCatalog {
        let mut variant_files = BTreeMap::new();
        variant_files.insert((NameKey::of("General"), NameKey::of("Gem")), files);
        MapCatalog {
            programs: sqyre_domain::Entities::new(),
            variant_files,
        }
    }

    fn poller(
        search: Arc<ScriptedSearch>,
        catalog: Arc<MapCatalog>,
        focuser: Arc<ListedWindows>,
        running: Arc<Mutex<Option<EntityName<kind::Macro>>>>,
        tokens: Vec<u64>,
    ) -> (Arc<GatePoller>, Arc<Mutex<HashMap<String, bool>>>) {
        let found_map = Arc::new(Mutex::new(HashMap::new()));
        let poller = GatePoller::new(
            Arc::new(SeqCapturer::new(tokens)),
            search,
            catalog,
            focuser,
            SpanCounter::new(|| {}, || {}),
            running,
            Arc::clone(&found_map),
        );
        (poller, found_map)
    }

    fn not_running() -> Arc<Mutex<Option<EntityName<kind::Macro>>>> {
        Arc::new(Mutex::new(None))
    }

    #[test]
    fn next_due_prefers_never_polled_in_round_robin() {
        let buttons = vec![
            GateButton {
                id: "a".into(),
                interval_ms: 1_000,
                eligible: true,
            },
            GateButton {
                id: "b".into(),
                interval_ms: 1_000,
                eligible: true,
            },
        ];
        let now = Instant::now();
        let last = HashMap::new();
        let (i, btn) = next_due(&buttons, &last, now, 0).expect("due");
        assert_eq!((i, btn.id.as_str()), (0, "a"));
        let (i, btn) = next_due(&buttons, &last, now, 1).expect("due");
        assert_eq!((i, btn.id.as_str()), (1, "b"));
    }

    #[test]
    fn next_due_skips_until_interval() {
        let buttons = vec![GateButton {
            id: "a".into(),
            interval_ms: 1_000,
            eligible: true,
        }];
        let now = Instant::now();
        let mut last = HashMap::new();
        last.insert("a".into(), now);
        assert!(next_due(&buttons, &last, now, 0).is_none());
        let later = now + Duration::from_millis(1_000);
        assert!(next_due(&buttons, &last, later, 0).is_some());
    }

    #[test]
    fn ineligible_buttons_are_skipped_and_wait_is_the_floor() {
        let buttons = vec![GateButton {
            id: "a".into(),
            interval_ms: 1_000,
            eligible: false,
        }];
        let now = Instant::now();
        let last = HashMap::new();
        assert!(next_due(&buttons, &last, now, 0).is_none());
        assert_eq!(next_wait(&buttons, &last, now), Duration::from_millis(50));
    }

    #[test]
    fn found_applies_immediately_and_the_interval_gates_looks() {
        let search = Arc::new(ScriptedSearch::new(vec![
            Ok(hit()),
            Ok(ScriptedSearch::nothing()),
        ]));
        let catalog = Arc::new(catalog_with(vec![PathBuf::from("gem.png")]));
        let (poller, found_map) = poller(
            search.clone(),
            catalog,
            Arc::new(ListedWindows::new(vec![])),
            not_running(),
            vec![1, 2],
        );
        poller.set_watches(vec![watch("General~Farm", "General")]);
        let mut state = GateState::default();
        let t0 = Instant::now();
        poller.tick_once(&mut state, t0);
        assert_eq!(
            found_map.lock().get("General~Farm"),
            Some(&true),
            "hit shows at once"
        );
        // Inside the interval: no second look.
        poller.tick_once(&mut state, t0 + Duration::from_millis(500));
        assert_eq!(search.asked().len(), 1);
        // After the interval (and a new frame): a miss hides at once.
        poller.tick_once(&mut state, t0 + Duration::from_millis(1_000));
        assert_eq!(
            found_map.lock().get("General~Farm"),
            Some(&false),
            "miss hides at once"
        );
        assert_eq!(search.asked().len(), 2);
    }

    #[test]
    fn an_unchanged_frame_token_reuses_the_last_result() {
        let search = Arc::new(ScriptedSearch::new(vec![Ok(hit())]));
        let catalog = Arc::new(catalog_with(vec![PathBuf::from("gem.png")]));
        let (poller, found_map) = poller(
            search.clone(),
            catalog,
            Arc::new(ListedWindows::new(vec![])),
            not_running(),
            vec![7, 7, 8],
        );
        poller.set_watches(vec![watch("General~Farm", "General")]);
        let mut state = GateState::default();
        let t0 = Instant::now();
        poller.tick_once(&mut state, t0);
        poller.tick_once(&mut state, t0 + Duration::from_millis(1_000));
        assert_eq!(
            found_map.lock().get("General~Farm"),
            Some(&true),
            "reused result"
        );
        assert_eq!(search.asked().len(), 1, "same token never re-searches");
        // A new token searches again (script exhausted: a miss).
        poller.tick_once(&mut state, t0 + Duration::from_millis(2_000));
        assert_eq!(search.asked().len(), 2);
        assert_eq!(found_map.lock().get("General~Farm"), Some(&false));
    }

    #[test]
    fn pausing_clears_the_found_map_and_looks_nothing() {
        let search = Arc::new(ScriptedSearch::new(vec![Ok(hit())]));
        let catalog = Arc::new(catalog_with(vec![PathBuf::from("gem.png")]));
        let running = not_running();
        let (poller, found_map) = poller(
            search.clone(),
            catalog,
            Arc::new(ListedWindows::new(vec![])),
            Arc::clone(&running),
            vec![1],
        );
        poller.set_watches(vec![watch("General~Farm", "General")]);
        let mut state = GateState::default();
        let t0 = Instant::now();
        poller.tick_once(&mut state, t0);
        assert_eq!(found_map.lock().get("General~Farm"), Some(&true));

        *running.lock() = Some(EntityName::new("Farm"));
        poller.tick_once(&mut state, t0 + Duration::from_millis(2_000));
        assert!(
            found_map.lock().is_empty(),
            "nothing resurfaces stale after a run"
        );
        assert_eq!(search.asked().len(), 1, "no looks while paused");
    }

    #[test]
    fn eligibility_follows_the_current_window() {
        let search = Arc::new(ScriptedSearch::new(vec![Ok(hit()), Ok(hit()), Ok(hit())]));
        let mut catalog = catalog_with(vec![PathBuf::from("gem.png")]);
        catalog.variant_files.insert(
            (NameKey::of("Game"), NameKey::of("Gem")),
            vec![PathBuf::from("gem.png")],
        );
        let catalog = Arc::new(catalog);
        let focuser = Arc::new(ListedWindows::new(vec![]));
        let (poller, found_map) = poller(
            search.clone(),
            catalog,
            focuser.clone(),
            not_running(),
            vec![1, 2, 3],
        );
        let mut bound = watch("Game~Farm", "Game");
        bound.binding = Some(WindowBinding {
            process_path: "/games/farm".into(),
            window_title: String::new(),
        });
        bound.targets[0].program = NameKey::of("Game");
        poller.set_watches(vec![bound, watch("General~Idle", "General")]);
        let mut state = GateState::default();
        let t0 = Instant::now();
        // No active window: the bound button is not looked at, General is.
        poller.tick_once(&mut state, t0);
        poller.tick_once(&mut state, t0 + Duration::from_millis(2_000));
        assert!(found_map.lock().contains_key("General~Idle"));
        assert!(
            !found_map.lock().contains_key("Game~Farm"),
            "bound button waits"
        );
        assert_eq!(
            search.asked().len(),
            2,
            "only the General button was looked at (once per tick)"
        );

        // Its window in front: now the bound button looks too.
        focuser
            .activate(&window("Farm", "farm", "/games/farm"))
            .expect("activate");
        poller.tick_once(&mut state, t0 + Duration::from_millis(3_000));
        assert_eq!(found_map.lock().get("Game~Farm"), Some(&true));
    }

    #[test]
    fn a_named_variant_only_searches_that_variant() {
        let search = Arc::new(ScriptedSearch::new(vec![Ok(hit())]));
        let mut files = vec![
            PathBuf::from("icons/Gem~Original.png"),
            PathBuf::from("icons/Gem~Shiny.png"),
        ];
        let catalog = Arc::new(catalog_with(std::mem::take(&mut files)));
        let (poller, _found) = poller(
            search.clone(),
            catalog,
            Arc::new(ListedWindows::new(vec![])),
            not_running(),
            vec![1],
        );
        let mut w = watch("General~Farm", "General");
        w.targets[0].variant = Some(NameKey::of("Shiny"));
        poller.set_watches(vec![w]);
        let mut state = GateState::default();
        poller.tick_once(&mut state, Instant::now());
        assert_eq!(
            search.asked(),
            vec![PathBuf::from("icons/Gem~Shiny.png")],
            "only the named variant is searched"
        );
    }

    #[test]
    fn a_target_is_searched_with_its_items_mask() {
        let mut catalog = catalog_with(vec![PathBuf::from("gem.png")]);
        let mut program = Program::default();
        program.items.insert(
            EntityName::new("Gem"),
            sqyre_domain::Item {
                mask: EntityName::new("Sparkle"),
                ..sqyre_domain::Item::default()
            },
        );
        let sparkle = Mask {
            inverse: true,
            ..Mask::default()
        };
        program
            .masks
            .insert(EntityName::new("Sparkle"), sparkle.clone());
        catalog.programs.insert(EntityName::new("General"), program);
        let target = GateTarget {
            program: NameKey::of("General"),
            item: NameKey::of("Gem"),
            item_name: "Gem".into(),
            variant: None,
        };
        let (files, mask) = target_files(&catalog, &target);
        assert_eq!(files, vec![PathBuf::from("gem.png")]);
        assert_eq!(mask, Some(&sparkle));
        let search = Arc::new(ScriptedSearch::new(Vec::new()));
        let (poller, _) = poller(
            Arc::clone(&search),
            Arc::new(catalog),
            Arc::new(ListedWindows::new(vec![])),
            not_running(),
            vec![1],
        );
        let image = ImageBuf::new(1, 1, vec![0; 3]).expect("a pixel");
        assert!(!poller.search_found(&watch("a", "General"), &image));
        assert_eq!(search.masks(), [Some(sparkle)]);
    }
}
