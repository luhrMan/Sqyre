//! Environment reads for this crate: the one place that reads the
//! environment (the clippy ban sends every other site here).

/// The value of environment variable `name`, when set to text.
#[expect(
    clippy::disallowed_methods,
    reason = "the crate env module is the one place that reads the environment"
)]
pub(crate) fn var(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// The value of environment variable `name`, when set.
#[cfg(target_os = "linux")]
#[expect(
    clippy::disallowed_methods,
    reason = "the crate env module is the one place that reads the environment"
)]
pub(crate) fn var_os(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name)
}
