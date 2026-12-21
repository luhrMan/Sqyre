//! When the next frame should run: the one repaint vocabulary
//! widgets and jobs ask through, instead of per-call-site
//! `request_repaint` calls (S39).

use std::time::Duration;

/// A repaint request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repaint {
    /// Repaint on the next frame, however idle the window is.
    /// (`request_repaint_after(0)`: a bare `request_repaint` can be
    /// dropped on an idle window and freeze an animation or lose a
    /// job-completion wake.)
    Tick,
    /// Repaint after the delay (an animation's pace).
    At(Duration),
}

impl Repaint {
    /// Ask `ctx` for the repaint.
    pub(crate) fn apply(self, ctx: &egui::Context) {
        match self {
            Self::Tick => ctx.request_repaint_after(Duration::ZERO),
            Self::At(delay) => ctx.request_repaint_after(delay),
        }
    }
}
