//! Environment reads for this crate: only here.

/// This process's executable, for own-window matching in
/// [`crate::focus_gate`]; `None` when the OS will not name it.
pub(crate) fn current_exe() -> Option<std::path::PathBuf> {
    std::env::current_exe().ok()
}
