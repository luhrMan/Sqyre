//! The Temporary program's points and search areas, made from places on
//! the desktop: what recordings and screen picks save.

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use sqyre_domain::{
    kind, Coordinates, Entities, EntityName, Kind, MonitorSlot, NameKey, Point, Resolution,
    ScalarValue, SearchArea,
};
use sqyre_persist::{InProgram, Library, OfProgram, Op};
use sqyre_ports::{DesktopRect, Monitor};
use sqyre_ui::{Path, PointGeometry, RecordedOn};

use crate::core::{Core, LibraryData};
use crate::placement::PlaceCtx;
use crate::{recorder, seed};

/// Absolute desktop pixels to the monitor and the place on it that the
/// catalog stores: on the monitor holding it (else the nearest,
/// clamped inside): the one conversion recorder points and
/// screen picks share.
fn monitor_relative(monitors: &[Monitor], x: i32, y: i32) -> (Monitor, i32, i32) {
    let primary = [Monitor {
        slot: MonitorSlot::FIRST,
        rect: DesktopRect::new(0, 0, 1920, 1080),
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
        (off, (*monitor, px - rect.x, py - rect.y))
    });
    let nearest = nearest.min_by_key(|(off, _)| *off);
    nearest.expect("a monitor is known").1
}

/// The point at absolute desktop pixels.
pub(super) fn monitor_point(monitors: &[Monitor], x: i32, y: i32) -> Point {
    let (monitor, x, y) = monitor_relative(monitors, x, y);
    Point {
        monitor: monitor.slot,
        x: ScalarValue::Int(i64::from(x)),
        y: ScalarValue::Int(i64::from(y)),
    }
}

/// The place [`monitor_point`] would save, for its picture before it is.
pub(super) fn spot(ctx: &PlaceCtx, x: i32, y: i32) -> PointGeometry {
    let (monitor, x, y) = monitor_relative(&ctx.monitors, x, y);
    PointGeometry {
        on: RecordedOn {
            monitor: monitor.slot,
            monitor_size: (monitor.rect.w.unsigned_abs(), monitor.rect.h.unsigned_abs()),
            scale: ctx.live_scale,
        },
        point: (x, y),
    }
}

/// Create the Temporary program's next `RecNNN` point at a
/// picked spot (monitor-relative, as the recorder's points
/// are), returning its wire reference.
pub(super) fn create_point(core: &mut Core, x: i32, y: i32) -> Option<String> {
    let library = core.library.handle.library();
    let name = recorder::next_name(&names(library, |at| &at.points));
    let monitors = core.platform.adapters.monitors.monitors();
    let at = place(&core.library, &monitors, &name)?;
    let op = Op::create(at, monitor_point(&monitors, x, y));
    commit(core, op, &name)
}

/// Create the Temporary program's next `RecNNN` search area
/// over a picked rectangle, returning its wire reference.
pub(super) fn create_area(core: &mut Core, rect: DesktopRect) -> Option<String> {
    let library = core.library.handle.library();
    let name = recorder::next_name(&names(library, |at| &at.search_areas));
    let monitors = core.platform.adapters.monitors.monitors();
    let (monitor, x, y) = monitor_relative(&monitors, rect.x, rect.y);
    let area = SearchArea {
        monitor: monitor.slot,
        left_x: ScalarValue::Int(i64::from(x)),
        top_y: ScalarValue::Int(i64::from(y)),
        right_x: ScalarValue::Int(i64::from(x + rect.w)),
        bottom_y: ScalarValue::Int(i64::from(y + rect.h)),
        ..SearchArea::default()
    };
    let op = Op::create(place(&core.library, &monitors, &name)?, area);
    commit(core, op, &name)
}

/// Commit a Temporary entity called `name`; its wire reference when
/// it landed.
fn commit(core: &mut Core, op: Op, name: &str) -> Option<String> {
    core.commit(vec![op], &Path::root())
        .then(|| format!("{}~{name}", sqyre_domain::TEMPORARY_PROGRAM))
}

/// Where a new Temporary point or search area called `name` goes:
/// at the primary monitor's resolution. `None` without that program.
pub(super) fn place<K: OfProgram<At = Resolution>>(
    data: &LibraryData,
    monitors: &[Monitor],
    name: &str,
) -> Option<InProgram<K>> {
    let library = data.handle.library();
    let programs = library.programs();
    let id = programs.id(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))?;
    Some(InProgram {
        program: library.target::<kind::Program>(id)?,
        at: data
            .primary
            .or_else(|| monitors.first().and_then(|m| m.resolution()))
            .unwrap_or_else(seed::fallback_resolution),
        name: EntityName::new(name),
    })
}

/// The names the Temporary program's `held` have, at any resolution.
pub(super) fn names<K: Kind, T>(
    library: &Library,
    held: impl Fn(&Coordinates) -> &Entities<K, T>,
) -> HashSet<String> {
    let program = library.program(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM));
    program
        .into_iter()
        .flat_map(|program| program.coordinates.values())
        .flat_map(|at| held(at).entries())
        .map(|(_, name, _)| name.as_str().to_string())
        .collect()
}
