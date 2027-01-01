//! One run: the Run Macro stack, each action in turn, and the delays after
//! them (`docs/examples/runtime/playback-input.md`).

use crate::coords::Coords;
use crate::error::Failure;
use crate::{ActionError, RunError, RunKit};
use sqyre_domain::{
    kind, monitor_size_vars, validate_continue_key, Action, ActionKind, CoordEntity, CoordRef,
    DelayClass, EntityId, EntityName, FollowPath, ItemRef, LoopJumpMode, Macro, MacroMeta,
    PromptQuestion, ScalarValue, VariableStore, WaitMode,
};
use sqyre_ports::{
    ChordWait, Highlight, LiveVariable, LogEntry, Motion, PromptOutcome, WaitOutcome, WindowInfo,
};
use sqyre_validate::RunnableMacro;
use std::any::Any;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use std::time::Duration;

/// Where a run goes after an action. Break, Continue and a stop are flow,
/// not errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    Next,
    Break,
    Continue,
    Stopped,
}

pub(crate) type Step = Result<Flow, Failure>;

/// How a wait's polling ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Polled {
    Done,
    TimedOut,
    Stopped,
}

/// The macro running now: its name, settings and variables.
pub(crate) struct Frame<'m> {
    pub(crate) name: EntityName<kind::Macro>,
    pub(crate) meta: &'m MacroMeta,
    pub(crate) root: EntityId<kind::Action>,
    pub(crate) vars: VariableStore,
}

/// A run's own state: nothing of it is written into a macro.
pub(crate) struct Runner<'k> {
    pub(crate) kit: &'k RunKit,
    pub(crate) coords: Coords<'k>,
    /// The macros running, outermost first.
    stack: Vec<EntityName<kind::Macro>>,
    /// The window that was active before the last Focus Window.
    pub(crate) previous_window: Option<WindowInfo>,
    /// Input may have changed the screen since the last capture.
    pub(crate) screen_changed: bool,
    pub(crate) memo: crate::detect::FrameMemo,
    published: Option<u64>,
}

/// What a panic said.
fn panic_message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".into())
}

/// Run `macro_`, called `name`, to its end or its stop. A stop ends the run
/// without an error; held keys and buttons are let go however it ends, a
/// panic included.
pub fn run(
    name: &EntityName<kind::Macro>,
    macro_: &RunnableMacro,
    kit: &RunKit,
) -> Result<(), RunError> {
    let mut runner = Runner {
        kit,
        coords: Coords::new(kit.catalog.programs(), &*kit.services.monitors),
        stack: vec![name.clone()],
        previous_window: None,
        screen_changed: true,
        memo: Default::default(),
        published: None,
    };
    let s = &kit.services;
    let cursor = kit.options.restore_cursor.then(|| s.input.cursor());
    let result = catch_unwind(AssertUnwindSafe(|| {
        runner.check_paths(name, &macro_.root, &mut vec![name.clone()])?;
        runner.macro_body(name, macro_)
    }))
    .unwrap_or_else(|panic| {
        Err(RunError::Panicked {
            name: name.clone(),
            message: panic_message(&*panic),
        })
    });
    s.highlights.emit(Highlight::ClearAll);
    if kit.options.release_held_inputs {
        if let Err(e) = s.held.release_all() {
            s.log.log(
                macro_.root.id,
                LogEntry::Text(format!("Could not let go of held inputs: {e}")),
            );
        }
    }
    // After the release, so that a held button drags nothing back.
    if let Some((x, y)) = cursor.flatten() {
        if let Err(e) = s.input.move_to(x, y, Motion::Jump) {
            s.log.log(
                macro_.root.id,
                LogEntry::Text(format!("Could not put the cursor back: {e}")),
            );
        }
    }
    result.map(|_| ())
}

impl<'k> Runner<'k> {
    pub(crate) fn stopped(&self) -> bool {
        self.kit.services.stop.is_stopped()
    }

    pub(crate) fn log(&self, action: EntityId<kind::Action>, text: impl Into<String>) {
        self.kit
            .services
            .log
            .log(action, LogEntry::Text(text.into()));
    }

    /// Sleep `ms` milliseconds; `true` when the run was stopped first.
    pub(crate) fn sleep_ms(&self, ms: u64) -> bool {
        if ms == 0 {
            return self.stopped();
        }
        let s = &self.kit.services;
        s.clock.sleep(Duration::from_millis(ms), &s.stop)
    }

    /// Look again every `interval` until `done`, the time limit or a stop,
    /// which `done` answers with `None`.
    pub(crate) fn poll(
        &mut self,
        limit: Option<Duration>,
        interval: Duration,
        mut done: impl FnMut(&mut Self) -> Option<bool>,
    ) -> Polled {
        let clock = Arc::clone(&self.kit.services.clock);
        let deadline = limit.map(|l| clock.now() + l);
        loop {
            let pause = match deadline {
                Some(d) => interval.min(d.saturating_duration_since(clock.now())),
                None => interval,
            };
            if clock.sleep(pause, &self.kit.services.stop) {
                return Polled::Stopped;
            }
            if deadline.is_some_and(|d| clock.now() >= d) {
                return Polled::TimedOut;
            }
            match done(self) {
                None => return Polled::Stopped,
                Some(true) => return Polled::Done,
                Some(false) => {}
            }
        }
    }

    pub(crate) fn progress(&self, frame: &Frame<'_>, action: EntityId<kind::Action>, fill: f64) {
        self.kit.services.highlights.emit(Highlight::Progress {
            macro_: frame.name.clone(),
            action,
            fill,
        });
    }

    /// Every mouse path `action` and what it holds may follow has its steps,
    /// in the macros it runs too, so that a run does not stop halfway for a
    /// file. A disabled action is left out; a path that a variable names is
    /// known only when it is reached.
    fn check_paths(
        &self,
        name: &EntityName<kind::Macro>,
        action: &Action,
        seen: &mut Vec<EntityName<kind::Macro>>,
    ) -> Result<(), RunError> {
        if action.flags.disabled {
            return Ok(());
        }
        if let ActionKind::FollowPath(FollowPath {
            path: CoordRef::Entity(path),
            ..
        }) = &action.kind
        {
            self.coords.steps(path).map_err(|e| RunError::Action {
                macro_: name.clone(),
                action: action.id,
                kind: action.action_type(),
                source: Box::new(e.into()),
            })?;
        }
        if let ActionKind::RunMacro(run) = &action.kind {
            // One that can't be looked up fails where it is run.
            if let (false, Ok(named)) = (
                seen.contains(&run.macro_name),
                self.kit.macros.get(run.macro_name.key()),
            ) {
                seen.push(named.name.clone());
                self.check_paths(&named.name, &named.macro_.root, seen)?;
            }
        }
        let inner = action.kind.children().iter();
        for child in inner.chain(action.kind.else_actions().unwrap_or_default()) {
            self.check_paths(name, child, seen)?;
        }
        Ok(())
    }

    fn macro_body(
        &mut self,
        name: &EntityName<kind::Macro>,
        macro_: &Macro,
    ) -> Result<Flow, RunError> {
        if !matches!(macro_.root.kind, ActionKind::Loop(_)) {
            return Err(RunError::NoRoot { name: name.clone() });
        }
        let mut frame = Frame {
            name: name.clone(),
            meta: &macro_.meta,
            root: macro_.root.id,
            vars: macro_.initial_variables(),
        };
        self.monitor_vars(&mut frame.vars);
        self.publish(&frame);
        self.action(&macro_.root, &mut frame)
    }

    /// `monitor1Width`, `monitor1Height`, … for each live monitor.
    fn monitor_vars(&self, vars: &mut VariableStore) {
        let monitors = self.kit.services.monitors.monitors();
        let mut sizes: Vec<(i32, i32)> = monitors.iter().map(|m| (m.rect.w, m.rect.h)).collect();
        if sizes.is_empty() {
            sizes.push((0, 0));
        }
        for (i, (w, h)) in sizes.into_iter().enumerate() {
            let [width, height] = monitor_size_vars(i + 1);
            vars.set(width, ScalarValue::Int(w.into()));
            vars.set(height, ScalarValue::Int(h.into()));
        }
    }

    /// Show the variables when they changed.
    fn publish(&mut self, frame: &Frame<'_>) {
        let revision = frame.vars.revision();
        if self.published == Some(revision) {
            return;
        }
        self.published = Some(revision);
        let live: Vec<LiveVariable> = frame
            .vars
            .iter()
            .map(|(name, value)| (name.clone(), value.as_display()))
            .collect();
        self.kit.services.live_vars.publish(&live);
    }

    /// Run one action, then its delays.
    pub(crate) fn action(
        &mut self,
        action: &Action,
        frame: &mut Frame<'_>,
    ) -> Result<Flow, RunError> {
        if self.stopped() {
            return Ok(Flow::Stopped);
        }
        let root = action.id == frame.root;
        if action.flags.disabled && !root {
            self.log(action.id, "Disabled — skipped");
            return Ok(Flow::Next);
        }
        if !root {
            self.kit.services.highlights.emit(Highlight::Running {
                macro_: frame.name.clone(),
                action: action.id,
            });
        }
        self.log(
            action.id,
            format!(
                "{}: {}",
                action.action_type().label(),
                action.display_name()
            ),
        );
        let flow = self
            .dispatch(action, frame)
            .map_err(|failure| match failure {
                Failure::Run(e) => e,
                Failure::Action(source) => RunError::Action {
                    macro_: frame.name.clone(),
                    action: action.id,
                    kind: action.action_type(),
                    source,
                },
            })?;
        if flow == Flow::Stopped {
            return Ok(flow);
        }
        self.publish(frame);
        // The root is the macro itself, not one of its actions: no delay.
        if !root && self.delay(action, frame.meta) {
            return Ok(Flow::Stopped);
        }
        Ok(flow)
    }

    /// The macro's global delay, then its mouse or keyboard delay as the
    /// action's kind says; `true` when stopped.
    fn delay(&self, action: &Action, meta: &MacroMeta) -> bool {
        let ms = |v: i32| u64::try_from(v).unwrap_or(0);
        if self.sleep_ms(ms(meta.global_delay)) {
            return true;
        }
        match action.kind.delay_class() {
            DelayClass::Mouse => self.sleep_ms(ms(meta.mouse_delay)),
            DelayClass::Keyboard => self.sleep_ms(ms(meta.keyboard_delay)),
            DelayClass::None => false,
        }
    }

    /// Run `children` in order; a Break, Continue or stop ends the list.
    pub(crate) fn children(&mut self, children: &[Action], frame: &mut Frame<'_>) -> Step {
        for child in children {
            match self.action(child, frame).map_err(Failure::Run)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    /// One pass of a loop's children: Continue ends the pass, Break the
    /// loop. `None` when the loop should go on, else how it ends.
    pub(crate) fn pass(
        &mut self,
        children: &[Action],
        frame: &mut Frame<'_>,
    ) -> Result<Option<Flow>, Failure> {
        Ok(match self.children(children, frame)? {
            Flow::Next | Flow::Continue => None,
            Flow::Break => Some(Flow::Next),
            Flow::Stopped => Some(Flow::Stopped),
        })
    }

    fn dispatch(&mut self, action: &Action, frame: &mut Frame<'_>) -> Step {
        let id = action.id;
        match &action.kind {
            ActionKind::Loop(l) => {
                let passes = match &l.count {
                    Some(count) => count.evaluate(&frame.vars)?,
                    None => self.kit.options.loop_limit.get(),
                };
                for i in 0..passes {
                    if self.stopped() {
                        return Ok(Flow::Stopped);
                    }
                    if let Some(condition) = &l.condition {
                        if !crate::text::holds(condition, &frame.vars)? {
                            self.log(id, format!("Loop: the condition is false after {i} passes"));
                            break;
                        }
                    }
                    if id != frame.root {
                        self.progress(frame, id, f64::from(i) / f64::from(passes));
                    }
                    if let Some(end) = self.pass(&l.subactions, frame)? {
                        return Ok(end);
                    }
                }
                Ok(Flow::Next)
            }
            ActionKind::Conditional(c) => {
                if crate::text::holds(&c.condition, &frame.vars)? {
                    self.children(&c.subactions, frame)
                } else if action.else_folder_visible() {
                    self.children(&c.else_actions, frame)
                } else {
                    Ok(Flow::Next)
                }
            }
            ActionKind::LoopJump(j) => Ok(match j.mode {
                LoopJumpMode::Break => Flow::Break,
                LoopJumpMode::Continue => Flow::Continue,
            }),
            ActionKind::Wait(w) => self.wait(id, w, frame),
            ActionKind::Prompt(p) => self.prompt(id, p, frame),
            ActionKind::SetVariable(set) => {
                for a in &set.assignments {
                    let value = sqyre_domain::resolve_set_variable_value(&a.value, &frame.vars)?;
                    self.log(
                        id,
                        format!("Set {} = {}", a.variable_name, value.as_display()),
                    );
                    frame.vars.set(a.variable_name.clone(), value);
                }
                Ok(Flow::Next)
            }
            ActionKind::SaveVariable(save) => {
                self.save_variable(id, save, frame)?;
                Ok(Flow::Next)
            }
            ActionKind::RunMacro(rm) => {
                let flow = self.sub_macro(&rm.macro_name).map_err(Failure::Run)?;
                Ok(if flow == Flow::Stopped {
                    flow
                } else {
                    Flow::Next
                })
            }
            ActionKind::Move(m) => self.move_to(id, m, frame),
            ActionKind::FollowPath(f) => self.follow_path(id, f, frame),
            ActionKind::Press(p) => self.press(id, *p, frame),
            ActionKind::Scroll(s) => self.scroll(s.direction),
            ActionKind::Type(t) => self.type_text(id, t, frame),
            ActionKind::FocusWindow(f) => self.focus_window(id, f),
            ActionKind::ImageSearch(search) => self.image_search(action, search, frame),
            ActionKind::Ocr(ocr) => self.ocr(action, ocr, frame),
            ActionKind::FindPixel(find) => self.find_pixel(action, find, frame),
            ActionKind::ForEachRow(rows) => self.for_each_row(id, rows, frame),
            ActionKind::ForEachCell(cells) => self.for_each_cell(id, cells, frame),
            ActionKind::NavigateSelect(nav) => self.navigate_select(id, nav, frame),
            ActionKind::NavigateKey(_) => Err(ActionError::NavigateKeyOutside.into()),
        }
    }

    fn wait(
        &mut self,
        id: EntityId<kind::Action>,
        w: &sqyre_domain::Wait,
        frame: &Frame<'_>,
    ) -> Step {
        match w.mode {
            WaitMode::Timed => {
                let ms = crate::text::int(&w.time.0, &frame.vars)?;
                let stopped = self.sleep_ms(u64::try_from(ms).unwrap_or(0));
                Ok(if stopped { Flow::Stopped } else { Flow::Next })
            }
            WaitMode::ContinueKey => {
                validate_continue_key(&w.continue_key)?;
                let message = crate::text::expand(&w.message, &frame.vars)
                    .unwrap_or_else(|_| w.message.clone());
                let keys = sqyre_domain::join_keys(&w.continue_key, " + ");
                if message.is_empty() {
                    self.log(id, format!("Waiting for {keys}"));
                } else {
                    self.log(id, format!("Waiting for {keys}: {message}"));
                }
                let s = &self.kit.services;
                let chord = [ChordWait {
                    keys: w.continue_key.clone(),
                    hold_repeat: false,
                }];
                match s.waiter.wait_for_chord(&chord, &s.stop)? {
                    WaitOutcome::Done(_) if !self.stopped() => Ok(Flow::Next),
                    _ => Ok(Flow::Stopped),
                }
            }
        }
    }

    fn prompt(
        &mut self,
        id: EntityId<kind::Action>,
        p: &sqyre_domain::Prompt,
        frame: &mut Frame<'_>,
    ) -> Step {
        if p.questions.is_empty() {
            return Err(ActionError::NoQuestions.into());
        }
        let message =
            crate::text::expand(&p.message, &frame.vars).unwrap_or_else(|_| p.message.clone());
        let s = &self.kit.services;
        // Asking brings Sqyre to the front. Where the desktop does not
        // tell what was there, there is nothing to return to.
        let before = s.windows.active().ok().flatten();
        let vars = &frame.vars;
        let questions: Vec<_> = p.questions.iter().map(|q| preset_now(q, vars)).collect();
        let answers = match s.prompt.ask(&message, &questions, &s.stop)? {
            PromptOutcome::Answered(answers) => answers,
            PromptOutcome::Cancelled => {
                self.log(id, "Prompt cancelled: the run stops");
                return Ok(Flow::Stopped);
            }
            PromptOutcome::Stopped => return Ok(Flow::Stopped),
        };
        if answers.len() != p.questions.len() {
            return Err(ActionError::PromptAnswers {
                asked: p.questions.len(),
                got: answers.len(),
            }
            .into());
        }
        for (q, answer) in p.questions.iter().zip(answers) {
            if q.variable_name.is_empty() {
                continue;
            }
            // An answer is typed text: its name is logged, never its value.
            self.log(id, format!("Prompt set {}", q.variable_name));
            frame
                .vars
                .set(q.variable_name.clone(), ScalarValue::String(answer));
        }
        if before.is_some_and(|window| self.return_to(id, &window)) {
            return Ok(Flow::Stopped);
        }
        Ok(Flow::Next)
    }

    /// Run the macro `name` from its own variables, its root loop as a
    /// direct run would.
    fn sub_macro(&mut self, name: &EntityName<kind::Macro>) -> Result<Flow, RunError> {
        if self.stack.iter().any(|n| n == name) {
            let mut stack = self.stack.clone();
            stack.push(name.clone());
            return Err(RunError::Cycle { stack });
        }
        let max = self.kit.options.run_macro_depth;
        if self.stack.len() >= max.get() as usize {
            return Err(RunError::DepthExceeded { max });
        }
        let named = self
            .kit
            .macros
            .get(name.key())
            .map_err(|e| RunError::lookup(name.clone(), e))?;
        self.stack.push(named.name.clone());
        let flow = self.macro_body(&named.name, &named.macro_);
        self.stack.pop();
        flow
    }
}

/// What the preset `r` names now; unset when it names nothing.
fn coord_now<K: CoordEntity>(r: &CoordRef<K>, vars: &VariableStore) -> CoordRef<K> {
    Coords::target(r, vars, "preset").map_or(CoordRef::Unset, CoordRef::Entity)
}

/// `question` with the variables of its preset read now. One that cannot be
/// read leaves the answer to the user.
fn preset_now(question: &PromptQuestion, vars: &VariableStore) -> PromptQuestion {
    PromptQuestion {
        preset_text: crate::text::expand(&question.preset_text, vars).unwrap_or_default(),
        preset_point: coord_now(&question.preset_point, vars),
        preset_search_area: coord_now(&question.preset_search_area, vars),
        preset_items: crate::text::item_targets(&question.preset_items, vars)
            .into_iter()
            .map(ItemRef::Item)
            .collect(),
        ..question.clone()
    }
}

#[cfg(test)]
mod tests;
