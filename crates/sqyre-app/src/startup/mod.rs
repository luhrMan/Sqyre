//! Process-level setup before and around the first frame: CLI flags, window
//! options and launch, app identity and icon, the single-instance lock, crash
//! and memory diagnostics, and the Linux desktop entry.

pub(crate) mod assets;
pub(crate) mod cli;
#[cfg(target_os = "linux")]
pub(crate) mod desktop_entry;
#[cfg(feature = "native-runtime")]
pub(crate) mod diag;
pub(crate) mod launch;
#[cfg(feature = "native-runtime")]
pub(crate) mod mem_diag;
pub(crate) mod single_instance;
