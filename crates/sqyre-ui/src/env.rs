//! Environment reads for this crate: the one place that reads the
//! environment (the clippy ban sends every other site here).

/// Whether audit-scene screenshots are kept (`SQYRE_AUDIT`).
#[cfg(any(test, feature = "test-support"))]
#[expect(
    clippy::disallowed_methods,
    reason = "the crate env module is the one place that reads the environment"
)]
pub(crate) fn audit_requested() -> bool {
    std::env::var_os("SQYRE_AUDIT").is_some()
}

/// The value of environment variable `name`, when set (the
/// Linux desktop entry's XDG reads, Windows' Startup folder).
#[cfg(any(target_os = "linux", target_os = "windows"))]
#[expect(
    clippy::disallowed_methods,
    reason = "the crate env module is the one place that reads the environment"
)]
pub(crate) fn var_os(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name)
}
