//! What the library holds besides its entities' saved fields: the live
//! monitor layout, the seeded General program and the macro recorder's
//! scratch points. These change outside [`Library::commit`].

use super::Library;
use crate::{Database, ProgramPoint, Result};
use sqyre_domain::TEMPORARY_PROGRAM;
use sqyre_ports::{DesktopRect, MonitorLayout};

impl Library {
    /// Take the live monitor layout (resolution key, scale and rects; not
    /// saved).
    pub fn apply_monitor_layout(&mut self, layout: &dyn MonitorLayout) {
        self.catalog.apply_monitor_layout(layout);
    }

    /// Take `rects` as the monitor layout (not saved).
    pub fn set_monitor_rects(&mut self, rects: Vec<DesktopRect>) {
        self.catalog.set_monitor_rects(rects);
    }

    /// Take the live layout and seed the General program from it; `true`
    /// when General changed.
    pub fn seed_general(&mut self, layout: &dyn MonitorLayout) -> Result<bool> {
        self.catalog.apply_monitor_layout(layout);
        self.catalog.seed_general_program(layout)
    }

    /// Empty the temporary program the macro recorder writes its points
    /// into, creating it when missing.
    pub fn reset_recording_program(&mut self) -> Result<()> {
        self.catalog.reset_recording_program()
    }

    /// Make `points` the temporary program's points.
    pub fn replace_recorded_points(&mut self, points: Vec<ProgramPoint>) -> Result<()> {
        self.catalog.reset_recording_program()?;
        for point in points {
            self.catalog.upsert_entity(TEMPORARY_PROGRAM, point)?;
        }
        Ok(())
    }
}

impl Database {
    /// [`Library::seed_general`], saving `library` when General changed.
    /// Returns `true` when it saved.
    pub fn prepare(&mut self, library: &mut Library, layout: &dyn MonitorLayout) -> Result<bool> {
        if !library.seed_general(layout)? {
            return Ok(false);
        }
        self.save_working_copy(library)?;
        Ok(true)
    }
}
