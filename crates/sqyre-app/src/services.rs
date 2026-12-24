//! Building the service sets from the adapters and bridges: the UI's
//! `Services` and a run's `RunServices`, from the same adapter values
//! (one `OsCapture` serves capture and monitors; one `VisionSearch`
//! serves template and pixel search). The app is where values meet.

use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use crate::files::{OsFilePicker, OsPathRevealer};
use parking_lot::{Condvar, Mutex};
use sqyre_bridges::Bridges;
use sqyre_capture::{OsCapture, OsWindows};
use sqyre_domain::PromptQuestion;
use sqyre_executor::{RunServices, SystemClock};
use sqyre_input::{OsHeldInputs, OsInput};
use sqyre_persist::DataDir;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_ports::CaptureSession;
use sqyre_ports::{
    CuePlayer, FilePicker, HeldInputs, Input, LoginItem, MonitorLayout, Ocr, PathRevealer,
    PixelSearch, PromptError, PromptOutcome, RunPrompt, ScreenCapturer, SharedActionLog,
    SharedClickFx, SharedHighlighter, SharedRuntimeVars, SpanCounter, StopSignal, TemplateSearch,
    Tray, Updates, WindowFocuser,
};
use sqyre_ui::Services;
use sqyre_vision::{VisionOcr, VisionSearch};

/// The platform services, built once at startup and shared by every
/// run: one trait object per port, over the OS adapters in production
/// (`new`) and over the ports fakes in tests (`fake`). The desktop
/// hosts' starting values ride along (`host`): a fake set has none, so
/// a test app opens no window anywhere.
pub struct AdapterSet {
    pub capturer: Arc<dyn ScreenCapturer>,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub session: Arc<dyn CaptureSession>,
    pub monitors: Arc<dyn MonitorLayout>,
    pub input: Arc<dyn Input>,
    pub held: Arc<dyn HeldInputs>,
    pub windows: Arc<dyn WindowFocuser>,
    pub picker: Arc<dyn FilePicker>,
    pub revealer: Arc<dyn PathRevealer>,
    pub templates: Arc<dyn TemplateSearch>,
    pub pixels: Arc<dyn PixelSearch>,
    pub ocr: Arc<dyn Ocr>,
    pub cues: Arc<dyn CuePlayer>,
    pub login_item: Arc<dyn LoginItem>,
    /// Newer releases, where a copy of Sqyre can replace itself.
    pub updates: Option<Arc<dyn Updates>>,
    /// The system tray icon, when the platform installed one
    /// (desktop only; a failed install logs and leaves this `None`).
    pub tray: Option<Rc<dyn Tray>>,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub host: Option<sqyre_overlay::HostServices>,
}

impl AdapterSet {
    pub fn new(wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self, sqyre_ports::InputError> {
        let capture = Arc::new(OsCapture::new());
        let search = Arc::new(VisionSearch::new());
        // The tray icon installs here, at startup, on the platforms
        // that have one; a failure is a diag line, never a refused
        // start (the window simply has no icon to hide behind).
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        let tray: Option<Rc<dyn Tray>> =
            match crate::tray::OsTray::install(crate::APP_ID, "Sqyre", wake) {
                Ok(tray) => Some(Rc::new(tray)),
                Err(error) => {
                    sqyre_ports::diag::note(&format!("system tray unavailable: {error}"));
                    None
                }
            };
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        let tray: Option<Rc<dyn Tray>> = {
            let _ = wake;
            None
        };
        Ok(Self {
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            host: Some(sqyre_overlay::HostServices {
                #[cfg(target_os = "linux")]
                session: capture.clone(),
                monitors: capture.clone(),
            }),
            capturer: capture.clone(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            session: capture.clone(),
            monitors: capture,
            input: Arc::new(OsInput::new()?),
            held: Arc::new(OsHeldInputs),
            windows: Arc::new(OsWindows),
            picker: Arc::new(OsFilePicker::new()),
            revealer: Arc::new(OsPathRevealer),
            templates: search.clone(),
            pixels: search,
            ocr: Arc::new(VisionOcr::new()),
            cues: Arc::new(crate::sound::OsCues::default()),
            login_item: Arc::new(crate::startup::OsLoginItem),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            updates: Some(Arc::new(crate::updates::GitHubUpdates)),
            #[cfg(not(any(target_os = "linux", target_os = "windows")))]
            updates: None,
            tray,
        })
    }

    /// The headless set tests run on: every port a fake, no host, so
    /// nothing touches a display, a pointer, or a window list
    /// (`crates/AGENTS.md`: tests run headless and deterministic).
    #[cfg(test)]
    pub(crate) fn fake() -> Self {
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        use sqyre_ports::test_support::IdleSession;
        use sqyre_ports::test_support::{
            FixedMonitors, ListedWindows, RecordingInput, RecordingRevealer, ScriptedOcr,
            ScriptedPicker, ScriptedPixels, ScriptedSearch, SolidCapturer,
        };
        use sqyre_ports::DesktopRect;
        let input = Arc::new(RecordingInput::new());
        let desktop = DesktopRect::new(0, 0, 1920, 1080);
        Self {
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            host: None,
            capturer: Arc::new(SolidCapturer::new(desktop, [0, 0, 0])),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            session: Arc::new(IdleSession { warning: None }),
            monitors: Arc::new(FixedMonitors::new(vec![desktop])),
            input: input.clone(),
            held: input,
            windows: Arc::new(ListedWindows::new(vec![])),
            picker: Arc::new(ScriptedPicker::new(vec![])),
            revealer: Arc::new(RecordingRevealer::new()),
            templates: Arc::new(ScriptedSearch::new(vec![])),
            pixels: Arc::new(ScriptedPixels::new(vec![])),
            ocr: Arc::new(ScriptedOcr::new(vec![])),
            cues: Arc::new(sqyre_ports::test_support::RecordingCues::default()),
            login_item: Arc::new(sqyre_ports::test_support::RecordingLoginItem::default()),
            updates: None,
            tray: None,
        }
    }
}

/// The shared feedback sinks: a run writes through these handles and
/// later pages read them back (logs, highlights, live variables).
#[derive(Clone)]
pub struct SharedSinks {
    pub log: Arc<SharedActionLog>,
    pub highlights: Arc<SharedHighlighter>,
    pub click_fx: Arc<SharedClickFx>,
    pub live_vars: Arc<SharedRuntimeVars>,
}

impl Default for SharedSinks {
    fn default() -> Self {
        Self {
            log: Arc::new(SharedActionLog::new()),
            highlights: Arc::new(SharedHighlighter::new()),
            click_fx: Arc::new(SharedClickFx::new()),
            live_vars: Arc::new(SharedRuntimeVars::new()),
        }
    }
}

/// How often a waiting Prompt looks at the stop flag, which
/// cannot wake it (the continue wait's own poll).
const STOP_POLL: Duration = Duration::from_millis(50);

/// The pause between a detection's looks when it sets no Interval:
/// the platform's own (`waiting-actions.md` — 500 ms on Android,
/// where capturing is dear, 100 ms elsewhere).
#[cfg(target_os = "android")]
const PLATFORM_POLL_INTERVAL_MS: u32 = 500;
#[cfg(not(target_os = "android"))]
const PLATFORM_POLL_INTERVAL_MS: u32 = 100;

/// One Prompt a run is blocked on, as the UI sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingPrompt {
    /// Monotonic id: a new prompt reusing the surface focuses and
    /// resets it again (surfaces.md).
    pub id: u64,
    pub message: String,
    pub questions: Vec<PromptQuestion>,
}

#[derive(Default)]
struct PromptState {
    pending: Option<PendingPrompt>,
    outcome: Option<PromptOutcome>,
    next_id: u64,
}

/// The run Prompt's surface service (page-shell): a run thread
/// blocks in [`RunPrompt::ask`] until the UI answers through
/// [`PromptService::answer`] or [`PromptService::cancel`], or the
/// run is stopped. A value the app hands to UI and runs alike —
/// no global behind it (I9). One prompt at a time.
#[derive(Clone, Default)]
pub struct PromptService {
    state: Arc<Mutex<PromptState>>,
    wake: Arc<Condvar>,
}

impl PromptService {
    pub fn new() -> Self {
        Self::default()
    }

    /// The prompt waiting now, if any.
    pub fn pending(&self) -> Option<PendingPrompt> {
        self.state.lock().pending.clone()
    }

    /// Answer prompt `id` (the UI's Confirm): the waiting run
    /// returns the answers. `false` when `id` is not waiting.
    pub fn answer(&self, id: u64, answers: Vec<String>) -> bool {
        self.settle(id, PromptOutcome::Answered(answers))
    }

    /// Cancel prompt `id` (the UI's Cancel): the run stops,
    /// writing nothing (waiting-actions.md).
    pub fn cancel(&self, id: u64) -> bool {
        self.settle(id, PromptOutcome::Cancelled)
    }

    fn settle(&self, id: u64, outcome: PromptOutcome) -> bool {
        let mut state = self.state.lock();
        let waiting = state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.id == id && state.outcome.is_none());
        if waiting {
            state.outcome = Some(outcome);
            self.wake.notify_all();
        }
        waiting
    }
}

/// Why a second Prompt could not open while one waits: the
/// cause travels as the ports `Backend` source, never flattened.
#[derive(Debug, thiserror::Error)]
#[error("another prompt is already open")]
struct PromptBusy;

impl RunPrompt for PromptService {
    fn ask(
        &self,
        message: &str,
        questions: &[PromptQuestion],
        stop: &StopSignal,
    ) -> Result<PromptOutcome, PromptError> {
        let id = {
            let mut state = self.state.lock();
            if state.pending.is_some() {
                return Err(PromptError::Backend {
                    op: "ask",
                    source: Arc::new(PromptBusy),
                });
            }
            state.next_id += 1;
            let id = state.next_id;
            state.pending = Some(PendingPrompt {
                id,
                message: message.to_string(),
                questions: questions.to_vec(),
            });
            state.outcome = None;
            id
        };
        loop {
            if stop.is_stopped() {
                let mut state = self.state.lock();
                if state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.id == id)
                {
                    state.pending = None;
                    state.outcome = None;
                }
                return Ok(PromptOutcome::Stopped);
            }
            let mut state = self.state.lock();
            if let Some(outcome) = state.outcome.take() {
                state.pending = None;
                return Ok(outcome);
            }
            self.wake.wait_for(&mut state, STOP_POLL);
        }
    }
}

/// The renderer's services: platform capabilities over the adapters,
/// run sinks over the shared handles, bridges for waits.
pub fn build_ui_services(
    adapters: &AdapterSet,
    bridges: &Bridges,
    shared: &SharedSinks,
    prompt: &PromptService,
    detection: Arc<SpanCounter>,
) -> Services {
    Services {
        capturer: Some(adapters.capturer.clone()),
        ocr: Some(adapters.ocr.clone()),
        focuser: Some(adapters.windows.clone()),
        picker: Some(adapters.picker.clone()),
        revealer: Some(adapters.revealer.clone()),
        input: adapters.input.clone(),
        held: adapters.held.clone(),
        templates: adapters.templates.clone(),
        pixels: adapters.pixels.clone(),
        waiter: Arc::new(bridges.continue_wait.clone()),
        prompt: Arc::new(prompt.clone()),
        detection: Arc::new(detection),
        log: shared.log.clone(),
        highlights: shared.highlights.clone(),
        click_fx: shared.click_fx.clone(),
        live_vars: shared.live_vars.clone(),
    }
}

/// A run's services, built fresh per launch around the shared
/// adapters, sinks and stop signal.
pub fn build_run_services(
    adapters: &AdapterSet,
    bridges: &Bridges,
    shared: &SharedSinks,
    prompt: &PromptService,
    data_dir: &DataDir,
    detection: Arc<SpanCounter>,
) -> RunServices {
    let variables_dir: PathBuf = data_dir.path().join("variables");
    RunServices {
        input: adapters.input.clone(),
        held: adapters.held.clone(),
        capturer: adapters.capturer.clone(),
        monitors: adapters.monitors.clone(),
        windows: adapters.windows.clone(),
        templates: adapters.templates.clone(),
        pixels: adapters.pixels.clone(),
        ocr: adapters.ocr.clone(),
        waiter: Arc::new(bridges.continue_wait.clone()),
        prompt: Arc::new(prompt.clone()),
        log: shared.log.clone(),
        highlights: shared.highlights.clone(),
        click_fx: shared.click_fx.clone(),
        live_vars: shared.live_vars.clone(),
        detection: Arc::new(detection),
        clock: Arc::new(SystemClock),
        stop: bridges.stop.signal(),
        variables_dir: Some(variables_dir),
        poll_interval: NonZeroU32::new(PLATFORM_POLL_INTERVAL_MS)
            .expect("the platform poll interval is nonzero"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{EntityName, PromptQuestionKind};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    #[test]
    fn an_unset_detection_interval_uses_the_platforms_own_pause() {
        #[cfg(target_os = "android")]
        assert_eq!(PLATFORM_POLL_INTERVAL_MS, 500);
        #[cfg(not(target_os = "android"))]
        assert_eq!(PLATFORM_POLL_INTERVAL_MS, 100);
    }

    fn text_question() -> PromptQuestion {
        PromptQuestion {
            label: "Note".into(),
            variable_name: EntityName::new("Note"),
            kind: PromptQuestionKind::Text,
        }
    }

    /// Ask on a job thread and wait (bounded) until it pends.
    fn ask_pending(
        service: &PromptService,
        stop: &StopSignal,
    ) -> (sqyre_ui::JobId, PendingPrompt, sqyre_ui::Jobs) {
        let jobs = sqyre_ui::Jobs::new();
        let run_service = service.clone();
        let stop = stop.clone();
        let questions = vec![text_question()];
        let id = jobs.spawn(move || run_service.ask("Pick", &questions, &stop));
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(pending) = service.pending() {
                return (id, pending, jobs);
            }
            assert!(Instant::now() < deadline, "prompt never pended");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn finish(jobs: &sqyre_ui::Jobs, id: sqyre_ui::JobId) -> Result<PromptOutcome, PromptError> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(outcome) = jobs.drain(id) {
                return outcome;
            }
            assert!(Instant::now() < deadline, "prompt never settled");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn an_answer_reaches_the_waiting_run() {
        let service = PromptService::new();
        let (id, pending, jobs) = ask_pending(&service, &StopSignal::never());
        assert!(service.answer(pending.id, vec!["Game~Spot".into()]));
        assert_eq!(
            finish(&jobs, id).expect("asked"),
            PromptOutcome::Answered(vec!["Game~Spot".into()])
        );
        assert!(service.pending().is_none());
    }

    #[test]
    fn a_cancel_stops_the_waiting_run_without_answers() {
        let service = PromptService::new();
        let (id, pending, jobs) = ask_pending(&service, &StopSignal::never());
        assert!(service.cancel(pending.id));
        assert_eq!(finish(&jobs, id).expect("asked"), PromptOutcome::Cancelled);
    }

    #[test]
    fn a_stop_ends_the_wait_promptly() {
        let service = PromptService::new();
        let flag = Arc::new(AtomicBool::new(false));
        let stop = StopSignal::of(flag.clone());
        let (id, _pending, jobs) = ask_pending(&service, &stop);
        flag.store(true, Ordering::SeqCst);
        assert_eq!(finish(&jobs, id).expect("asked"), PromptOutcome::Stopped);
        assert!(service.pending().is_none());
    }
}
