//! Process-level setup before and around the first frame: app identity and
//! icon, the single-instance lock, crash and memory diagnostics, and the Linux
//! desktop entry.

pub(crate) mod assets;
#[cfg(target_os = "linux")]
pub(crate) mod desktop_entry;
#[cfg(feature = "native-runtime")]
pub(crate) mod diag;
#[cfg(feature = "native-runtime")]
pub(crate) mod mem_diag;
pub(crate) mod single_instance;
