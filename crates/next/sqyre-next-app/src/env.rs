//! Environment reads for this crate's tests.

/// Whether audit-scene screenshots are kept (`SQYRE_NEXT_AUDIT`).
#[expect(
    clippy::disallowed_methods,
    reason = "the crate env module is the one place that reads the environment"
)]
pub(crate) fn audit_requested() -> bool {
    std::env::var_os("SQYRE_NEXT_AUDIT").is_some()
}

/// The copied owner data dir for the live-gate broken-count test
/// (`SQYRE_OWNER_DATA_COPY`), when set.
#[expect(
    clippy::disallowed_methods,
    reason = "the crate env module is the one place that reads the environment"
)]
pub(crate) fn owner_data_copy() -> Option<String> {
    std::env::var("SQYRE_OWNER_DATA_COPY").ok()
}
