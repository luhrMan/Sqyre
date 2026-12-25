//! The Temporary program's points and search areas, made from places on
//! the desktop: what recordings and screen picks save.

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use sqyre_domain::{
    kind, Coordinates, Entities, EntityName, Kind, MonitorSlot, NameKey, Point, Resolution,
    ScalarValue, SearchArea,
};
use sqyre_persist::{InProgram, OfProgram, Op};
use sqyre_ui::Path;

use crate::{recorder, seed, SqyreApp};

/// Absolute desktop pixels to the monitor-relative point the
/// catalog stores, on the monitor holding it (else the nearest,
/// clamped inside): the one conversion recorder points and
/// screen picks share.
fn monitor_relative(monitors: &[sqyre_ports::Monitor], x: i32, y: i32) -> (MonitorSlot, i32, i32) {
    let primary = [sqyre_ports::Monitor {
        slot: MonitorSlot::FIRST,
        rect: sqyre_ports::DesktopRect::new(0, 0, 1920, 1080),
    }];
    let known = if monitors.is_empty() {
        &primary
    } else {
        monitors
    };
    // Each monitor's own pixel nearest the place: the place itself on
    // the monitor holding it.
    let nearest = known.iter().map(|monitor| {
        let rect = monitor.rect;
        let px = x.clamp(rect.x, rect.x + rect.w.max(1) - 1);
        let py = y.clamp(rect.y, rect.y + rect.h.max(1) - 1);
        let off = x.abs_diff(px).saturating_add(y.abs_diff(py));
        (off, (monitor.slot, px - rect.x, py - rect.y))
    });
    let nearest = nearest.min_by_key(|(off, _)| *off);
    nearest.expect("a monitor is known").1
}

/// The point at absolute desktop pixels.
pub(super) fn monitor_point(monitors: &[sqyre_ports::Monitor], x: i32, y: i32) -> Point {
    let (monitor, x, y) = monitor_relative(monitors, x, y);
    Point {
        monitor,
        x: ScalarValue::Int(i64::from(x)),
        y: ScalarValue::Int(i64::from(y)),
    }
}

impl SqyreApp {
    /// Create the Temporary program's next `RecNNN` point at a
    /// picked spot (monitor-relative, as the recorder's points
    /// are), returning its wire reference.
    pub(super) fn create_temp_point(&mut self, x: i32, y: i32) -> Option<String> {
        let name = recorder::next_name(&self.temporary_names(|at| &at.points));
        let monitors = self.core.platform.adapters.monitors.monitors();
        let op = Op::create(
            self.in_temporary(&monitors, &name)?,
            monitor_point(&monitors, x, y),
        );
        self.commit_temporary(op, &name)
    }

    /// Create the Temporary program's next `RecNNN` search area
    /// over a picked rectangle, returning its wire reference.
    pub(super) fn create_temp_area(&mut self, rect: sqyre_ports::DesktopRect) -> Option<String> {
        let name = recorder::next_name(&self.temporary_names(|at| &at.search_areas));
        let monitors = self.core.platform.adapters.monitors.monitors();
        let (monitor, x, y) = monitor_relative(&monitors, rect.x, rect.y);
        let area = SearchArea {
            monitor,
            left_x: ScalarValue::Int(i64::from(x)),
            top_y: ScalarValue::Int(i64::from(y)),
            right_x: ScalarValue::Int(i64::from(x + rect.w)),
            bottom_y: ScalarValue::Int(i64::from(y + rect.h)),
            ..SearchArea::default()
        };
        let op = Op::create(self.in_temporary(&monitors, &name)?, area);
        self.commit_temporary(op, &name)
    }

    /// Commit a Temporary entity called `name`; its wire reference when
    /// it landed.
    fn commit_temporary(&mut self, op: Op, name: &str) -> Option<String> {
        self.core
            .commit(vec![op], &Path::root())
            .then(|| format!("{}~{name}", sqyre_domain::TEMPORARY_PROGRAM))
    }

    /// Where a new Temporary point or search area called `name` goes:
    /// at the primary resolution. `None` without that program.
    pub(super) fn in_temporary<K: OfProgram<At = Resolution>>(
        &self,
        monitors: &[sqyre_ports::Monitor],
        name: &str,
    ) -> Option<InProgram<K>> {
        let library = self.core.library.handle.library();
        let id = library
            .programs()
            .id(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))?;
        Some(InProgram {
            program: library.target::<kind::Program>(id)?,
            at: self
                .primary_resolution
                .or_else(|| monitors.first().and_then(|m| m.resolution()))
                .unwrap_or_else(seed::fallback_resolution),
            name: EntityName::new(name),
        })
    }

    /// The names the Temporary program's `held` have, at any resolution.
    pub(super) fn temporary_names<K: Kind, T>(
        &self,
        held: impl Fn(&Coordinates) -> &Entities<K, T>,
    ) -> HashSet<String> {
        let library = self.core.library.handle.library();
        let program = library.program(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM));
        program
            .into_iter()
            .flat_map(|program| program.coordinates.values())
            .flat_map(|at| held(at).entries())
            .map(|(_, name, _)| name.as_str().to_string())
            .collect()
    }
}
