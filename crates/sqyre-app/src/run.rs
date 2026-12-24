//! Running macros: launches, the hotkey chooser and the run Prompt.

#[cfg(test)]
mod tests;

use sqyre_bridges::partition_pending;
use sqyre_domain::{kind, CellSelection, EntityName, PromptQuestionKind};
use sqyre_executor::{Launch, RunError, RunKit};
use sqyre_persist::HotkeyWhileRunning;
use sqyre_ui::Path;

use crate::services::build_run_services;
use crate::surfaces::Surface;
use crate::view::overlays::{ChooserRow, PromptDisplayQuestion, PromptOptionRow};
use crate::SqyreApp;

/// Derived coordinate geometries for the walk's canvases, from
/// the library snapshot. Bucket choice mirrors the executor's
/// placement rule: the bucket recorded at the primary monitor's
/// resolution when it holds the name, else the first that does
/// (map order). Non-literal edges have no geometry (the canvas
/// stays hidden; numeric editing still works).
/// The picker options one run Prompt question offers, from the
/// library snapshot the run launched with: each kind's catalog
/// list as `Program~Name` answers (a search area also carries
/// its grid, for the cell pick).
fn build_prompt_questions(
    questions: &[sqyre_domain::PromptQuestion],
    library: &sqyre_persist::Library,
) -> Vec<PromptDisplayQuestion> {
    use sqyre_domain::PROGRAM_DELIMITER;
    let wire = |program: &str, name: &str| format!("{program}{PROGRAM_DELIMITER}{name}");
    questions
        .iter()
        .map(|question| {
            let mut options = Vec::new();
            match question.kind {
                PromptQuestionKind::Text => {}
                PromptQuestionKind::Point | PromptQuestionKind::Atlas => {
                    for (program_name, program) in library.programs().iter() {
                        let program_str = program_name.as_str();
                        match question.kind {
                            PromptQuestionKind::Point => {
                                let mut seen: Vec<String> = Vec::new();
                                for bucket in program.coordinates.values() {
                                    for (name, _) in bucket.points.iter() {
                                        let wire = wire(program_str, name.as_str());
                                        if !seen.contains(&wire) {
                                            seen.push(wire.clone());
                                            options.push(PromptOptionRow {
                                                label: wire.clone(),
                                                wire,
                                                grid: None,
                                            });
                                        }
                                    }
                                }
                            }
                            _ => {
                                for (name, _) in program.atlases.iter() {
                                    options.push(PromptOptionRow {
                                        label: format!("{} · {}", program_str, name.as_str()),
                                        wire: wire(program_str, name.as_str()),
                                        grid: None,
                                    });
                                }
                            }
                        }
                    }
                }
                PromptQuestionKind::SearchArea => {
                    for (program_name, program) in library.programs().iter() {
                        let program_str = program_name.as_str();
                        let mut seen: Vec<String> = Vec::new();
                        for bucket in program.coordinates.values() {
                            for (name, area) in bucket.search_areas.iter() {
                                let wire = wire(program_str, name.as_str());
                                if !seen.contains(&wire) {
                                    seen.push(wire.clone());
                                    options.push(PromptOptionRow {
                                        label: wire.clone(),
                                        wire,
                                        grid: Some((
                                            i32::try_from(area.rows.get()).unwrap_or(i32::MAX),
                                            i32::try_from(area.cols.get()).unwrap_or(i32::MAX),
                                        )),
                                    });
                                }
                            }
                        }
                    }
                }
                PromptQuestionKind::Item => {
                    for (program_name, program) in library.programs().iter() {
                        let program_str = program_name.as_str();
                        for (name, _) in program.items.iter() {
                            let wire = wire(program_str, name.as_str());
                            options.push(PromptOptionRow {
                                label: wire.clone(),
                                wire,
                                grid: None,
                            });
                        }
                    }
                }
            }
            PromptDisplayQuestion {
                label: question.label.clone(),
                variable: question.variable_name.as_str().to_string(),
                kind: question.kind,
                options,
            }
        })
        .collect()
}

impl SqyreApp {
    /// Adopt an overlay button's run (launched from the kit
    /// snapshot on a background thread) as the app's running run:
    /// the mark, the palette's mutating-command gate and the
    /// result drain then treat it like any foreground launch.
    pub(crate) fn adopt_overlay_run(&mut self) {
        if self.running.is_some() {
            return;
        }
        let Some(active) = self.shell_events.active() else {
            return;
        };
        if !active.overlay {
            return;
        }
        self.running = Some(active.job);
        self.running_macro_id = self
            .core
            .library
            .handle
            .library()
            .macros()
            .id(active.name.key());
        self.running_macro = Some(active.name);
        self.sync_overlay_running_mark();
        self.rebuild_palette();
    }

    pub(crate) fn poll_jobs(&mut self) {
        let Some(id) = self.running else {
            return;
        };
        if !self.core.platform.jobs.is_done(id) {
            return;
        }
        let result = self.core.platform.jobs.drain::<Result<(), RunError>>(id);
        self.shell_events.clear_active(id);
        self.running = None;
        self.running_macro = None;
        self.sync_overlay_running_mark();
        let scope = self
            .running_macro_id
            .map(Path::macro_)
            .unwrap_or_else(Path::root);
        self.running_macro_id = None;
        // The palette's mutating commands return when the run ends.
        self.rebuild_palette();
        // A stopped run did not finish.
        let stopped = self.core.platform.bridges.stop.is_raised();
        match result {
            Some(Ok(())) if stopped => {}
            Some(Ok(())) => self.core.play(sqyre_ports::Cue::Finish),
            Some(Err(error)) => self.core.report.error(scope, error.to_string()),
            None => self.core.report.error(scope, "the run result was lost"),
        }
        if let Some(name) = self.restart.take() {
            self.launch_named(&name, Launch::Hotkey);
        }
    }

    pub(crate) fn launch_selected(&mut self) {
        let Some(id) = self.selected_macro else {
            return;
        };
        let Some(name) = self
            .core
            .library
            .handle
            .library()
            .macros()
            .by_id(id)
            .map(|(name, _)| name.clone())
        else {
            return;
        };
        self.launch_named(&name, Launch::Toolbar);
    }

    /// A run kit over the current library snapshot and settings:
    /// every foreground launch and every Android kit snapshot
    /// builds one the same way.
    pub(crate) fn build_kit(&self) -> RunKit {
        RunKit::new(
            self.core.settings.value.runtime.run_options(),
            build_run_services(
                &self.core.platform.adapters,
                &self.core.platform.bridges,
                &self.core.platform.shared,
                &self.prompt_service,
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
    pub(crate) fn launch_named(&mut self, name: &EntityName<kind::Macro>, origin: Launch) {
        let id = self.core.library.handle.library().macros().id(name.key());
        let scope = id.map(Path::macro_).unwrap_or_else(Path::root);
        if self.running.is_some() || self.shell_events.is_running() {
            self.core
                .report
                .error(scope, format!("{} is already running", name.as_str()));
            return;
        }
        let Some(id) = id else {
            self.core
                .report
                .error(scope, format!("{} is not in the library", name.as_str()));
            return;
        };
        self.core.platform.bridges.stop.lower();
        let kit = self.build_kit();
        let job_name = name.clone();
        let job = self
            .core
            .platform
            .jobs
            .spawn(move || kit.launch(origin, &job_name));
        self.shell_events.note_active(name.clone(), job);
        self.running = Some(job);
        self.running_macro = Some(name.clone());
        self.running_macro_id = Some(id);
        self.sync_overlay_running_mark();
        // The palette leaves out every mutating command while a
        // macro runs (shell.md), so its entries rebuild here.
        self.rebuild_palette();
    }

    /// Drain the hook thread's fired macros into the chooser
    /// queue and settle what can launch now (page-shell): a
    /// direct fire and a chord firing one macro launch at once;
    /// a chord's several wait for the chooser. While a macro
    /// runs nothing queues: its own hotkey does what the setting
    /// says, and every other press is dropped.
    pub(crate) fn drain_fired(&mut self) {
        let fired = std::mem::take(&mut *self.fired_queue.lock());
        if self.running.is_some() {
            for name in &fired {
                self.fired_while_running(name);
            }
            return;
        }
        for name in fired {
            if !self.chooser_queue.contains(&name) {
                self.chooser_queue.push(name);
            }
        }
        if !self.chooser_queue.is_empty() {
            let pending = partition_pending(
                &self.chooser_queue,
                self.core.library.handle.library().macros(),
            );
            let mut launch: Vec<EntityName<kind::Macro>> = pending.direct;
            for group in &pending.groups {
                if group.macros.len() == 1 {
                    launch.push(group.macros[0].clone());
                }
            }
            for name in launch {
                self.chooser_queue.retain(|queued| queued != &name);
                self.launch_named(&name, Launch::Hotkey);
                if self.running.is_some() {
                    break;
                }
            }
        }
        self.sync_chooser_rows();
    }

    /// A macro's hotkey fired while a macro runs (`global-keys.md`).
    fn fired_while_running(&mut self, name: &EntityName<kind::Macro>) {
        let own = self.running_macro.as_ref() == Some(name);
        let policy = self
            .core
            .settings
            .value
            .runtime
            .hotkey_while_running
            .effective();
        sqyre_ports::diag::note(&format!(
            "hotkeys: {} fired while running own={own} policy={policy:?}",
            name.as_str()
        ));
        if !own {
            return;
        }
        match policy {
            HotkeyWhileRunning::Ignore => {}
            HotkeyWhileRunning::Stop => self.core.platform.bridges.stop.raise(),
            HotkeyWhileRunning::Restart => {
                self.restart = Some(name.clone());
                self.core.platform.bridges.stop.raise();
            }
        }
    }

    /// The chooser's display rows from the queue: one group per
    /// chord and trigger, direct fires under no header.
    pub(crate) fn sync_chooser_rows(&mut self) {
        if self.chooser_queue.is_empty() {
            self.chooser_rows.clear();
            return;
        }
        let pending = partition_pending(
            &self.chooser_queue,
            self.core.library.handle.library().macros(),
        );
        let mut rows = Vec::new();
        for group in &pending.groups {
            let trigger = match group.trigger {
                sqyre_domain::HotkeyTrigger::Press => "on press",
                sqyre_domain::HotkeyTrigger::Release => "on release",
            };
            rows.push(ChooserRow::Header(format!("{} ({trigger})", group.chord)));
            for name in &group.macros {
                rows.push(ChooserRow::Macro(name.as_str().to_string()));
            }
        }
        for name in &pending.direct {
            rows.push(ChooserRow::Macro(name.as_str().to_string()));
        }
        if self.chooser_rows.is_empty() && !rows.is_empty() {
            self.opening(Surface::Chooser, None);
        }
        self.chooser_rows = rows;
    }

    /// Keep the answer drafts matched to the prompt a run is
    /// blocked on: a new prompt (its id moves) resets them and
    /// derives its picker options from the library snapshot.
    pub(crate) fn sync_prompt(&mut self) {
        match self.prompt_service.pending() {
            Some(pending) if self.prompt_seen_id != Some(pending.id) => {
                self.opening(Surface::RunPrompt, None);
                self.prompt_questions =
                    build_prompt_questions(&pending.questions, self.core.library.handle.library());
                let count = pending.questions.len();
                self.prompt_answers = vec![String::new(); count];
                self.prompt_cells = vec![CellSelection::default(); count];
                self.prompt_seen_id = Some(pending.id);
                self.prompt_focus_pending = true;
            }
            Some(_) => {}
            None => {
                self.prompt_seen_id = None;
                self.prompt_questions.clear();
                self.prompt_answers.clear();
                self.prompt_cells.clear();
            }
        }
    }

    /// Answer the pending prompt with the surface's drafts
    /// (its Confirm): the waiting run writes each answer.
    pub(crate) fn confirm_prompt(&mut self) {
        if let Some(pending) = self.prompt_service.pending() {
            self.prompt_service
                .answer(pending.id, self.prompt_answers.clone());
        }
    }
}
