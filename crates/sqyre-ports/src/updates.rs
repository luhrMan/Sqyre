//! Newer releases of Sqyre: finding one and putting it in place.

use std::path::PathBuf;
use std::sync::Arc;

use crate::BackendCause;

/// Where newer releases come from. Both calls wait on the network.
pub trait Updates: Send + Sync {
    /// Why this copy of Sqyre cannot update itself, when it cannot.
    fn unavailable(&self) -> Option<String>;

    /// The newest release, when it is newer than this copy.
    fn check(&self, prereleases: bool) -> Result<Option<Arc<dyn Release>>, BackendCause>;
}

/// A newer release.
pub trait Release: Send + Sync {
    fn version(&self) -> &str;

    /// Its changelog, every version's notes in it.
    fn changelog(&self) -> &str;

    /// Download it, check it and put it in this copy's place. Returns what
    /// to start for the new version.
    fn install(&self) -> Result<PathBuf, BackendCause>;
}
