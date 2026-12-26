//! The terminal a windowed build was started from.

use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};

/// Attach to the parent's console, so printed text shows there.
pub(crate) fn attach_parent_console() {
    // Fails when there is no parent console (a double-click) or this process
    // already has one (a debug build): either way there is nothing to do.
    // SAFETY: takes a process id by value; no handles or pointers involved.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}
