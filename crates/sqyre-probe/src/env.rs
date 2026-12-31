//! Environment reads for this crate: the one place that reads the
//! environment (the clippy ban sends every other site here).

/// Whether this process runs in a Flatpak sandbox.
#[cfg(target_os = "linux")]
#[expect(
    clippy::disallowed_methods,
    reason = "the crate env module is the one place that reads the environment"
)]
pub(crate) fn in_flatpak() -> bool {
    std::env::var_os("FLATPAK_ID").is_some()
}
