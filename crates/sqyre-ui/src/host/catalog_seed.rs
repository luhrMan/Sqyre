//! Seed a loaded or fresh catalog from the host's live monitor layout,
//! warning (not failing) when that does not work.

use sqyre_persist::{Database, ProgramCatalog};

/// Apply the OS monitor layout, seed `General` if needed, and save `db.yaml`
/// when it changed. Failures are warned, not fatal.
pub fn prepare_catalog(catalog: &mut ProgramCatalog, db: &mut Database) {
    if let Err(e) = db.prepare_catalog(catalog, crate::host::get().monitors()) {
        crate::host::log::warn(format_args!("failed to seed General program: {e}"));
    }
}

/// Fresh catalog (no database loaded): apply the OS monitor layout and seed `General`.
pub fn seed_fresh_catalog(catalog: &mut ProgramCatalog) {
    let monitors = crate::host::get().monitors();
    catalog.apply_monitor_layout(monitors);
    if let Err(e) = catalog.seed_general_program(monitors) {
        crate::host::log::warn(format_args!("failed to seed General program: {e}"));
    }
}
