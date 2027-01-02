//! What a run shows while it goes (`playback-input.md`): the running
//! action in the tree, and a marker where each press lands.

use std::time::Duration;

#[cfg(any(target_os = "linux", target_os = "windows"))]
use crate::settings::basic_path;
use sqyre_domain::{kind, EntityId};
use sqyre_ports::HighlightSnapshot;

use crate::core::Core;

/// How often the tree shows a run's progress.
const HIGHLIGHT_EVERY: Duration = Duration::from_millis(66);

/// Where a run's presses are marked, while that is on.
#[derive(Default)]
pub(crate) struct RunFeedback {
    /// The click marker's own thread, there only while its setting is on.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    marker: Option<sqyre_overlay::click_fx::ClickFxHost>,
}

/// What the run going on highlights in the tree of the macro `selected`,
/// asking for the next look at it.
pub(crate) fn highlight(core: &Core, selected: Option<EntityId<kind::Macro>>) -> HighlightSnapshot {
    if !core.settings.value.runtime.highlight_active_action {
        return HighlightSnapshot::default();
    }
    core.platform.jobs.wake_after(HIGHLIGHT_EVERY);
    let run = core.platform.shared.highlights.snapshot();
    let library = core.library.handle.library();
    let selected = selected
        .and_then(|id| library.macros().by_id(id))
        .map(|(name, _)| name);
    // A run is of a macro, or of one it runs in turn.
    if run.macro_.as_ref() == selected {
        run
    } else {
        HighlightSnapshot::default()
    }
}

impl RunFeedback {
    /// Follow the settings that say what a run shows.
    pub(crate) fn follow_settings(&mut self, core: &mut Core) {
        let runtime = &core.settings.value.runtime;
        let shared = &core.platform.shared;
        shared
            .highlights
            .set_enabled(runtime.highlight_active_action);
        shared.click_fx.set_enabled(runtime.click_effect);
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        self.sync_marker(core);
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn sync_marker(&mut self, core: &mut Core) {
        let color = crate::settings::mark_color(&core.settings.value.ui);
        let runtime = &mut core.settings.value.runtime;
        let click_fx = &core.platform.shared.click_fx;
        // Without a desktop (a test's fakes) there is nothing to mark.
        if !runtime.click_effect || core.platform.adapters.host.is_none() {
            if self.marker.take().is_some() {
                click_fx.set_listener(None);
            }
            return;
        }
        if self.marker.is_none() {
            match sqyre_overlay::click_fx::ClickFxHost::start(color) {
                Ok(host) => {
                    click_fx.set_listener(Some(host.listener()));
                    self.marker = Some(host);
                    core.report.forget(&basic_path("click_effect"));
                }
                Err(error) => {
                    // Off, or every change after this would try again.
                    runtime.click_effect = false;
                    let problem = format!("Clicks cannot be marked: {error}");
                    core.report.error(basic_path("click_effect"), problem);
                }
            }
        }
        if let Some(host) = &self.marker {
            let bounds = sqyre_persist::settings::bounds::CLICK_FLASH_MS;
            host.set_color(color);
            host.set_flash_ms(bounds.clamp(runtime.click_flash_ms));
        }
    }
}

#[cfg(test)]
mod tests;
