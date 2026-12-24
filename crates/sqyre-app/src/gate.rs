//! What every command's enablement depends on besides its own target.

use sqyre_persist::{LibraryHandle, UndoState};
use sqyre_ui::Path;

use crate::SqyreApp;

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
    /// Whether the library may change: it can be saved, and no run is
    /// using it.
    pub(crate) fn may_change(&self) -> bool {
        self.writable && !self.running
    }
}

impl SqyreApp {
    /// Whether a run refuses a prompt's answer that would change the
    /// library (`shell.md`): one can start while the prompt waits. The
    /// prompt stays, and a problem at `scope` says why.
    pub(crate) fn refused_by_run(&self, scope: Path, answer: &str) -> bool {
        let refused = self.gate().running;
        if refused {
            self.core
                .report
                .error(scope, format!("Stop the run to {answer}"));
        }
        refused
    }

    pub(crate) fn gate(&self) -> Gate {
        let (writable, undo) = match &self.core.library.handle {
            LibraryHandle::Writable(writer) => (true, writer.undo_state()),
            LibraryHandle::ReadOnly { .. } => (false, UndoState::default()),
        };
        Gate {
            writable,
            running: self.running.is_some(),
            undo,
        }
    }
}
