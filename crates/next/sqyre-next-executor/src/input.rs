//! The actions that send input or focus a window
//! (`docs/examples/runtime/playback-input.md`, `window-focus.md`).

use crate::run::{Flow, Frame, Runner, Step};
use crate::ActionError;
use sqyre_next_domain::{
    kind, EntityId, FocusWindow, Move, Press, PressInput, PressState, ScrollDirection, Type,
};
use sqyre_next_ports::{focus, Motion, Stroke, WindowBinding};

/// The notches one Scroll action turns the wheel.
pub(crate) const SCROLL_NOTCHES: usize = 3;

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
                    if i > 0 && self.sleep_ms(u64::try_from(frame.meta.mouse_delay).unwrap_or(0)) {
                        // Stopped between the down and the up: the run's end
                        // lets the button go.
                        return Ok(Flow::Stopped);
                    }
                    if *stroke == Stroke::Down {
                        if let Some((x, y)) = input.cursor() {
                            self.kit.services.click_fx.click_at(x, y);
                        }
                    }
                    input.button(button, *stroke)?;
                }
            }
        }
        Ok(Flow::Next)
    }

    pub(crate) fn scroll(&mut self, direction: ScrollDirection) -> Step {
        for _ in 0..SCROLL_NOTCHES {
            self.kit.services.input.scroll(direction)?;
        }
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
    /// active before the last Focus Window of this run.
    pub(crate) fn focus_window(&mut self, id: EntityId<kind::Action>, f: &FocusWindow) -> Step {
        let windows = &*self.kit.services.windows;
        if f.previous {
            let window = self
                .previous_window
                .take()
                .ok_or(ActionError::NoPreviousWindow)?;
            self.log(id, format!("Focus the previous window {}", window.label()));
            windows.activate(&window)?;
        } else {
            let binding = WindowBinding::from(f);
            let before = windows.active()?;
            let window = focus(windows, &binding)?;
            self.log(id, format!("Focused {}", window.label()));
            if before.as_ref().is_some_and(|b| *b != window) {
                self.previous_window = before;
            }
        }
        self.screen_changed = true;
        Ok(Flow::Next)
    }
}

#[cfg(test)]
mod tests;
