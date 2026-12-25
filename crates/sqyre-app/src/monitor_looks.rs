//! Looks at the monitors, for the canvases of places drawn over them
//! (`data-editor-forms.md`, Previews of places). A canvas asks for a
//! look; one lasts until something else is selected.

#[cfg(test)]
mod tests;

use std::time::Duration;

use sqyre_domain::{kind, EntityId, MonitorSlot};
use sqyre_ports::{capture_area, CaptureError, Freshness, ImageBuf, ScreenCapturer};
use sqyre_ui::{JobId, MonitorLook, MonitorPicture};

use crate::placement::PlaceCtx;
use crate::view::data::{DataSelection, DataTab};
use crate::view::PageKind;
use crate::SqyreApp;

/// How often, and how many times, capture that is only starting is asked
/// again.
const ASK_AGAIN: Duration = Duration::from_millis(500);
const ASKS: usize = 20;

/// Why there is no picture of a monitor.
#[derive(Debug, thiserror::Error)]
enum LookError {
    #[error("there is no monitor to look at")]
    NoMonitor,
    #[error("looking at the screen failed")]
    Lost,
    #[error(transparent)]
    Capture(#[from] CaptureError),
}

/// What is selected, and the run's Prompt over it: a look is of the
/// moment its canvas opened.
#[derive(Clone, Copy, PartialEq)]
struct Shown {
    page: PageKind,
    tab: DataTab,
    data: Option<DataSelection>,
    action: Option<EntityId<kind::Action>>,
    prompt: Option<u64>,
}

#[derive(Default)]
pub(crate) struct MonitorLooks {
    shown: Option<Shown>,
    looks: Vec<(MonitorSlot, MonitorLook)>,
    taking: Vec<(MonitorSlot, JobId)>,
    /// How many pictures were taken: each one's id.
    taken: u64,
}

impl MonitorLooks {
    /// The look at `monitor`, an empty one when there was none.
    fn of(&mut self, monitor: MonitorSlot) -> &mut MonitorLook {
        let at = self.looks.iter().position(|(slot, _)| *slot == monitor);
        let at = at.unwrap_or_else(|| {
            self.looks.push((monitor, MonitorLook::default()));
            self.looks.len() - 1
        });
        &mut self.looks[at].1
    }
}

fn picture(
    capturer: &dyn ScreenCapturer,
    rect: sqyre_ports::DesktopRect,
    freshness: Freshness,
) -> Result<ImageBuf, LookError> {
    let mut asked = 1;
    loop {
        match capture_area(capturer, rect, freshness) {
            Err(error) if error.is_retryable() && asked < ASKS => {
                asked += 1;
                std::thread::sleep(ASK_AGAIN);
            }
            taken => return Ok(taken?.image),
        }
    }
}

impl SqyreApp {
    /// Look at `monitor`. A second look at it, asked for by its button,
    /// waits for the screen as it is then.
    pub(crate) fn look_at(&mut self, monitor: MonitorSlot) {
        // A run has the screen to itself, but while its Prompt waits; the
        // canvas asks again after it.
        if self.run.is_running() && self.core.platform.prompts.pending().is_none() {
            return;
        }
        let looks = &mut self.monitor_looks;
        let freshness = match looks.looks.iter().any(|(slot, _)| *slot == monitor) {
            true => Freshness::Fresh,
            false => Freshness::Latest,
        };
        looks.of(monitor);
        if looks.taking.iter().any(|(slot, _)| *slot == monitor) {
            return;
        }
        let monitors = self.core.platform.adapters.monitors.monitors();
        // A place on a monitor that is not there is taken as on the first.
        let at = monitors.iter().find(|held| held.slot == monitor);
        let Some(rect) = at.or(monitors.first()).map(|held| held.rect) else {
            looks.of(monitor).error = Some(LookError::NoMonitor.to_string());
            return;
        };
        let capturer = self.core.platform.adapters.capturer.clone();
        let jobs = &self.core.platform.jobs;
        let job = jobs.spawn(move || picture(&*capturer, rect, freshness));
        looks.taking.push((monitor, job));
    }

    /// Take the pictures that are done.
    pub(crate) fn poll_looks(&mut self) {
        let jobs = self.core.platform.jobs.clone();
        let taking = std::mem::take(&mut self.monitor_looks.taking);
        let (done, taking) = taking.into_iter().partition(|(_, job)| jobs.is_done(*job));
        self.monitor_looks.taking = taking;
        let done: Vec<(MonitorSlot, JobId)> = done;
        if done.is_empty() {
            return;
        }
        let scale = PlaceCtx::now(&self.core).live_scale;
        for (monitor, job) in done {
            let taken = jobs.drain::<Result<ImageBuf, LookError>>(job);
            let looks = &mut self.monitor_looks;
            match taken.unwrap_or(Err(LookError::Lost)) {
                Ok(image) => {
                    looks.taken += 1;
                    let id = looks.taken;
                    *looks.of(monitor) = MonitorLook {
                        picture: Some(MonitorPicture { id, image, scale }),
                        error: None,
                    };
                }
                Err(error) => {
                    sqyre_ports::diag::note(&format!("look: monitor {}: {error}", monitor.get()));
                    looks.of(monitor).error = Some(error.to_string());
                }
            }
        }
    }

    /// Hand the looks to the frame, less those of what was selected
    /// before.
    pub(crate) fn show_looks(&mut self) {
        let shown = Shown {
            page: self.page,
            tab: self.data.tab(),
            data: self.data.entity(),
            action: self.macros.selected_action(),
            prompt: self.core.platform.prompts.pending().map(|asked| asked.id),
        };
        let looks = &mut self.monitor_looks;
        if looks.shown != Some(shown) {
            looks.shown = Some(shown);
            looks.looks.clear();
        }
        self.core.cx.set_monitor_looks(looks.looks.clone());
    }
}
