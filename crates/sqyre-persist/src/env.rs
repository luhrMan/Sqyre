//! Environment reads for this crate: where the OS keeps the user's home and
//! config folders.

use std::path::PathBuf;

/// The user's home folder, as the OS reports it.
pub(crate) fn home() -> Option<PathBuf> {
    std::env::home_dir().filter(|p| p.is_absolute())
}

/// The OS config folder when its variable names an absolute path
/// (`$XDG_CONFIG_HOME`; `%APPDATA%` on Windows).
#[expect(
    clippy::disallowed_methods,
    reason = "the crate env module is the one place that reads the environment"
)]
pub(crate) fn config_base() -> Option<PathBuf> {
    std::env::var_os(CONFIG_VAR)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

#[cfg(unix)]
const CONFIG_VAR: &str = "XDG_CONFIG_HOME";
#[cfg(windows)]
const CONFIG_VAR: &str = "APPDATA";
