//! Starting and ending runs: the steps a run takes across the areas.

use sqyre_domain::LogType;
use sqyre_domain::{kind, EntityId, EntityName};
use sqyre_executor::{Launch, RunError, RunKit};
use sqyre_persist::Library;
use sqyre_ports::HighlightSnapshot;
use sqyre_ui::{JobId, Path, Problem, Segment};
use std::time::{Duration, Instant};

use crate::android::already_running;
use crate::core::macro_scope;
use crate::feedback;
use crate::macros::action_error_path;
use crate::run::{DesktopPick, PromptChange};
use crate::services::build_run_services;
use crate::surfaces::Surface;
use crate::view::macros::MacroCenterKind;
use crate::view::overlays::run_prompt_path;
use crate::view::PageKind;
use crate::SqyreApp;

/// How long the app's end waits for a stopped run.
const LAST_RUN_WAIT: Duration = Duration::from_secs(1);

/// How long a run waits for the window, hidden for a pick on the desktop,
/// to be back.
const RETURN_WITHIN: Duration = Duration::from_secs(1);

/// Where what made a run fail is fixed: the action that failed, which can
/// be in a macro the run's own one runs, or that macro. `None` when only the
/// macro that was started can say.
fn failed_at(library: &Library, error: &RunError) -> Option<Path> {
    let macro_ = |name: &EntityName<kind::Macro>| library.macros().id(name.key());
    match error {
        RunError::Action { action, .. } => {
            library.action_macro(*action)?;
            Some(Path::action(*action))
        }
        RunError::InvalidMacro { name, source } => {
            let id = macro_(name)?;
            let action = action_error_path(library, id, source);
            Some(action.unwrap_or_else(|| Path::macro_(id)))
        }
        RunError::NoRoot { name } | RunError::Panicked { name, .. } => {
            macro_(name).map(Path::macro_)
        }
        RunError::MissingMacro { .. } | RunError::Cycle { .. } | RunError::DepthExceeded { .. } => {
            None
        }
    }
}

impl SqyreApp {
    /// Adopt an overlay button's run (launched from the kit
    /// snapshot on a background thread) as the app's running run:
    /// the mark, the palette's mutating-command gate and the
    /// result drain then treat it like any foreground launch.
    pub(crate) fn adopt_overlay_run(&mut self) {
        if self.run.is_running() {
            return;
        }
        let Some(active) = self.shell_events.active() else {
            return;
        };
        if !active.overlay {
            return;
        }
        let macros = self.core.library.handle.library().macros();
        let id = macros.id(active.name.key());
        self.run_started(active.name, id, active.job);
    }

    /// Stop the run as the app ends, and wait for it to let go of what it
    /// holds down: its thread ends with the process. One that does not stop
    /// in time has its inputs let go for it.
    pub(crate) fn end_run_for_good(&mut self) {
        // First, so that a run which has just ended does not start again.
        self.run.stop(&self.core.platform.bridges.stop);
        self.poll_runs();
        let Some(job) = self.run.job() else {
            return;
        };
        let deadline = Instant::now() + LAST_RUN_WAIT;
        while !self.core.platform.jobs.is_done(job) {
            if Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            if self.core.settings.value.runtime.release_held_inputs {
                if let Err(error) = self.core.platform.adapters.held.release_all() {
                    sqyre_ports::diag::note(
                        LogType::Application.failed(),
                        &format!("quit: held inputs not let go: {error}"),
                    );
                }
            }
            return;
        }
    }

    /// Take in every run since the last frame: an overlay button may have
    /// started several over another app, where no frame runs.
    pub(crate) fn poll_runs(&mut self) {
        loop {
            self.adopt_overlay_run();
            if !self.poll_run() {
                return;
            }
        }
    }

    /// End the run whose job is done, and start it again when its hotkey
    /// asked for that. Whether one ended.
    pub(crate) fn poll_run(&mut self) -> bool {
        let Some(ended) = self.run.take_ended(&self.core.platform.jobs) else {
            return false;
        };
        let superseded = self.shell_events.clear_active(ended.job);
        // The palette's mutating commands return when the run ends.
        self.rebuild_palette();
        // A stopped run did not finish.
        let stopped = self.core.platform.bridges.stop.is_raised();
        let scope = ended.scope;
        match ended.result {
            // The stop flag is the last run's, and only its end is news.
            Some(Ok(())) if stopped || superseded => {}
            Some(Ok(())) => self.core.play(sqyre_ports::Cue::Finish),
            Some(Err(error)) => {
                let library = self.core.library.handle.library();
                let at = failed_at(library, &error).unwrap_or_else(|| scope.clone());
                let problem = crate::parts::run_problem(at, &error);
                self.core.report.run_failed(scope, problem);
            }
            None => {
                let lost = Problem::error(scope.clone(), "the run result was lost");
                self.core.report.run_failed(scope, lost);
            }
        }
        if let Some(name) = ended.restart {
            self.launch(&name, Launch::Hotkey);
        }
        true
    }

    pub(crate) fn launch_selected(&mut self) {
        let macros = self.core.library.handle.library().macros();
        let selected = self.macros.selected().and_then(|id| macros.by_id(id));
        if let Some(name) = selected.map(|(name, _)| name.clone()) {
            self.launch(&name, Launch::Toolbar);
        }
    }

    /// A run kit over the current library snapshot and settings:
    /// every foreground launch and every Android kit snapshot
    /// builds one the same way.
    pub(crate) fn build_kit(&self) -> RunKit {
        RunKit::new(
            self.core.settings.value.runtime.run_options(),
            build_run_services(
                &self.core.platform,
                &self.core.library.data_dir,
                self.overlay.detection(),
            ),
            self.core.library.lookup.clone(),
            self.core.library.catalog.clone(),
        )
    }

    /// The one way a run starts, from every origin (toolbar,
    /// hotkey, chooser pick): one `RunKit`, one error for a macro
    /// that cannot run. The running mark follows the run, never
    /// the list selection (S8). An overlay button launches through
    /// the kit snapshot instead (a background thread cannot hold
    /// `&mut self`), then the next frame adopts its job as the
    /// running run.
    pub(crate) fn launch(&mut self, name: &EntityName<kind::Macro>, origin: Launch) {
        let id = self.core.library.handle.library().macros().id(name.key());
        let scope = macro_scope(id);
        if self.run.is_running() || self.shell_events.is_running() {
            already_running(&self.core.report.problems, scope, name);
            return;
        }
        if id.is_none() {
            self.core
                .report
                .error(scope, format!("{} is not in the library", name.as_str()));
            return;
        }
        let kit = self.build_kit();
        let job_name = name.clone();
        let held = self.core.platform.adapters.held.clone();
        held.clear_for_run();
        let started = self.shell_events.start(name.clone(), false, move || {
            held.settle_for_run();
            kit.launch(origin, &job_name)
        });
        match started {
            Some(job) => self.run_started(name.clone(), id, job),
            // An overlay button's run came in between.
            None => already_running(&self.core.report.problems, scope, name),
        }
    }

    pub(crate) fn run_started(
        &mut self,
        name: EntityName<kind::Macro>,
        id: Option<EntityId<kind::Macro>>,
        job: JobId,
    ) {
        let scope = macro_scope(id);
        self.core.report.run_started(&scope);
        self.run.started(name, id, job);
        // The palette leaves out every mutating command while a
        // macro runs (shell.md), so its entries rebuild here.
        self.rebuild_palette();
    }

    /// What a run highlights in the tree that shows.
    pub(crate) fn run_highlight(&self) -> HighlightSnapshot {
        let tree_shown = self.page == PageKind::Macros && self.macros.shows(MacroCenterKind::Tree);
        if tree_shown && self.run.is_running() {
            feedback::highlight(&self.core, self.macros.selected())
        } else {
            HighlightSnapshot::default()
        }
    }

    /// Settle what the hooks fired (page-shell): a direct fire and a
    /// chord firing one macro launch at once; a chord's several wait for
    /// the chooser.
    pub(crate) fn drain_fired(&mut self) {
        self.run.take_fired(&self.core);
        if self.run.is_running() {
            return;
        }
        while !self.run.is_running() {
            let library = self.core.library.handle.library();
            let Some(name) = self.run.take_unshared(library) else {
                break;
            };
            self.launch(&name, Launch::Hotkey);
        }
        if self.run.sync_chooser(self.core.library.handle.library()) {
            self.opening(Surface::Chooser, None);
        }
    }

    /// Follow the Prompt a run waits on: a screen pick its answers asked
    /// for goes with it. A new one brings the window to the front, wherever
    /// it was (`waiting-actions.md`).
    pub(crate) fn sync_prompt(&mut self) {
        match self.run.sync_prompt(&self.core) {
            PromptChange::Asked => {
                self.macros.drop_prompt_pick(&self.core);
                self.opening(Surface::RunPrompt, None);
                if !self.pick_next_on_desktop() {
                    self.set_tray_visible(true);
                }
            }
            PromptChange::Unchanged => self.follow_desktop_pick(),
            PromptChange::Nothing => self.macros.drop_prompt_pick(&self.core),
        }
    }

    /// Open the cells pick of the Prompt's next question with a preset area
    /// on the desktop. Whether there was one.
    fn pick_next_on_desktop(&mut self) -> bool {
        while let Some(question) = self.run.next_to_pick() {
            let question = run_prompt_path().child(Segment::Index(question));
            self.pick_on_screen(&question.child(Segment::Field("pick-cells")));
            if self.macros.picked_question().is_some() {
                self.run.picks_on_desktop(self.core.cx.window_focused());
                return true;
            }
        }
        false
    }

    /// Go on after the cells of a question on the desktop are picked: to
    /// the next such question, then past the Prompt once all is answered,
    /// else back to its dialog.
    fn follow_desktop_pick(&mut self) {
        let focused = self.core.cx.window_focused();
        if let Some(question) = self.macros.picked_question() {
            if self.run.is_on_desktop(question) {
                self.run.picks_on_desktop(focused);
            }
            return;
        }
        match self.run.desktop_pick() {
            None => {}
            Some(DesktopPick::Picking { hides }) => {
                if self.pick_next_on_desktop() {
                    return;
                }
                if !self.run.is_answered() {
                    self.run.set_desktop_pick(None);
                    self.set_tray_visible(true);
                } else if hides {
                    let since = Instant::now();
                    self.run
                        .set_desktop_pick(Some(DesktopPick::Returning { since }));
                    self.core.cx.request_focus();
                    self.core.platform.jobs.wake();
                } else {
                    self.confirm_desktop_pick();
                }
            }
            Some(DesktopPick::Returning { since }) => {
                if focused || since.elapsed() >= RETURN_WITHIN {
                    self.confirm_desktop_pick();
                } else {
                    self.core.platform.jobs.wake();
                }
            }
        }
    }

    fn confirm_desktop_pick(&mut self) {
        self.run.set_desktop_pick(None);
        self.run.confirm_prompt(&self.core.platform.prompts);
    }
}
