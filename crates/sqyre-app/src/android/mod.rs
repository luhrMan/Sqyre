//! The Android shell's Rust half: [`ShellEvents`], one slot per
//! FFI boundary the `sqyre-android` bridge exposes —
//! overlay-button runs, the run controls over other apps, and
//! document picks. The app owns every slot value and hands them
//! over once ([`ShellEvents::install`]); no static
//! holds a kit or a handler (I9). The overlay hosts themselves
//! live in `sqyre-overlay`; this module only launches.

mod kit;
mod shell;

use sqyre_domain::LogType;
use std::sync::Arc;

use parking_lot::Mutex;
pub use shell::{install_shell_handlers, DocumentPicks};
use sqyre_bridges::{Bridges, ContinueSource, ContinueWait, StopFlag};
use sqyre_domain::{kind, EntityName};
use sqyre_executor::{Launch, RunKit};
use sqyre_overlay::run_controls::{RunState, StopPlace};
use sqyre_persist::Settings;
use sqyre_ui::{JobId, Jobs, Path, Problems};

pub use kit::AndroidKit;

use crate::catalog::LibraryLookup;

/// How a continue wait can end on this platform: desktop hooks
/// feed keys; Android has no global keys, so only its on-screen
/// Continue button ends a wait (one chord only).
pub fn continue_source() -> ContinueSource {
    #[cfg(target_os = "android")]
    {
        ContinueSource::Signal
    }
    #[cfg(not(target_os = "android"))]
    {
        ContinueSource::Keys
    }
}

/// One run in flight, whoever launched it: the name it runs and
/// the job that carries its result. Foreground launches register
/// here too, so an overlay tap sees them (and the reverse).
#[derive(Clone)]
pub struct ActiveRun {
    pub name: EntityName<kind::Macro>,
    pub job: JobId,
    /// Launched by an overlay button, so the next frame adopts it
    /// as the app's running run.
    pub overlay: bool,
}

#[derive(Default)]
struct Shared {
    kit: Mutex<Option<AndroidKit>>,
    active: Mutex<Option<ActiveRun>>,
    /// Relocate drags queued by the overlay host, drained per frame.
    pending_moves: Mutex<Vec<sqyre_overlay::OverlayButtonMove>>,
    /// Context picks queued by the overlay host, drained per frame.
    pending_contexts: Mutex<Vec<sqyre_overlay::OverlayButtonContextAction>>,
    /// Where the Stop button was dropped last, taken per frame.
    pending_stop_place: Mutex<Option<StopPlace>>,
}

/// The app's shell slots, handed to the Android bridge once. A tap
/// fires on the accessibility thread, possibly while Sqyre is
/// backgrounded and no frame runs: it launches through the kit
/// snapshot ([`AndroidKit`]) on a job, and the app adopts that job
/// as its running run on its next frame.
#[derive(Clone)]
pub struct ShellEvents {
    stop: StopFlag,
    continue_wait: ContinueWait,
    picks: DocumentPicks,
    jobs: Jobs,
    problems: Arc<Mutex<Problems>>,
    shared: Arc<Shared>,
}

impl ShellEvents {
    pub fn new(bridges: &Bridges, jobs: Jobs, problems: Arc<Mutex<Problems>>) -> Self {
        Self {
            stop: bridges.stop.clone(),
            continue_wait: bridges.continue_wait.clone(),
            picks: DocumentPicks::new(),
            jobs,
            problems,
            shared: Arc::new(Shared::default()),
        }
    }

    /// The document-pick store the shell answers into (the file
    /// picker that consumes it lands with its service).
    pub fn picks(&self) -> &DocumentPicks {
        &self.picks
    }

    /// Hand the slots to the kept bridge, once, at startup.
    pub fn install(&self) {
        let run_events = self.clone();
        install_shell_handlers(Arc::new(move |name| run_events.request_overlay_run(name)));
    }

    /// What the run in flight is doing. Asks the run's job, as no frame
    /// clears an ended run while another app is in front.
    pub fn run_state(&self) -> RunState {
        match self.active() {
            Some(run) if !self.jobs.is_done(run.job) => {
                if self.continue_wait.is_waiting() {
                    RunState::Waiting
                } else {
                    RunState::Running
                }
            }
            Some(_) | None => RunState::Idle,
        }
    }

    /// The Stop button was dropped at `place`, to save on the next frame.
    pub fn request_stop_place(&self, place: StopPlace) {
        *self.shared.pending_stop_place.lock() = Some(place);
    }

    pub fn take_stop_place(&self) -> Option<StopPlace> {
        self.shared.pending_stop_place.lock().take()
    }

    /// The Continue button: end a one-chord wait, if one waits.
    pub fn request_continue(&self) {
        self.continue_wait.signal_continue();
    }

    /// An overlay button tap: launch `name` through the kit
    /// snapshot on a job, never on this thread. A run already in
    /// flight (from any origin) refuses, reported where the tap
    /// can be seen.
    pub fn request_overlay_run(&self, name: &str) {
        let name = EntityName::<kind::Macro>::new(name);
        let Some(kit) = self.kit() else {
            sqyre_ports::diag::note(
                LogType::OverlayButtons,
                &format!("overlay: start skipped no-kit name={}", name.as_str()),
            );
            self.problems.lock().error(
                Path::root(),
                format!(
                    "{} could not run from an overlay button: the library has not loaded yet",
                    name.as_str()
                ),
            );
            return;
        };
        let scope = crate::core::macro_scope(kit.lookup().macro_id(name.key()));
        if self.shared.active.lock().is_some() {
            self.problems.lock().passing(
                scope,
                format!("{} is already running", name.as_str()),
                std::time::Instant::now(),
            );
            return;
        }
        self.stop.lower();
        let job_name = name.clone();
        let run_kit = Arc::clone(kit.kit());
        let job = self
            .jobs
            .spawn(move || run_kit.launch(Launch::Overlay, &job_name));
        *self.shared.active.lock() = Some(ActiveRun {
            name,
            job,
            overlay: true,
        });
    }

    /// A relocate drag settled on the overlay host: queue the move
    /// for the next frame's one-undo-step commit. The host already
    /// moved its window; this value only reaches the library door.
    pub fn request_overlay_move(&self, id: &str, x: i32, y: i32) {
        self.shared
            .pending_moves
            .lock()
            .push(sqyre_overlay::OverlayButtonMove {
                id: id.to_string(),
                x,
                y,
            });
        sqyre_ports::diag::note(
            LogType::OverlayMoving,
            &format!("overlay: move queued id={id} x={x} y={y}"),
        );
    }

    /// A long-press context pick (`disable` / `open_settings`): queue
    /// the typed action for the next frame (disable commits through
    /// the door; settings opens the Overlay settings page).
    pub fn request_overlay_context(&self, id: &str, action: &str) {
        let row = match action {
            "open_settings" => sqyre_overlay::CTX_OPEN_SETTINGS,
            "disable" => sqyre_overlay::CTX_DISABLE,
            other => {
                sqyre_ports::diag::note(
                    LogType::OverlayButtons,
                    &format!("overlay: unknown context action={other} id={id}"),
                );
                return;
            }
        };
        let Some(action) = sqyre_overlay::action_from_context_pick(id, row) else {
            return;
        };
        self.shared.pending_contexts.lock().push(action);
    }

    /// Relocate drags queued since the last drain, in order.
    pub fn take_overlay_moves(&self) -> Vec<sqyre_overlay::OverlayButtonMove> {
        std::mem::take(&mut *self.shared.pending_moves.lock())
    }

    /// Context picks queued since the last drain, in order.
    pub fn take_overlay_contexts(&self) -> Vec<sqyre_overlay::OverlayButtonContextAction> {
        std::mem::take(&mut *self.shared.pending_contexts.lock())
    }

    /// Replace the kit snapshot: called when a commit lands (from
    /// the derived-data rebuild that follows it) and when the
    /// settings change — never per frame.
    pub fn refresh(&self, kit: RunKit, lookup: Arc<LibraryLookup>, settings: Settings) {
        let mut slot = self.shared.kit.lock();
        let generation = slot.as_ref().map_or(1, |old| old.generation() + 1);
        *slot = Some(AndroidKit::new(kit, lookup, settings, generation));
    }

    /// Whether the current kit was built under `settings` (so a
    /// settings change is the only thing left to refresh for).
    pub fn kit_is_current(&self, settings: &Settings) -> bool {
        self.kit().is_some_and(|kit| kit.settings() == settings)
    }

    /// The current kit's generation, if a kit was built.
    pub fn kit_generation(&self) -> Option<u64> {
        self.kit().map(|kit| kit.generation())
    }

    /// The run in flight, if any.
    pub fn active(&self) -> Option<ActiveRun> {
        self.shared.active.lock().clone()
    }

    /// Whether a run is in flight, from any origin.
    pub fn is_running(&self) -> bool {
        self.shared.active.lock().is_some()
    }

    /// Register a foreground launch's job, so an overlay tap sees
    /// the run and refuses like any other origin.
    pub fn note_active(&self, name: EntityName<kind::Macro>, job: JobId) {
        *self.shared.active.lock() = Some(ActiveRun {
            name,
            job,
            overlay: false,
        });
    }

    /// Clear the active run once its job was drained.
    pub fn clear_active(&self, job: JobId) {
        let mut active = self.shared.active.lock();
        if active.as_ref().is_some_and(|run| run.job == job) {
            *active = None;
        }
    }

    fn kit(&self) -> Option<AndroidKit> {
        self.shared.kit.lock().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::Key;
    use sqyre_ports::{ChordWait, ContinueWaiter, StopSignal, WaitOutcome};
    use std::time::{Duration, Instant};

    fn events() -> (ShellEvents, Bridges, Arc<Mutex<Problems>>) {
        let bridges = Bridges::new(ContinueSource::Signal);
        let problems = Arc::new(Mutex::new(Problems::new()));
        let events = ShellEvents::new(&bridges, Jobs::new(), Arc::clone(&problems));
        (events, bridges, problems)
    }

    #[test]
    fn the_run_controls_follow_the_run_without_a_frame() {
        let (events, bridges, _problems) = events();
        assert_eq!(events.run_state(), RunState::Idle);
        let waiter = bridges.continue_wait.clone();
        let (go, started) = std::sync::mpsc::channel::<()>();
        let job = events.jobs.spawn(move || {
            started.recv().expect("the test lets it go");
            let wait = ChordWait {
                keys: vec![Key::Esc],
                hold_repeat: false,
            };
            waiter.wait_for_chord(&[wait], &StopSignal::never())
        });
        events.note_active(EntityName::new("Farm"), job);
        assert_eq!(events.run_state(), RunState::Running);
        go.send(()).expect("the run waits for it");
        let until = |state: RunState| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while events.run_state() != state {
                assert!(Instant::now() < deadline, "never {state:?}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        until(RunState::Waiting);
        events.request_continue();
        until(RunState::Idle);
        assert!(events.is_running(), "no frame has cleared the run yet");
    }

    #[test]
    fn continue_reaches_a_waiting_run() {
        let (events, bridges, _problems) = events();
        let jobs = Jobs::new();
        let waiter = bridges.continue_wait.clone();
        let id = jobs.spawn(move || {
            waiter.wait_for_chord(
                &[ChordWait {
                    keys: vec![Key::Esc],
                    hold_repeat: false,
                }],
                &StopSignal::never(),
            )
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while !bridges.continue_wait.is_waiting() {
            assert!(Instant::now() < deadline, "the wait never armed");
            std::thread::sleep(Duration::from_millis(5));
        }
        events.request_continue();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(outcome) =
                jobs.drain::<Result<WaitOutcome<usize>, sqyre_ports::WaitError>>(id)
            {
                assert_eq!(outcome.expect("waited"), WaitOutcome::Done(0));
                break;
            }
            assert!(Instant::now() < deadline, "the wait never settled");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn an_overlay_tap_without_a_kit_is_reported_not_panicked() {
        let (events, _bridges, problems) = events();
        events.request_overlay_run("Farm");
        let problems = problems.lock();
        assert!(
            problems
                .iter()
                .any(|problem| problem.scope == Path::root() && problem.message.contains("Farm")),
            "the tap was reported at the root"
        );
        assert!(!events.is_running(), "nothing launched without a kit");
    }

    #[test]
    fn overlay_moves_queue_for_the_next_frames_commit() {
        let (events, _bridges, _problems) = events();
        events.request_overlay_move("Game~Farm", 30, 40);
        events.request_overlay_move("Game~Farm", 50, 60);
        assert_eq!(
            events.take_overlay_moves(),
            vec![
                sqyre_overlay::OverlayButtonMove {
                    id: "Game~Farm".into(),
                    x: 30,
                    y: 40
                },
                sqyre_overlay::OverlayButtonMove {
                    id: "Game~Farm".into(),
                    x: 50,
                    y: 60
                },
            ]
        );
        assert!(events.take_overlay_moves().is_empty(), "drained once");
    }

    #[test]
    fn overlay_context_picks_map_to_typed_actions() {
        let (events, _bridges, _problems) = events();
        events.request_overlay_context("Game~Farm", "disable");
        events.request_overlay_context("Game~Farm", "open_settings");
        events.request_overlay_context("Game~Farm", "bogus");
        assert_eq!(
            events.take_overlay_contexts(),
            vec![
                sqyre_overlay::OverlayButtonContextAction::Disable {
                    button_id: "Game~Farm".into(),
                },
                sqyre_overlay::OverlayButtonContextAction::OpenSettings {
                    button_id: "Game~Farm".into(),
                },
            ],
            "unknown actions queue nothing"
        );
    }

    #[test]
    fn the_picks_slot_is_the_shells_pick_store() {
        let (events, _bridges, _problems) = events();
        let id = events.picks().begin();
        events.picks().complete(id, "/cache/picked/a.png");
        assert_eq!(
            events.picks().take(),
            Some(Some(std::path::PathBuf::from("/cache/picked/a.png")))
        );
    }
}
