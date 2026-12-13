//! Environment reads for this crate's tests.

/// Whether audit-scene screenshots are kept (`SQYRE_NEXT_AUDIT`).
#[expect(
    clippy::disallowed_methods,
    reason = "the crate env module is the one place that reads the environment"
)]
pub(crate) fn audit_requested() -> bool {
    std::env::var_os("SQYRE_NEXT_AUDIT").is_some()
}
