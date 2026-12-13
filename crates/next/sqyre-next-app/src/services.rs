//! Building the service sets from the adapters and bridges: the UI's
//! `Services` and a run's `RunServices`, from the same adapter values
//! (one `OsCapture` serves capture and monitors; one `VisionSearch`
//! serves template and pixel search). No helper in the new tree
//! assembled these before; the app is where values meet.

use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::Arc;

use sqyre_next_adapters::{OsCapture, OsHeldInputs, OsInput, OsWindows, VisionOcr, VisionSearch};
use sqyre_next_bridges::Bridges;
use sqyre_next_executor::{RunServices, SystemClock};
use sqyre_next_persist::DataDir;
use sqyre_next_ports::{
    PromptError, PromptOutcome, RunPrompt, SharedActionLog, SharedClickFx, SharedHighlighter,
    SharedRuntimeVars, SpanCounter, StopSignal,
};
use sqyre_next_ui::Services;

/// The OS adapters, built once at startup and shared by every run.
pub struct AdapterSet {
    pub capture: Arc<OsCapture>,
    pub input: Arc<OsInput>,
    pub search: Arc<VisionSearch>,
    pub ocr: Arc<VisionOcr>,
}

impl AdapterSet {
    pub fn new() -> Result<Self, sqyre_next_ports::InputError> {
        Ok(Self {
            capture: Arc::new(OsCapture::new()),
            input: Arc::new(OsInput::new()?),
            search: Arc::new(VisionSearch::new()),
            ocr: Arc::new(VisionOcr::new()),
        })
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

/// A Prompt with no surface yet: cancelling stops the run, which is
/// the honest outcome until `page-shell` shows the prompt surface.
struct CancelPrompt;

impl RunPrompt for CancelPrompt {
    fn ask(
        &self,
        _message: &str,
        _questions: &[sqyre_next_domain::PromptQuestion],
        _stop: &StopSignal,
    ) -> Result<PromptOutcome, PromptError> {
        Ok(PromptOutcome::Cancelled)
    }
}

/// The renderer's services: platform capabilities over the adapters,
/// run sinks over the shared handles, bridges for waits.
pub fn build_ui_services(
    adapters: &AdapterSet,
    bridges: &Bridges,
    shared: &SharedSinks,
) -> Services {
    Services {
        capturer: Some(adapters.capture.clone()),
        ocr: Some(adapters.ocr.clone()),
        focuser: Some(Arc::new(OsWindows)),
        input: adapters.input.clone(),
        held: Arc::new(OsHeldInputs),
        templates: adapters.search.clone(),
        pixels: adapters.search.clone(),
        waiter: Arc::new(bridges.continue_wait.clone()),
        prompt: Arc::new(CancelPrompt),
        detection: Arc::new(SpanCounter::new(|| {}, || {})),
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
    data_dir: &DataDir,
) -> RunServices {
    let variables_dir: PathBuf = data_dir.path().join("variables");
    RunServices {
        input: adapters.input.clone(),
        held: Arc::new(OsHeldInputs),
        capturer: adapters.capture.clone(),
        monitors: adapters.capture.clone(),
        windows: Arc::new(OsWindows),
        templates: adapters.search.clone(),
        pixels: adapters.search.clone(),
        ocr: adapters.ocr.clone(),
        waiter: Arc::new(bridges.continue_wait.clone()),
        prompt: Arc::new(CancelPrompt),
        log: shared.log.clone(),
        highlights: shared.highlights.clone(),
        click_fx: shared.click_fx.clone(),
        live_vars: shared.live_vars.clone(),
        detection: Arc::new(SpanCounter::new(|| {}, || {})),
        clock: Arc::new(SystemClock),
        stop: bridges.stop.signal(),
        variables_dir: Some(variables_dir),
        poll_interval: NonZeroU32::new(100).expect("100 is nonzero"),
    }
}
