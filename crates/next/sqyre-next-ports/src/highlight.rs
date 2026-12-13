//! Which action is running, as the action tree highlights it.

use crate::ActionId;
use parking_lot::Mutex;
use sqyre_next_domain::{kind, EntityName};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// One change to the highlight.
#[derive(Debug, Clone, PartialEq)]
pub enum Highlight {
    /// `action` of `macro_` is running now.
    Running {
        macro_: EntityName<kind::Macro>,
        action: ActionId,
    },
    /// A container action has done `fill` (0 to 1) of its work.
    Progress {
        macro_: EntityName<kind::Macro>,
        action: ActionId,
        fill: f64,
    },
    /// `action` finished: its highlight goes.
    Done { action: ActionId },
    /// The run ended: every highlight goes.
    ClearAll,
}

/// Receives highlight changes from the run thread.
pub trait Highlighter: Send + Sync {
    fn emit(&self, change: Highlight);
}

/// What the tree paints this frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HighlightSnapshot {
    pub macro_: Option<EntityName<kind::Macro>>,
    pub running: Option<ActionId>,
    pub fills: HashMap<ActionId, f64>,
}

/// The highlight the shell shows, shared with the run thread.
#[derive(Debug, Clone)]
pub struct SharedHighlighter {
    enabled: Arc<AtomicBool>,
    state: Arc<Mutex<HighlightSnapshot>>,
}

impl Default for SharedHighlighter {
    fn default() -> Self {
        Self {
            enabled: Arc::new(AtomicBool::new(true)),
            state: Arc::default(),
        }
    }
}

impl SharedHighlighter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Turning it off clears what is shown.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
        if !enabled {
            *self.state.lock() = HighlightSnapshot::default();
        }
    }

    pub fn snapshot(&self) -> HighlightSnapshot {
        self.state.lock().clone()
    }
}

impl Highlighter for SharedHighlighter {
    fn emit(&self, change: Highlight) {
        let clear_all = change == Highlight::ClearAll;
        if !clear_all && !self.enabled.load(Ordering::SeqCst) {
            return;
        }
        let mut state = self.state.lock();
        match change {
            Highlight::ClearAll => *state = HighlightSnapshot::default(),
            Highlight::Running { macro_, action } => {
                state.macro_ = Some(macro_);
                state.running = Some(action);
            }
            Highlight::Progress {
                macro_,
                action,
                fill,
            } => {
                state.macro_ = Some(macro_);
                state.fills.insert(action, fill.clamp(0.0, 1.0));
            }
            Highlight::Done { action } => {
                state.fills.remove(&action);
                if state.running == Some(action) {
                    state.running = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
