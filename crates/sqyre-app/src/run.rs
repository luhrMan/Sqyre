//! What runs and what waits: the running macro, the macros whose hotkeys
//! fired, the chooser between them and the answers to a run's Prompt. A run
//! starts in `launch.rs`.

#[cfg(test)]
mod tests;

use sqyre_domain::LogType;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;

use parking_lot::Mutex;
use sqyre_bridges::{partition_pending, StopFlag};
use sqyre_domain::{
    kind, program_ref, CoordRef, Coordinates, Entities, EntityId, EntityKind, EntityName, ItemRef,
    Kind, NameKey, ProgramEntityKind, PromptQuestion, PromptQuestionKind,
};
use sqyre_executor::{Launch, RunError};
use sqyre_persist::{HotkeyWhileRunning, Library};
use sqyre_ui::{JobId, Jobs, Path, RefOption};

use crate::catalog::named_place;
use crate::core::{Core, LibraryData};
use crate::macros::item_groups;
use crate::placement::{placed_grid, PlaceCtx};
use crate::request::Request;
use crate::services::PromptService;
use crate::view::overlays::{all_answered, ChooserRow, PromptDisplayQuestion, RunPromptView};

/// What runs, and what waits to run or to be answered.
#[derive(Default)]
pub(crate) struct RunState {
    now: Option<Run>,
    /// The macro to start again once the stopped run has ended: its
    /// hotkey was pressed while it ran.
    restart: Option<EntityName<kind::Macro>>,
    /// Macro chords the hooks fired, queued by the hook thread
    /// and drained into `queue` each frame.
    fired: Arc<Mutex<Vec<EntityName<kind::Macro>>>>,
    /// Fired macros not yet launched: singles launch at once,
    /// a chord's several wait in the chooser.
    queue: Vec<EntityName<kind::Macro>>,
    /// The chooser's display rows, derived with the queue.
    chooser_rows: Vec<ChooserRow>,
    answers: Answers,
}

/// The run going on.
struct Run {
    job: JobId,
    name: EntityName<kind::Macro>,
    id: Option<EntityId<kind::Macro>>,
}

/// The answers being given to the Prompt a run waits on.
#[derive(Default)]
struct Answers {
    /// The pending prompt the drafts were made for.
    prompt: Option<u64>,
    /// A new prompt replaced the drafts this frame: its first
    /// answer field takes the focus (surfaces.md).
    fresh: bool,
    questions: Vec<PromptDisplayQuestion>,
    drafts: Vec<String>,
    /// The questions whose preset area still opens its cells on the
    /// desktop, in order.
    to_pick: VecDeque<usize>,
    desktop: Option<DesktopPick>,
}

/// The cells pick of a Prompt's question on the desktop, from when it opens
/// until the Prompt goes on (`waiting-actions.md`).
#[derive(Clone, Copy)]
pub(crate) enum DesktopPick {
    /// Under way. The window hides for it when it had the focus: one behind
    /// another stays there.
    Picking { hides: bool },
    /// Every answer is given, and the hidden window comes back before the
    /// run goes on, or it would come up over what the run turns to.
    Returning { since: Instant },
}

/// A run that has ended.
pub(crate) struct Ended {
    pub(crate) job: JobId,
    /// Where its error belongs.
    pub(crate) scope: Path,
    /// `None` when its thread left none.
    pub(crate) result: Option<Result<(), RunError>>,
    /// The macro to start now.
    pub(crate) restart: Option<EntityName<kind::Macro>>,
}

/// What a frame found of the run's Prompt.
pub(crate) enum PromptChange {
    /// A run asks something new.
    Asked,
    /// The same question waits.
    Unchanged,
    /// Nothing is asked.
    Nothing,
}

/// What shows of the runs.
pub(crate) struct RunView<'a> {
    pub(crate) running_macro: Option<String>,
    pub(crate) chooser_rows: Option<&'a [ChooserRow]>,
    pub(crate) prompt: Option<RunPromptView<'a>>,
}

impl RunState {
    pub(crate) fn is_running(&self) -> bool {
        self.now.is_some()
    }

    /// The job of the run going on.
    pub(crate) fn job(&self) -> Option<JobId> {
        self.now.as_ref().map(|run| run.job)
    }

    /// `name` runs now, on `job`.
    pub(crate) fn started(
        &mut self,
        name: EntityName<kind::Macro>,
        id: Option<EntityId<kind::Macro>>,
        job: JobId,
    ) {
        self.now = Some(Run { job, name, id });
    }

    /// Take the run, once it has ended.
    pub(crate) fn take_ended(&mut self, jobs: &Jobs) -> Option<Ended> {
        let run = self.now.take_if(|run| jobs.is_done(run.job))?;
        Some(Ended {
            job: run.job,
            scope: run.id.map(Path::macro_).unwrap_or_else(Path::root),
            result: jobs.drain(run.job),
            restart: self.restart.take(),
        })
    }

    /// Stop the run for good, whatever its hotkey asked for.
    pub(crate) fn stop(&mut self, stop: &StopFlag) {
        self.restart = None;
        stop.raise();
    }

    /// What takes the macros the hooks fire, on their thread.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn fired_sink(&self) -> impl Fn(Vec<EntityName<kind::Macro>>) + Send + Sync {
        let fired = Arc::clone(&self.fired);
        move |macros| fired.lock().extend(macros)
    }

    /// Queue the macros the hooks fired. While a macro runs nothing
    /// queues: its own hotkey does what the setting says, and every
    /// other press is dropped.
    pub(crate) fn take_fired(&mut self, core: &Core) {
        let fired = std::mem::take(&mut *self.fired.lock());
        for name in fired {
            if let Some(run) = &self.now {
                let own = run.name == name;
                self.fired_while_running(core, name, own);
            } else if !self.queue.contains(&name) {
                self.queue.push(name);
            }
        }
    }

    /// A macro's hotkey fired while a macro runs (`global-keys.md`).
    fn fired_while_running(&mut self, core: &Core, name: EntityName<kind::Macro>, own: bool) {
        let runtime = &core.settings.value.runtime;
        let policy = runtime.hotkey_while_running.effective();
        sqyre_ports::diag::note(
            LogType::Hotkeys,
            &format!(
                "hotkeys: {} fired while running own={own} policy={policy:?}",
                name.as_str()
            ),
        );
        if !own {
            return;
        }
        let stop = &core.platform.bridges.stop;
        match policy {
            HotkeyWhileRunning::Ignore => {}
            HotkeyWhileRunning::Stop => stop.raise(),
            HotkeyWhileRunning::Restart => {
                self.restart = Some(name);
                stop.raise();
            }
        }
    }

    /// Take the next queued macro that needs no choice: a direct fire, or
    /// the one macro of its chord.
    pub(crate) fn take_unshared(&mut self, library: &Library) -> Option<EntityName<kind::Macro>> {
        let pending = partition_pending(&self.queue, library.macros());
        let alone = pending.groups.into_iter().filter_map(|group| {
            let [name] = <[_; 1]>::try_from(group.macros).ok()?;
            Some(name)
        });
        let next = pending.direct.into_iter().chain(alone).next()?;
        self.queue.retain(|queued| *queued != next);
        Some(next)
    }

    /// The chooser's display rows from the queue: one group per
    /// chord and trigger, direct fires under no header. Says whether that
    /// opens it.
    pub(crate) fn sync_chooser(&mut self, library: &Library) -> bool {
        let pending = partition_pending(&self.queue, library.macros());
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
        let opens = self.chooser_rows.is_empty() && !rows.is_empty();
        self.chooser_rows = rows;
        opens
    }

    /// Close the chooser: what waited in it does not start.
    pub(crate) fn close_chooser(&mut self) {
        self.queue.clear();
        self.chooser_rows.clear();
    }

    /// A row of the chooser was picked.
    pub(crate) fn edited(&mut self, path: &Path) -> Vec<Request> {
        let row = path.last_index().and_then(|at| self.chooser_rows.get(at));
        let Some(ChooserRow::Macro(name)) = row else {
            return Vec::new();
        };
        let name = EntityName::new(name.as_str());
        // The pick answers the whole chooser: a macro left
        // queued would start by itself when this run ends.
        self.close_chooser();
        vec![Request::Launch(name, Launch::Hotkey)]
    }

    /// Whether the chooser or a run's Prompt has the window.
    pub(crate) fn asks(&self, prompts: &PromptService) -> bool {
        !self.chooser_rows.is_empty() || prompts.pending().is_some()
    }

    /// Keep the answer drafts matched to the prompt a run is
    /// blocked on: a new prompt (its id moves) resets them and
    /// derives its picker options from the library snapshot.
    pub(crate) fn sync_prompt(&mut self, core: &Core) -> PromptChange {
        let Some(pending) = core.platform.prompts.pending() else {
            self.answers = Answers::default();
            return PromptChange::Nothing;
        };
        if self.answers.prompt == Some(pending.id) {
            return PromptChange::Unchanged;
        }
        let mut questions = build_prompt_questions(&pending.questions, core);
        let mut drafts = Vec::new();
        for (shown, asked) in questions.iter_mut().zip(&pending.questions) {
            let answer = preset_answer(shown, &asked.preset(), core);
            show_picked(shown, &answer, &core.library);
            drafts.push(answer);
        }
        let to_pick = questions.iter().zip(&drafts).enumerate();
        let to_pick =
            to_pick.filter(|(_, (shown, answer))| shown.is_on_desktop() && !answer.is_empty());
        let to_pick = to_pick.map(|(index, _)| index).collect();
        self.answers = Answers {
            prompt: Some(pending.id),
            fresh: true,
            questions,
            drafts,
            to_pick,
            desktop: None,
        };
        PromptChange::Asked
    }

    /// The search area the Prompt's answer to `question` names now.
    pub(crate) fn answered_area(&self, question: usize) -> Option<CoordRef<kind::SearchArea>> {
        let answer = self.answers.drafts.get(question)?;
        Some(CoordRef::parse(answer))
    }

    /// The answer at `path` changed: show the items it names now.
    pub(crate) fn answered(&mut self, data: &LibraryData, path: &Path) {
        let Some(at) = path.last_index() else {
            return;
        };
        let question = self.answers.questions.get_mut(at);
        if let Some((question, answer)) = question.zip(self.answers.drafts.get(at)) {
            show_picked(question, answer, data);
        }
    }

    /// Answer the Prompt's `question` with a picked `wire`.
    pub(crate) fn set_answer(&mut self, question: usize, wire: &str) {
        if let Some(answer) = self.answers.drafts.get_mut(question) {
            *answer = wire.to_string();
        }
    }

    /// Take the next question to open on the desktop.
    pub(crate) fn next_to_pick(&mut self) -> Option<usize> {
        self.answers.to_pick.pop_front()
    }

    /// Whether `question` has its cells picked on the desktop.
    pub(crate) fn is_on_desktop(&self, question: usize) -> bool {
        let question = self.answers.questions.get(question);
        question.is_some_and(PromptDisplayQuestion::is_on_desktop)
    }

    /// Such a pick is open. The first of several tells whether the window,
    /// `focused` or not, hides for them.
    pub(crate) fn picks_on_desktop(&mut self, focused: bool) {
        let first = DesktopPick::Picking { hides: focused };
        self.answers.desktop.get_or_insert(first);
    }

    pub(crate) fn desktop_pick(&self) -> Option<DesktopPick> {
        self.answers.desktop
    }

    pub(crate) fn set_desktop_pick(&mut self, pick: Option<DesktopPick>) {
        self.answers.desktop = pick;
    }

    /// Whether the window hides for a pick on the desktop.
    pub(crate) fn hides_window(&self) -> bool {
        matches!(
            self.answers.desktop,
            Some(DesktopPick::Picking { hides: true })
        )
    }

    /// Whether every question of the Prompt has its answer.
    pub(crate) fn is_answered(&self) -> bool {
        all_answered(&self.answers.drafts)
    }

    /// Answer the pending prompt with the surface's drafts
    /// (its Confirm): the waiting run writes each answer.
    pub(crate) fn confirm_prompt(&self, prompts: &PromptService) {
        if let Some(pending) = prompts.pending() {
            prompts.answer(pending.id, self.answers.drafts.clone());
        }
    }

    /// What shows. This frame's paint takes a fresh Prompt's focus.
    pub(crate) fn view(&mut self, prompts: &PromptService) -> RunView<'_> {
        let fresh = std::mem::take(&mut self.answers.fresh);
        let running = self.now.as_ref();
        let rows = self.chooser_rows.as_slice();
        RunView {
            running_macro: running.map(|run| run.name.as_str().to_string()),
            chooser_rows: (!rows.is_empty()).then_some(rows),
            prompt: prompts.pending().map(|pending| RunPromptView {
                message: pending.message,
                questions: &self.answers.questions,
                answers: &mut self.answers.drafts,
                fresh,
            }),
        }
    }
}

/// Show the items that `answer` names, for a question that asks for items.
fn show_picked(question: &mut PromptDisplayQuestion, answer: &str, data: &LibraryData) {
    if question.kind == PromptQuestionKind::Item {
        question.picked = item_groups(ItemRef::parse_lines(answer), data);
    }
}

/// What each of a run Prompt's questions shows, its options from the
/// library as it is now.
fn build_prompt_questions(questions: &[PromptQuestion], core: &Core) -> Vec<PromptDisplayQuestion> {
    questions
        .iter()
        .map(|question| PromptDisplayQuestion {
            label: question.label.clone(),
            variable: question.variable_name.as_str().to_string(),
            kind: kind_here(question.kind),
            options: prompt_options(question.kind, core),
            picked: Arc::default(),
        })
        .collect()
}

/// How a question of `kind` is asked here: where nothing can be picked over
/// other apps, an area's cells are picked in the window.
fn kind_here(kind: PromptQuestionKind) -> PromptQuestionKind {
    match kind {
        PromptQuestionKind::SearchAreaOnDesktop if !sqyre_ui::PICKS_OVER_OTHER_APPS => {
            PromptQuestionKind::SearchArea
        }
        PromptQuestionKind::SearchAreaOnDesktop
        | PromptQuestionKind::Text
        | PromptQuestionKind::Point
        | PromptQuestionKind::SearchArea
        | PromptQuestionKind::Item
        | PromptQuestionKind::Atlas => kind,
    }
}

/// The answer `question` starts with, from its `preset`: what it names of
/// the options, and nothing of what is not there. A search area picked in
/// the window has its cells open.
fn preset_answer(question: &PromptDisplayQuestion, preset: &str, core: &Core) -> String {
    let offered = |wire: &str| {
        let key = NameKey::of(wire);
        let mut options = question.options.iter().map(|option| &option.wire);
        options.find(|option| NameKey::of(option) == key).cloned()
    };
    match question.kind {
        PromptQuestionKind::Text => preset.to_string(),
        PromptQuestionKind::Point | PromptQuestionKind::Atlas => {
            offered(preset).unwrap_or_default()
        }
        PromptQuestionKind::SearchArea | PromptQuestionKind::SearchAreaOnDesktop => {
            let CoordRef::<kind::SearchArea>::Entity(mut target) = CoordRef::parse(preset) else {
                return String::new();
            };
            if offered(&target.area.write()).is_none() {
                return String::new();
            }
            if question.kind == PromptQuestionKind::SearchArea && target.cells.is_none() {
                let library = core.library.handle.library();
                let grid = placed_grid(library, &target.area, &PlaceCtx::now(core));
                // One cell is the whole area: there is none to choose.
                let cells = grid.map(|grid| grid.every_cell());
                target.cells = cells.filter(|cells| cells.len() > 1);
            }
            CoordRef::<kind::SearchArea>::Entity(target).to_wire()
        }
        PromptQuestionKind::Item => {
            let items = ItemRef::parse_lines(preset).into_iter();
            let offered = items.filter_map(|item| offered(&item.to_wire()));
            let items: Vec<ItemRef> = offered.map(|wire| ItemRef::parse(&wire)).collect();
            ItemRef::write_lines(&items)
        }
    }
}

/// The answers a question of `kind` offers, each a `Program~Name`.
fn prompt_options(kind: PromptQuestionKind, core: &Core) -> Vec<RefOption> {
    let library = core.library.handle.library();
    match kind {
        PromptQuestionKind::Text => Vec::new(),
        PromptQuestionKind::Point => recorded_refs(library, |at| &at.points)
            .into_iter()
            .map(|wire| named_place(ProgramEntityKind::Point, wire, None))
            .collect(),
        PromptQuestionKind::SearchArea | PromptQuestionKind::SearchAreaOnDesktop => {
            recorded_refs(library, |at| &at.search_areas)
                .into_iter()
                .map(|wire| named_place(ProgramEntityKind::SearchArea, wire, None))
                .collect()
        }
        PromptQuestionKind::Item => core
            .cx
            .ref_options(EntityKind::Of(ProgramEntityKind::Item))
            .to_vec(),
        PromptQuestionKind::Atlas => {
            let programs = library.programs().iter();
            programs
                .flat_map(|(program, held)| {
                    held.atlases.iter().map(move |(name, _)| {
                        RefOption::new(format!("{program} · {name}"), program_ref(program, name))
                    })
                })
                .collect()
        }
    }
}

/// Every point, or every search area, by program: resolution by resolution,
/// each spelling once.
fn recorded_refs<K: Kind, T>(
    library: &Library,
    list: impl Fn(&Coordinates) -> &Entities<K, T>,
) -> Vec<String> {
    let mut refs = Vec::new();
    for (program_name, program) in library.programs().iter() {
        let mut seen: Vec<&str> = Vec::new();
        for coordinates in program.coordinates.values() {
            for (name, _) in list(coordinates).iter() {
                if !seen.contains(&name.as_str()) {
                    seen.push(name.as_str());
                    refs.push(program_ref(program_name, name));
                }
            }
        }
    }
    refs
}
