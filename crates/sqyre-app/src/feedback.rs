//! What a run shows while it goes (`playback-input.md`): the running
//! action in the tree, and a marker where each press lands.

use std::time::Duration;

use sqyre_ports::HighlightSnapshot;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_ui::Path;

use crate::view::macros::MacroCenterKind;
use crate::view::PageKind;
use crate::SqyreApp;

/// How often the tree shows a run's progress.
const HIGHLIGHT_EVERY: Duration = Duration::from_millis(66);

/// The click marker's own thread, there only while its setting is on.
#[cfg(any(target_os = "linux", target_os = "windows"))]
#[derive(Default)]
pub(crate) struct ClickMarker {
    host: Option<sqyre_overlay::click_fx::ClickFxHost>,
}

impl SqyreApp {
    /// What a run highlights in the tree that shows, asking for the next
    /// look while there is one to take.
    pub(crate) fn run_highlight(&self) -> HighlightSnapshot {
        let shown = self.page == PageKind::Macros && self.macros.shows(MacroCenterKind::Tree);
        if !shown
            || !self.run.is_running()
            || !self.core.settings.value.runtime.highlight_active_action
        {
            return HighlightSnapshot::default();
        }
        self.core.platform.jobs.wake_after(HIGHLIGHT_EVERY);
        let run = self.core.platform.shared.highlights.snapshot();
        let library = self.core.library.handle.library();
        let selected = self
            .macros
            .selected()
            .and_then(|id| library.macros().by_id(id))
            .map(|(name, _)| name);
        // A run is of a macro, or of one it runs in turn.
        if run.macro_.as_ref() == selected {
            run
        } else {
            HighlightSnapshot::default()
        }
    }

    /// Follow the settings that say what a run shows.
    pub(crate) fn sync_run_feedback(&mut self) {
        let runtime = &self.core.settings.value.runtime;
        let shared = &self.core.platform.shared;
        shared
            .highlights
            .set_enabled(runtime.highlight_active_action);
        shared.click_fx.set_enabled(runtime.click_effect);
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        self.sync_click_marker();
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn sync_click_marker(&mut self) {
        let runtime = &mut self.core.settings.value.runtime;
        let click_fx = &self.core.platform.shared.click_fx;
        // Without a desktop (a test's fakes) there is nothing to mark.
        if !runtime.click_effect || self.core.platform.adapters.host.is_none() {
            if self.click_marker.host.take().is_some() {
                click_fx.set_listener(None);
            }
            return;
        }
        if self.click_marker.host.is_none() {
            match sqyre_overlay::click_fx::ClickFxHost::start() {
                Ok(host) => {
                    click_fx.set_listener(Some(host.listener()));
                    self.click_marker.host = Some(host);
                }
                Err(error) => {
                    // Off, or every change after this would try again.
                    runtime.click_effect = false;
                    let problem = format!("Clicks cannot be marked: {error}");
                    self.core.report.error(Path::root(), problem);
                }
            }
        }
        if let Some(host) = &self.click_marker.host {
            let bounds = sqyre_persist::settings::bounds::CLICK_FLASH_MS;
            host.set_flash_ms(bounds.clamp(runtime.click_flash_ms));
        }
    }
}

#[cfg(test)]
mod tests;
