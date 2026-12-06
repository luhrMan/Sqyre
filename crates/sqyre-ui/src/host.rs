//! Native services the shell installs for the UI at startup.
//!
//! UI code never imports capture / OS crates. The app installs the port
//! implementations once (`install_*`); until then (tests, builds without a
//! native runtime) each accessor returns an empty implementation.

use std::sync::{Arc, OnceLock};

use sqyre_ports::{NoWindows, WindowDirectory};

static WINDOWS: OnceLock<Arc<dyn WindowDirectory>> = OnceLock::new();

/// Install the OS window directory. Later calls are ignored (first install wins).
pub fn install_windows(dir: Arc<dyn WindowDirectory>) {
    let _ = WINDOWS.set(dir);
}

/// Open-window list and process icons ([`NoWindows`] until [`install_windows`]).
pub fn windows() -> &'static dyn WindowDirectory {
    static NONE: NoWindows = NoWindows;
    match WINDOWS.get() {
        Some(dir) => dir.as_ref(),
        None => &NONE,
    }
}
