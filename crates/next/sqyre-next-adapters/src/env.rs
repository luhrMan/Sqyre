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
