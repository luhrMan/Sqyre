//! The Temporary program's points, search areas and mouse paths, made on
//! the desktop: what recordings and screen picks save, and closing the app
//! clears of what nothing uses.

#[cfg(test)]
mod tests;

use sqyre_domain::LogType;
use std::collections::HashSet;

use sqyre_domain::{
    case_folded, kind, Coordinates, Entities, EntityChange, EntityName, EntityTarget, Kind,
    MonitorSlot, MousePath, NameKey, Point, ProgramEntityKind, RefHolder, Resolution, ScalarValue,
    SearchArea, PROGRAM_DELIMITER, TEMPORARY_PROGRAM,
};
use sqyre_persist::{InProgram, Library, OfProgram, Op, Settings, Target};
use sqyre_ports::{DesktopRect, Monitor};
use sqyre_ui::{Path, PointGeometry, RecordedOn};

use crate::core::{Core, LibraryData};
use crate::placement::PlaceCtx;
use crate::{recorder, seed};
use sqyre_domain::program_ref;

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

/// Create the Temporary program's next `RecNNN` mouse path and the point it
/// starts at, returning their wire reference.
pub(crate) fn create_path(core: &mut Core, recorded: recorder::WholePath) -> Option<String> {
    let name = recorder::next_name(&recorded_names(core.library.handle.library()));
    let monitors = core.platform.adapters.monitors.monitors();
    let recorder::WholePath { x, y, steps } = recorded;
    let start = Op::create(
        place(&core.library, &monitors, &name)?,
        monitor_point(&monitors, x, y),
    );
    let path = Op::create(
        path_place(&core.library, &name)?,
        MousePath { track: Ok(steps) },
    );
    core.commit(vec![start, path], &Path::root())
        .then(|| wire_name(&name))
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
        .then(|| wire_name(name))
}

/// The reference to the Temporary entity called `name`.
pub(crate) fn wire_name(name: &str) -> String {
    program_ref(&EntityName::new(TEMPORARY_PROGRAM), name)
}

/// Where a new Temporary point or search area called `name` goes:
/// at the primary monitor's resolution. `None` without that program.
pub(super) fn place<K: OfProgram<At = Resolution>>(
    data: &LibraryData,
    monitors: &[Monitor],
    name: &str,
) -> Option<InProgram<K>> {
    Some(InProgram {
        program: program(data)?,
        at: data
            .primary
            .or_else(|| monitors.first().and_then(|m| m.resolution()))
            .unwrap_or_else(seed::fallback_resolution),
        name: EntityName::new(name),
    })
}

/// Where a new Temporary mouse path called `name` goes. `None` without that
/// program.
pub(super) fn path_place(data: &LibraryData, name: &str) -> Option<InProgram<kind::MousePath>> {
    Some(InProgram {
        program: program(data)?,
        at: (),
        name: EntityName::new(name),
    })
}

fn program(data: &LibraryData) -> Option<Target<kind::Program>> {
    let library = data.handle.library();
    library.target(library.programs().id(&NameKey::of(TEMPORARY_PROGRAM))?)
}

/// The names a recording's new places can't take: those of the Temporary
/// program's points and mouse paths.
pub(super) fn recorded_names(library: &Library) -> HashSet<String> {
    let mut taken = names(library, |at| &at.points);
    if let Some(program) = library.program(&NameKey::of(TEMPORARY_PROGRAM)) {
        let paths = program.mouse_paths.entries();
        taken.extend(paths.map(|(_, name, _)| name.as_str().to_string()));
    }
    taken
}

/// The names the Temporary program's `held` have, at any resolution.
pub(super) fn names<K: Kind, T>(
    library: &Library,
    held: impl Fn(&Coordinates) -> &Entities<K, T>,
) -> HashSet<String> {
    let program = library.program(&NameKey::of(TEMPORARY_PROGRAM));
    program
        .into_iter()
        .flat_map(|program| program.coordinates.values())
        .flat_map(|at| held(at).entries())
        .map(|(_, name, _)| name.as_str().to_string())
        .collect()
}

/// Remove the Temporary program's points, search areas and mouse paths that
/// nothing saved names (`recording-input.md`). The app is closing, so a failure is
/// only logged: they stay until the next close.
pub(crate) fn clear_unused(data: &mut LibraryData, settings: &Settings) {
    let cleared = unused(data.handle.library(), settings).and_then(|ops| {
        let writer = data.handle.writer().filter(|_| !ops.is_empty());
        writer.map_or(Ok(()), |writer| {
            let done = seed::commit(writer, ops, &mut data.live_filters);
            done.map_err(|error| error.to_string())
        })
    });
    if let Err(error) = cleared {
        sqyre_ports::diag::note(
            LogType::Application.failed(),
            &format!("temporary: could not clear unused: {error}"),
        );
    }
}

/// What deletes the Temporary points, search areas and mouse paths that
/// nothing names.
/// A name in any saved text counts: a variable may hold a reference, and an
/// entry that does not load keeps its own. Text does not say which kind it
/// names, so those of one name stay together.
fn unused(library: &Library, settings: &Settings) -> Result<Vec<Op>, String> {
    let Some(program) = library.program(&NameKey::of(TEMPORARY_PROGRAM)) else {
        return Ok(Vec::new());
    };
    let mut texts = Vec::new();
    let saved = library.to_yaml().map_err(|error| error.to_string())?;
    let defaults = settings.runtime.action_defaults.values();
    for yaml in defaults.chain([&saved]) {
        // Text that does not read still names what it names.
        let value = serde_yaml::from_str(yaml);
        let value = value.unwrap_or_else(|_| serde_yaml::Value::String(yaml.clone()));
        collect_texts(&value, &mut texts);
    }
    let is_unused = |kind, name: &str| {
        let wire = comparable(&wire_name(name));
        let deleted = EntityChange::Deleted(EntityTarget::of(kind, TEMPORARY_PROGRAM, name));
        !texts.iter().any(|text| text.contains(&wire))
            && library.macros().preview(&deleted).is_empty()
            && library.programs().preview(&deleted).is_empty()
    };
    let mut ops = seed::deletes(library, &program.mouse_paths, |name| {
        is_unused(ProgramEntityKind::MousePath, name)
    });
    for held in program.coordinates.values() {
        ops.extend(seed::deletes(library, &held.points, |name| {
            is_unused(ProgramEntityKind::Point, name)
        }));
        ops.extend(seed::deletes(library, &held.search_areas, |name| {
            is_unused(ProgramEntityKind::SearchArea, name)
        }));
    }
    Ok(ops)
}

/// `text` without its case and spaces, which references may differ in.
fn comparable(text: &str) -> String {
    case_folded(&text.split_whitespace().collect::<String>())
}

/// Every text in `value` that names a program, made [`comparable`].
fn collect_texts(value: &serde_yaml::Value, texts: &mut Vec<String>) {
    use serde_yaml::Value;
    match value {
        Value::String(text) if text.contains(PROGRAM_DELIMITER) => texts.push(comparable(text)),
        Value::Sequence(values) => values.iter().for_each(|value| collect_texts(value, texts)),
        Value::Mapping(entries) => {
            for (key, value) in entries {
                collect_texts(key, texts);
                collect_texts(value, texts);
            }
        }
        Value::Tagged(tagged) => collect_texts(&tagged.value, texts),
        Value::String(_) | Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}
