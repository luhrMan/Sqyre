//! What the user presses and points at on the desktop, put where it was
//! asked for: the steps that takes across the areas (`recording-input.md`).

#[cfg(test)]
mod tests;

use std::time::Instant;

use sqyre_bridges::RecordEvent;
use sqyre_domain::{kind, ActionKind, CoordRef, EntityId};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_ports::DesktopRect;
use sqyre_ui::{Path, Segment};

use crate::data::tools::{screen_cap_path, shot_area};
use crate::forms::ACTION_FORM;
use crate::macros::key_record::{KeyField, KeyForm};
use crate::macros::screen_pick::Answer;
use crate::macros::temporary;
use crate::surfaces::Surface;
use crate::view::data::DataTab;
use crate::view::PageKind;
use crate::{recorder, seed, SqyreApp};

/// What the mouse path being recorded is for.
pub(crate) enum PathFor {
    FollowPath(EntityId<kind::Action>),
    MousePath(EntityId<kind::MousePath>),
}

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
        if self.arm_recording() {
            self.path_for = None;
        }
    }

    /// Record what the mouse and keys do, until Esc. Whether it began.
    pub(crate) fn arm_recording(&mut self) -> bool {
        if self.run.is_running() {
            let scope = crate::core::macro_scope(self.macros.selected());
            self.core.report.passing(scope, "Stop the run to record");
            return false;
        }
        let ready = seed::ensure_temporary_program(
            &mut self.core.library.handle,
            &mut self.core.library.live_filters,
        )
        .is_ok()
            && self.hooks.feed_recordings();
        if ready {
            self.opening(Surface::Recording, None);
            let bridges = &self.core.platform.bridges;
            bridges.recording.arm_over(bridges.chords.pressed_keys());
        }
        ready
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

    /// Record a mouse path for the form with the button at `path`.
    pub(crate) fn record_path(&mut self, path: &Path) {
        let asked = self.path_asked_at(path);
        if asked.is_some() && self.arm_recording() {
            self.path_for = asked;
        }
    }

    /// What the button at `path` records a mouse path for.
    fn path_asked_at(&self, path: &Path) -> Option<PathFor> {
        match path.segments() {
            [.., Segment::MousePath(id), Segment::Field(_)] => Some(PathFor::MousePath(*id)),
            segments => {
                let form = self.macros.form_on_show(self.settings.open_default());
                let form = form.filter(|_| segments.strip_prefix(ACTION_FORM).is_some());
                form.map(|action| PathFor::FollowPath(action.id))
            }
        }
    }

    /// Hand on a finished recording: the mouse path it was made for, else
    /// the actions to ask about.
    pub(crate) fn recording_finished(&mut self, started: Instant, events: Vec<RecordEvent>) {
        let Some(asked) = self.path_for.take() else {
            self.ask_recorded(started, events);
            return;
        };
        let Some(recorded) = recorder::whole_path(&events) else {
            let problem = "The mouse did not move, so no path was recorded";
            self.core.report.passing(Path::root(), problem);
            return;
        };
        match asked {
            PathFor::MousePath(id) => {
                let gate = self.gate();
                if !gate.refuses(&self.core.report, Path::root(), "keep the recorded path") {
                    self.data.set_path(&mut self.core, id, recorded.steps);
                }
            }
            PathFor::FollowPath(id) => {
                let Some(wire) = temporary::create_path(&mut self.core, recorded) else {
                    return;
                };
                self.edit_form_action(|action| {
                    let ActionKind::FollowPath(follow) = &mut action.kind else {
                        return false;
                    };
                    if action.id != id {
                        return false;
                    }
                    follow.path = CoordRef::parse(&wire);
                    if follow.start.is_unset() {
                        follow.start = CoordRef::parse(&wire);
                    }
                    true
                });
            }
        }
    }
}
