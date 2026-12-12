//! Seed a loaded or fresh library from the host's live monitor layout,
//! warning (not failing) when that does not work.

use sqyre_persist::Library;

/// Apply the OS monitor layout, seed `General` if needed, and save `db.yaml`
/// when it changed. Failures are warned, not fatal.
pub fn prepare_library(library: &mut Library) {
    if let Err(e) = library.prepare(crate::host::get().monitors()) {
        crate::host::log::warn(format_args!("failed to seed General program: {e}"));
    }
}

/// Fresh library (no database loaded): apply the OS monitor layout and seed
/// `General`.
pub fn seed_fresh_library(library: &mut Library) {
    if let Err(e) = library
        .runtime()
        .seed_general(crate::host::get().monitors())
    {
        crate::host::log::warn(format_args!("failed to seed General program: {e}"));
    }
}
