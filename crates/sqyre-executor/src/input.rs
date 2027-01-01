//! The actions that send input or focus a window
//! (`docs/examples/runtime/playback-input.md`, `window-focus.md`).

use crate::coords::Coords;
use crate::run::{Flow, Frame, Polled, Runner, Step};
use crate::ActionError;
use sqyre_domain::{
    kind, EntityId, FocusWindow, FollowPath, Move, Press, PressInput, PressState, ScrollDirection,
    Type,
};
use sqyre_ports::{focus, Motion, Stroke, WindowBinding, WindowInfo};
use std::sync::Arc;
use std::time::Duration;

/// How often a run looks whether a window it activated is in front.
const FRONT_LOOK: Duration = Duration::from_millis(20);
/// How often it looks whether that window can still get there.
const FRONT_CHECK: Duration = Duration::from_secs(1);

impl Runner<'_> {
    pub(crate) fn move_to(
        &mut self,
        id: EntityId<kind::Action>,
        m: &Move,
        frame: &Frame<'_>,
    ) -> Step {
        let (x, y) = self.coords.point(&m.point, &frame.vars)?;
        let motion = if m.smooth {
            Motion::Smooth {
                low: m.smooth_low,
                high: m.smooth_high,
                step_delay_ms: u32::try_from(m.smooth_delay_ms.0).unwrap_or(0),
            }
        } else {
            Motion::Jump
        };
        self.log(id, format!("Move to ({x}, {y})"));
        self.kit.services.input.move_to(x, y, motion)?;
        self.screen_changed = true;
        Ok(Flow::Next)
    }

    /// Each step is sent at its time since the path began, so that a late one
    /// does not delay those after it.
    pub(crate) fn follow_path(
        &mut self,
        id: EntityId<kind::Action>,
        f: &FollowPath,
        frame: &Frame<'_>,
    ) -> Step {
        let steps = self
            .coords
            .steps(&Coords::target(&f.path, &frame.vars, "mouse path")?)?;
        let services = &self.kit.services;
        let (mut x, mut y) = if f.start.is_unset() {
            services.input.cursor().ok_or(ActionError::NoCursor)?
        } else {
            self.coords.point(&f.start, &frame.vars)?
        };
        self.log(id, format!("Follow {} steps from ({x}, {y})", steps.len()));
        self.screen_changed = true;
        if !f.start.is_unset() {
            services.input.move_to(x, y, Motion::Jump)?;
        }
        let began = services.clock.now();
        let mut at = Duration::ZERO;
        for step in steps.iter() {
            at += Duration::from_millis(step.ms.into());
            let left = (began + at).saturating_duration_since(services.clock.now());
            if services.clock.sleep(left, &services.stop) {
                return Ok(Flow::Stopped);
            }
            x = x.saturating_add(step.dx);
            y = y.saturating_add(step.dy);
            services.input.move_to(x, y, Motion::Jump)?;
        }
        Ok(Flow::Next)
    }

    /// A key's or button's down, up, or both. A mouse tap waits the macro's
    /// mouse delay between its down and its up.
    pub(crate) fn press(
        &mut self,
        id: EntityId<kind::Action>,
        p: Press,
        frame: &Frame<'_>,
    ) -> Step {
        let input = &self.kit.services.input;
        let strokes: &[Stroke] = match p.state {
            PressState::Down => &[Stroke::Down],
            PressState::Up => &[Stroke::Up],
            PressState::Tap => &[Stroke::Down, Stroke::Up],
        };
        self.screen_changed = true;
        match p.input {
            PressInput::Key(key) => {
                self.log(id, format!("{} {}", p.state.label(), key.as_str()));
                for stroke in strokes {
                    input.key(key, *stroke)?;
                }
            }
            PressInput::Button(button) => {
                self.log(id, format!("{} {} button", p.state.label(), button.label()));
                for (i, stroke) in strokes.iter().enumerate() {
                    let stopped =
                        i > 0 && self.sleep_ms(u64::try_from(frame.meta.mouse_delay).unwrap_or(0));
                    if *stroke == Stroke::Down {
                        if let Some((x, y)) = input.cursor() {
                            self.kit.services.click_fx.click_at(x, y);
                        }
                    }
                    input.button(button, *stroke)?;
                    // Only now: a tap lets go of the button it pressed.
                    if stopped {
                        return Ok(Flow::Stopped);
                    }
                }
            }
        }
        Ok(Flow::Next)
    }

    pub(crate) fn scroll(&mut self, direction: ScrollDirection) -> Step {
        // One call per Scroll action; the backend turns its three notches.
        self.kit.services.input.scroll(direction)?;
        self.screen_changed = true;
        Ok(Flow::Next)
    }

    /// Type the text, its `{variables}` filled in, waiting the action's
    /// delay between characters. The text itself is never logged.
    pub(crate) fn type_text(
        &mut self,
        id: EntityId<kind::Action>,
        t: &Type,
        frame: &Frame<'_>,
    ) -> Step {
        let text = crate::text::expand(&t.text, &frame.vars)?;
        let delay = u64::try_from(t.delay_ms.0).unwrap_or(0);
        self.log(id, format!("Type {} characters", text.chars().count()));
        self.screen_changed = true;
        for (i, ch) in text.chars().enumerate() {
            if i > 0 && self.sleep_ms(delay) {
                return Ok(Flow::Stopped);
            }
            self.kit.services.input.type_char(ch)?;
        }
        Ok(Flow::Next)
    }

    /// Focus the bound window, or with `previous` the window that was
    /// active before the last Focus Window of this run, and wait for it to
    /// be in front.
    pub(crate) fn focus_window(&mut self, id: EntityId<kind::Action>, f: &FocusWindow) -> Step {
        self.screen_changed = true;
        let windows = Arc::clone(&self.kit.services.windows);
        let polled = if f.previous {
            let window = self
                .previous_window
                .take()
                .ok_or(ActionError::NoPreviousWindow)?;
            self.log(id, format!("Focus the previous window {}", window.label()));
            windows.activate(&window)?;
            self.wait_in_front(id, &window, |now| *now == window)
        } else {
            let binding = WindowBinding::from(f);
            let before = windows.active()?;
            let window = focus(&*windows, &binding)?;
            self.log(id, format!("Focused {}", window.label()));
            if before.as_ref().is_some_and(|b| *b != window) {
                self.previous_window = before;
            }
            self.wait_in_front(id, &window, |now| binding.matches(now))
        };
        Ok(match polled {
            Polled::Stopped => Flow::Stopped,
            Polled::Done | Polled::TimedOut => Flow::Next,
        })
    }

    /// Wait for `window`, just activated, to be the one in front, as `is_it`
    /// tells: the desktop answers a request to activate one later. The wait
    /// has no time limit, but one that cannot end is given up and logged: a
    /// window no longer open, or a desktop that does not tell.
    fn wait_in_front(
        &mut self,
        id: EntityId<kind::Action>,
        window: &WindowInfo,
        is_it: impl Fn(&WindowInfo) -> bool,
    ) -> Polled {
        let windows = Arc::clone(&self.kit.services.windows);
        let in_front = || matches!(windows.active(), Ok(Some(now)) if is_it(&now));
        if in_front() {
            return Polled::Done;
        }
        let mut told = false;
        loop {
            let polled = self.poll(Some(FRONT_CHECK), FRONT_LOOK, |_| Some(in_front()));
            if polled != Polled::TimedOut {
                return polled;
            }
            let open = windows.list().is_ok_and(|all| all.iter().any(&is_it));
            if !open || windows.active().is_err() {
                self.log(id, format!("{} did not come to the front", window.label()));
                return polled;
            }
            if !told {
                self.log(id, format!("Waiting for {} in front", window.label()));
                told = true;
            }
        }
    }

    /// Bring back `window`, in front before a Prompt was, and wait for it
    /// to be there. One that does not come is logged, and the run goes on.
    /// Returns whether the run was stopped.
    pub(crate) fn return_to(&mut self, id: EntityId<kind::Action>, window: &WindowInfo) -> bool {
        self.screen_changed = true;
        let windows = Arc::clone(&self.kit.services.windows);
        if matches!(windows.active(), Ok(Some(now)) if now == *window) {
            return self.stopped();
        }
        let label = window.label();
        if let Err(error) = windows.activate(window) {
            self.log(id, format!("Could not return to {label}: {error}"));
            return self.stopped();
        }
        match self.wait_in_front(id, window, |now| now == window) {
            Polled::Done => self.log(id, format!("Returned to {label}")),
            Polled::TimedOut => {}
            Polled::Stopped => return true,
        }
        self.stopped()
    }
}

#[cfg(test)]
mod tests;
