//! Environment reads for this crate: the one place that reads the
//! environment (the clippy ban sends every other site here).

/// The value of environment variable `name`, when set (the Linux
/// tray's sandbox check).
#[cfg(target_os = "linux")]
#[expect(
    clippy::disallowed_methods,
    reason = "the crate env module is the one place that reads the environment"
)]
pub(crate) fn var_os(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name)
}

/// Whether this process runs in a Flatpak sandbox.
#[cfg(target_os = "linux")]
pub(crate) fn in_flatpak() -> bool {
    var_os("FLATPAK_ID").is_some() || std::path::Path::new("/.flatpak-info").exists()
}

/// Whether audit-scene screenshots are kept (`SQYRE_AUDIT`).
#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "the crate env module is the one place that reads the environment"
)]
pub(crate) fn audit_requested() -> bool {
    std::env::var_os("SQYRE_AUDIT").is_some()
}

/// The copied owner data dir for the live-gate broken-count test
/// (`SQYRE_OWNER_DATA_COPY`), when set.
#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "the crate env module is the one place that reads the environment"
)]
pub(crate) fn owner_data_copy() -> Option<String> {
    std::env::var("SQYRE_OWNER_DATA_COPY").ok()
}
