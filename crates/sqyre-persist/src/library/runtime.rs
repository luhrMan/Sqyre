//! What the library holds besides its entities' saved fields: the live
//! monitor layout, the seeded General program and the macro recorder's
//! scratch points. These change outside [`Library::commit`], only through
//! [`RuntimeCatalog`], which cannot create, rename or delete any other
//! entity.

use super::Library;
use crate::{ProgramPoint, Result};
use sqyre_domain::TEMPORARY_PROGRAM;
use sqyre_ports::{DesktopRect, MonitorLayout};

/// The runtime edits of a library: see the module docs.
pub struct RuntimeCatalog<'a>(pub(super) &'a mut Library);

impl Library {
    /// The library's runtime edits ([`crate::LibraryHandle::runtime`]
    /// outside this crate).
    pub(crate) fn runtime(&mut self) -> RuntimeCatalog<'_> {
        RuntimeCatalog(self)
    }
}

impl RuntimeCatalog<'_> {
    /// Take the live monitor layout (resolution key, scale and rects; not
    /// saved).
    pub fn apply_monitor_layout(&mut self, layout: &dyn MonitorLayout) {
        self.0.catalog.apply_monitor_layout(layout);
    }

    /// Take `rects` as the monitor layout (not saved).
    pub fn set_monitor_rects(&mut self, rects: Vec<DesktopRect>) {
        self.0.catalog.set_monitor_rects(rects);
    }

    /// Take the live layout and seed the General program from it; `true`
    /// when General changed.
    pub fn seed_general(&mut self, layout: &dyn MonitorLayout) -> Result<bool> {
        self.0.catalog.apply_monitor_layout(layout);
        self.0.catalog.seed_general_program(layout)
    }

    /// Empty the temporary program the macro recorder writes its points
    /// into, creating it when missing.
    pub fn reset_recording_program(&mut self) -> Result<()> {
        self.0.catalog.reset_recording_program()
    }

    /// Make `points` the temporary program's points.
    pub fn replace_recorded_points(&mut self, points: Vec<ProgramPoint>) -> Result<()> {
        self.0.catalog.reset_recording_program()?;
        for point in points {
            self.0.catalog.upsert_entity(TEMPORARY_PROGRAM, point)?;
        }
        Ok(())
    }
}
