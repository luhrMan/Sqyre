//! What every command's enablement depends on besides its own target.

use sqyre_persist::{LibraryHandle, UndoState};
use sqyre_ui::Path;

use crate::core::Report;

/// Whether commands may change the library now, and what Undo and Redo
/// have to act on.
pub(crate) struct Gate {
    /// The library loaded, so it can be saved.
    pub(crate) writable: bool,
    /// A macro is running.
    pub(crate) running: bool,
    pub(crate) undo: UndoState,
}

impl Gate {
    /// The gate of the library in `handle`, while a macro is `running` or
    /// none is.
    pub(crate) fn new(handle: &LibraryHandle, running: bool) -> Self {
        let (writable, undo) = match handle {
            LibraryHandle::Writable(writer) => (true, writer.undo_state()),
            LibraryHandle::ReadOnly { .. } => (false, UndoState::default()),
        };
        Self {
            writable,
            running,
            undo,
        }
    }

    /// Whether the library may change: it can be saved, and no run is
    /// using it.
    pub(crate) fn may_change(&self) -> bool {
        self.writable && !self.running
    }

    /// Whether a run refuses a prompt's answer that would change the
    /// library (`shell.md`): one can start while the prompt waits. The
    /// prompt stays, and a warning at `scope` says why.
    pub(crate) fn refuses(&self, report: &Report, scope: Path, answer: &str) -> bool {
        if self.running {
            report.passing(scope, format!("Stop the run to {answer}"));
        }
        self.running
    }
}
