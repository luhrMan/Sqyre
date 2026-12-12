//! Seed a library from the host's live monitor layout, warning (not
//! failing) when that does not work.

use sqyre_persist::LibraryHandle;

/// Apply the OS monitor layout and seed `General` if needed; a writable
/// library saves `db.yaml` when it changed. Failures are warned, not fatal.
pub fn prepare_library(library: &mut LibraryHandle) {
    if let Err(e) = library.prepare(crate::host::get().monitors()) {
        crate::host::log::warn(format_args!("failed to seed General program: {e}"));
    }
}
