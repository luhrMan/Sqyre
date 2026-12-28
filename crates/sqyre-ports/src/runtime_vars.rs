//! The live variables a run publishes, for the shell's Live variables view.

use parking_lot::Mutex;
use sqyre_domain::{kind, EntityName};
use std::sync::Arc;

/// One variable and its value as text.
pub type LiveVariable = (EntityName<kind::Variable>, String);

/// Receives the run's variables after each change.
pub trait RuntimeVars: Send + Sync {
    /// A run begins: the variables of the run before it go.
    fn begin_run(&self);

    fn publish(&self, variables: &[LiveVariable]);
}

/// The last published variables, shared with the shell.
#[derive(Debug, Clone, Default)]
pub struct SharedRuntimeVars {
    inner: Arc<Mutex<Vec<LiveVariable>>>,
}

impl SharedRuntimeVars {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&self) {
        self.inner.lock().clear();
    }

    pub fn snapshot(&self) -> Vec<LiveVariable> {
        self.inner.lock().clone()
    }
}

impl RuntimeVars for SharedRuntimeVars {
    fn begin_run(&self) {
        self.clear();
    }

    fn publish(&self, variables: &[LiveVariable]) {
        *self.inner.lock() = variables.to_vec();
    }
}

#[cfg(test)]
mod tests;
