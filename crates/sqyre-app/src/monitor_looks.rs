//! Looks at the monitors, for the canvases of places drawn over them
//! (`data-editor-forms.md`, Previews of places). A canvas asks for a
//! look; one lasts until something else is selected.

#[cfg(test)]
mod tests;

use sqyre_domain::LogType;
use std::time::Duration;

use sqyre_domain::{kind, EntityId, MonitorSlot};
use sqyre_ports::{capture_area, CaptureError, Freshness, ImageBuf, Monitor, ScreenCapturer};
use sqyre_ui::{JobId, MonitorLook, MonitorPicture};

use crate::core::Core;
use crate::gate::Gate;
use crate::placement::PlaceCtx;
use crate::view::data::{DataSelection, DataTab};
use crate::view::PageKind;

/// How often, and how many times, capture that is only starting is asked
/// again.
const ASK_AGAIN: Duration = Duration::from_millis(500);
const ASKS: usize = 20;

/// Why there is no picture of a monitor.
#[derive(Debug, thiserror::Error)]
enum LookError {
    #[error("there is no monitor to look at")]
    NoMonitor,
    #[error("monitor {0} is not connected")]
    NotConnected(u32),
    #[error("looking at the screen failed")]
    Lost,
    #[error(transparent)]
    Capture(#[from] CaptureError),
}

/// What the pages show of the places on the monitors.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Shown {
    pub(crate) page: PageKind,
    pub(crate) tab: DataTab,
    pub(crate) data: Option<DataSelection>,
    pub(crate) action: Option<EntityId<kind::Action>>,
    /// Whether the prompt about a recording shows, which names places too.
    pub(crate) review: bool,
}

#[derive(Default)]
pub(crate) struct MonitorLooks {
    /// What the looks are for, and the run's Prompt over it: a look is of
    /// the moment its canvas opened.
    shown: Option<(Shown, Option<u64>)>,
    looks: Vec<(MonitorSlot, MonitorLook)>,
    taking: Vec<(MonitorSlot, JobId)>,
    /// How many pictures were taken: each one's id.
    taken: u64,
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

    /// Look at `monitor`. A second look at it, asked for by its button,
    /// waits for the screen as it is then.
    pub(crate) fn look_at(&mut self, core: &Core, gate: &Gate, monitor: MonitorSlot) {
        // A run has the screen to itself, but while its Prompt waits; the
        // canvas asks again after it.
        if gate.running && core.platform.prompts.pending().is_none() {
            return;
        }
        let freshness = match self.looks.iter().any(|(slot, _)| *slot == monitor) {
            true => Freshness::Fresh,
            false => Freshness::Latest,
        };
        self.of(monitor);
        if self.taking.iter().any(|(slot, _)| *slot == monitor) {
            return;
        }
        let monitors = core.platform.adapters.monitors.monitors();
        let Some(rect) = Monitor::in_slot(&monitors, monitor).map(|held| held.rect) else {
            let error = match monitors.is_empty() {
                true => LookError::NoMonitor,
                false => LookError::NotConnected(monitor.get()),
            };
            // A picture from while it was connected would pass for now.
            *self.of(monitor) = MonitorLook {
                picture: None,
                error: Some(error.to_string()),
            };
            return;
        };
        let capturer = core.platform.adapters.capturer.clone();
        let jobs = &core.platform.jobs;
        let job = jobs.spawn(move || picture(&*capturer, rect, freshness));
        self.taking.push((monitor, job));
        // Why the last one failed is not why this one does.
        self.of(monitor).error = None;
    }

    /// Take the pictures that are done.
    pub(crate) fn poll(&mut self, core: &Core) {
        let jobs = core.platform.jobs.clone();
        let taking = std::mem::take(&mut self.taking);
        let (done, taking) = taking.into_iter().partition(|(_, job)| jobs.is_done(*job));
        self.taking = taking;
        let done: Vec<(MonitorSlot, JobId)> = done;
        if done.is_empty() {
            return;
        }
        let scale = PlaceCtx::now(core).live_scale;
        for (monitor, job) in done {
            let taken = jobs.drain::<Result<ImageBuf, LookError>>(job);
            match taken.unwrap_or(Err(LookError::Lost)) {
                Ok(image) => {
                    self.taken += 1;
                    let id = self.taken;
                    *self.of(monitor) = MonitorLook {
                        picture: Some(MonitorPicture { id, image, scale }),
                        error: None,
                    };
                }
                Err(error) => {
                    sqyre_ports::diag::note(
                        LogType::ScreenCapture.failed(),
                        &format!("look: monitor {}: {error}", monitor.get()),
                    );
                    self.of(monitor).error = Some(error.to_string());
                }
            }
        }
    }

    /// Hand the frame the connected monitors, and the looks less those of
    /// what was `shown` before.
    pub(crate) fn show(&mut self, core: &mut Core, shown: Shown) {
        let prompt = core.platform.prompts.pending().map(|asked| asked.id);
        let shown = Some((shown, prompt));
        if self.shown != shown {
            self.shown = shown;
            self.looks.clear();
        }
        core.cx.set_monitor_looks(self.looks.clone());
        let monitors = core.platform.adapters.monitors.monitors();
        core.cx.set_monitors(monitors);
    }
}
