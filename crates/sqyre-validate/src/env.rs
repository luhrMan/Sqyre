//! Environment reads for this crate's tests.

/// Whether the message snapshot test rewrites its snapshot instead of comparing.
#[expect(
    clippy::disallowed_methods,
    reason = "the crate env module is the one place that reads the environment"
)]
pub(crate) fn update_validate_snapshot() -> bool {
    std::env::var_os("SQYRE_UPDATE_VALIDATE_SNAPSHOT").is_some()
}
