//! What the user presses and points at on the desktop, put where it was
//! asked for: the steps that takes across the areas (`recording-input.md`).

use std::time::Instant;

use sqyre_bridges::RecordEvent;
use sqyre_domain::{kind, CoordRef};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_ports::DesktopRect;
use sqyre_ui::Path;

use crate::data::tools::{screen_cap_path, shot_area};
use crate::macros::key_record::{KeyField, KeyForm};
use crate::macros::screen_pick::Answer;
use crate::surfaces::Surface;
use crate::view::data::DataTab;
use crate::view::PageKind;
use crate::{seed, SqyreApp};

impl SqyreApp {
    /// Open the key recorder for the field at `path` (its last segment is
    /// the Record button's `record`), when there is one.
    pub(crate) fn open_key_record(&mut self, path: &Path) {
        let default = self.settings.open_default();
        if let Some(field) = self.macros.key_field(default, path) {
            self.begin_key_record(field);
        }
    }

    /// Begin waiting on a chord for `field`.
    pub(crate) fn begin_key_record(&mut self, field: KeyField) {
        // The Hotkey popup's recorder is opened from inside it.
        let from = match field.form {
            KeyForm::Settings => Some(Surface::TreePopup),
            KeyForm::Action => None,
        };
        self.opening(Surface::KeyRecorder, from);
        self.macros.record_key(&self.core, field);
    }

    /// Save the open key record into the field it is for.
    pub(crate) fn save_key_record(&mut self) {
        if let Some(edit) = self.macros.save_key_record(&self.core) {
            self.edit_form_action(|action| edit.write(action));
        }
    }

    /// The search area that a question of the run's Prompt has as its
    /// answer now, while cells are picked for it.
    fn answered_area(&self) -> Option<CoordRef<kind::SearchArea>> {
        self.run.answered_area(self.macros.picked_question()?)
    }

    /// Pick what the field at `path` holds on the desktop. Cells for a
    /// question of the run's Prompt are not asked for where its answer's
    /// grid is not on the desktop.
    pub(crate) fn pick_on_screen(&mut self, path: &Path) {
        let default = self.settings.open_default();
        self.macros.pick_on_screen(&self.core, default, path);
        if let Some(answered) = self.answered_area() {
            if !self.macros.has_cells_to_pick(&self.core, answered) {
                self.macros.drop_prompt_pick(&self.core);
            }
        }
    }

    /// What a cells pick outlines on the desktop, and what it fills.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn cell_pick_marks(&self) -> Option<(DesktopRect, Vec<DesktopRect>)> {
        let default = self.settings.open_default();
        let answered = self.answered_area();
        self.macros.cell_pick_marks(&self.core, default, answered)
    }

    /// Put what was picked on the desktop where it goes, one by one: each
    /// drag of a cells pick builds on the one before.
    pub(crate) fn poll_screen_pick(&mut self) {
        loop {
            let answered = self.answered_area();
            let default = self.settings.open_default();
            let core = &mut self.core;
            let picked = self.macros.poll_screen_pick(core, default, answered);
            match picked {
                Some(Answer::Field(edit)) => self.edit_form_action(|action| edit.write(action)),
                Some(Answer::Prompt { question, wire }) => self.run.set_answer(question, &wire),
                Some(Answer::ShotArea(wire)) => self.show_shot_area(&wire),
                None => return,
            }
        }
    }

    /// Pick an area on the screen for Screen Cap.
    pub(crate) fn pick_shot_area(&mut self) {
        if !self.macros.picks_on_screen() && self.gate().may_change() {
            self.macros.pick_shot_area(&self.core, &screen_cap_path());
        }
    }

    /// Select the search area `wire` names, in Screen Cap.
    fn show_shot_area(&mut self, wire: &str) {
        let found = shot_area(self.core.library.handle.library(), wire);
        self.refresh_if_changed();
        if let Some(path) = found {
            self.show_page(PageKind::Data);
            self.select(&DataTab::ScreenCap.path());
            self.select(&path);
        }
    }

    /// Start recording a macro, unless a run has the input.
    pub(crate) fn start_recording(&mut self) {
        if self.run.is_running() {
            let scope = self
                .macros
                .selected()
                .map(Path::macro_)
                .unwrap_or_else(Path::root);
            self.core.report.error(scope, "Stop the run to record");
        } else if seed::ensure_temporary_program(
            &mut self.core.library.handle,
            &mut self.core.library.live_filters,
        )
        .is_ok()
            && self.hooks.feed_recordings()
        {
            self.opening(Surface::Recording, None);
            let bridges = &self.core.platform.bridges;
            bridges.recording.arm_over(bridges.chords.pressed_keys());
        }
    }

    /// The desktop's record shortcut: it starts a recording only where one
    /// has a macro to go to, and never over one still waiting for Add.
    pub(crate) fn drain_record_request(&mut self) {
        if !self.hooks.take_record_request() {
            return;
        }
        if self.macros.asks_about_recording() {
            self.core
                .report
                .error(Path::root(), "Add or cancel the last recording first");
        } else if self.macros.selected().is_none() {
            self.core
                .report
                .error(Path::root(), "Select a macro to record into");
        } else {
            self.start_recording();
        }
    }

    /// Ask whether to add a finished recording.
    pub(crate) fn ask_recorded(&mut self, started: Instant, events: Vec<RecordEvent>) {
        if self.macros.ask_recorded(&self.core, started, events) {
            self.opening(Surface::Recorded, None);
        }
    }

    /// Add the recording that was asked about. One that could not be
    /// added is still there to add.
    pub(crate) fn add_recorded(&mut self) {
        let gate = self.gate();
        if !gate.refuses(&self.core.report, Path::root(), "add the recording") {
            self.macros.add_recorded(&mut self.core);
        }
    }
}
