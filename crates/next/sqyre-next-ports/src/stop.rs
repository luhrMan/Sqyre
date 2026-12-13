//! The run's stop flag, as a run reads it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// A read-only view of a run's stop flag.
///
/// The bridges own the flag (`sqyre_next_bridges::StopFlag`) and set it from
/// a hook; the executor and every wait only read it, so a run cannot clear
/// its own stop.
#[derive(Debug, Clone)]
pub struct StopSignal(Arc<AtomicBool>);

impl StopSignal {
    /// A view of `flag`.
    pub fn of(flag: Arc<AtomicBool>) -> Self {
        Self(flag)
    }

    /// A signal that never stops, for a run nothing can stop (tests,
    /// one-off previews).
    pub fn never() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests;
