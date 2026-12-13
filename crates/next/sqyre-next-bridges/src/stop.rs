//! The run's stop flag, as the bridges own it.

use sqyre_next_ports::StopSignal;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The one writable stop flag. A hook raises it; a run reads it only through
/// the [`StopSignal`]s it hands out, so a run cannot clear its own stop.
#[derive(Debug, Clone, Default)]
pub struct StopFlag(Arc<AtomicBool>);

impl StopFlag {
    pub fn new() -> Self {
        Self::default()
    }

    /// A read-only view for a run and its waits.
    pub fn signal(&self) -> StopSignal {
        StopSignal::of(Arc::clone(&self.0))
    }

    /// Stop the run.
    pub fn raise(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// Lower the flag before the next run starts.
    pub fn lower(&self) {
        self.0.store(false, Ordering::SeqCst);
    }

    pub fn is_raised(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests;
