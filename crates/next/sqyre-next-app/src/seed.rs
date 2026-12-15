//! Seeding the `General` program (the old `ensure_general_program`
//! semantics, through commits only — I1): per-monitor corner/centre
//! points and search areas under the primary resolution, the
//! well-known reference entities blank detection actions name, and
//! pruning of generated entities past the last monitor. User-named
//! entities are never touched; reference entities are seeded only
//! when absent.
//!
//! The Quick Access Hub button is seeded beside these entities
//! through persist's one narrow seam (`Writer::ensure_quick_access_hub`):
//! created with General, its locked face repaired when present. No
//! macro may hold the hub's reserved name, so ordinary
//! `Op::create::<OverlayButton>` still refuses it (`next-overlay`
//! commit 7).

use std::num::NonZeroU32;

use sqyre_next_domain::{
    kind, EntityName, GridSize, MonitorSlot, NameKey, Point, ProgramMeta, Resolution, ScalarValue,
    SearchArea, TagName,
};
use sqyre_next_persist::{
    CommitError, InProgram, LibraryHandle, LiveHolders, Op, SaveError, Target, Writer,
};
use sqyre_next_ports::{DesktopRect, MonitorLayout};

/// Why seeding failed: the commit that would have seeded was refused.
#[derive(Debug, thiserror::Error)]
pub enum SeedError {
    #[error(transparent)]
    Commit(Box<CommitError>),
    #[error(transparent)]
    Save(#[from] SaveError),
    #[error(transparent)]
    Temporary(Box<sqyre_next_persist::SeedTemporaryError>),
    #[error(transparent)]
    Hub(Box<sqyre_next_persist::SeedHubError>),
}

impl From<CommitError> for SeedError {
    fn from(error: CommitError) -> Self {
        Self::Commit(Box::new(error))
    }
}

impl From<sqyre_next_persist::SeedTemporaryError> for SeedError {
    fn from(error: sqyre_next_persist::SeedTemporaryError) -> Self {
        Self::Temporary(Box::new(error))
    }
}

impl From<sqyre_next_persist::SeedHubError> for SeedError {
    fn from(error: sqyre_next_persist::SeedHubError) -> Self {
        Self::Hub(Box::new(error))
    }
}

type SeedResult<T> = Result<T, SeedError>;

fn commit(writer: &mut Writer, ops: Vec<Op>, live: &mut Vec<TagName>) -> SeedResult<()> {
    let live = LiveHolders {
        hotkey_tag_filters: live,
    };
    writer.preview(ops, &live)?.commit(live)?;
    Ok(())
}

const POINT_SUFFIXES: &[&str] = &[
    "Top Left",
    "Top Right",
    "Bottom Left",
    "Bottom Right",
    "Center",
    "Top Left Mid",
    "Top Right Mid",
    "Bottom Left Mid",
    "Bottom Right Mid",
];

fn int(value: i32) -> ScalarValue {
    ScalarValue::Int(i64::from(value))
}

fn text(value: &str) -> ScalarValue {
    ScalarValue::String(value.to_string())
}

fn slot(n: usize) -> MonitorSlot {
    MonitorSlot::new(NonZeroU32::new(n as u32).expect("monitor index is positive"))
}

fn point_at(slot: MonitorSlot, x: i32, y: i32) -> Point {
    Point {
        monitor: slot,
        x: int(x),
        y: int(y),
    }
}

fn area_at(
    slot: MonitorSlot,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    rows: u32,
    cols: u32,
) -> SearchArea {
    SearchArea {
        monitor: slot,
        left_x: int(left),
        top_y: int(top),
        right_x: int(right),
        bottom_y: int(bottom),
        rows: GridSize::new(NonZeroU32::new(rows).expect("grid rows are positive")),
        cols: GridSize::new(NonZeroU32::new(cols).expect("grid cols are positive")),
    }
}

/// Seed or align `General` with the live monitors. A read-only
/// library (load failed) is left alone.
pub fn seed_general(
    handle: &mut LibraryHandle,
    capture: &dyn MonitorLayout,
    live: &mut Vec<TagName>,
) -> SeedResult<()> {
    let Some(writer) = handle.writer() else {
        return Ok(());
    };
    let mut rects: Vec<DesktopRect> = Vec::new();
    let mut resolution = Resolution::new(
        NonZeroU32::new(1920).expect("1920 is nonzero"),
        NonZeroU32::new(1080).expect("1080 is nonzero"),
    );
    for monitor in capture.monitors() {
        let rect = monitor.rect;
        if rect.w > 1 && rect.h > 1 && !rects.contains(&rect) {
            if rects.is_empty() {
                if let Some(found) = monitor.resolution() {
                    resolution = found;
                }
            }
            rects.push(rect);
        }
    }
    if rects.is_empty() {
        rects.push(DesktopRect::new(0, 0, 1920, 1080));
    }

    let general_key = NameKey::of(sqyre_next_domain::GENERAL_PROGRAM);
    if writer.library().programs().id(&general_key).is_none() {
        commit(
            writer,
            vec![Op::create::<ProgramMeta>(
                EntityName::<kind::Program>::new(sqyre_next_domain::GENERAL_PROGRAM),
                ProgramMeta::default(),
            )],
            live,
        )?;
    }
    let Some(program_id) = writer.library().programs().id(&general_key) else {
        return Ok(());
    };
    let Some(program_target) = writer.library().target::<kind::Program>(program_id) else {
        return Ok(());
    };

    let mut ops: Vec<Op> = Vec::new();
    for (index, rect) in rects.iter().enumerate() {
        let n = index + 1;
        let monitor_slot = slot(n);
        let w = rect.w;
        let h = rect.h;
        upsert_area(
            writer,
            program_target,
            resolution,
            &format!("Monitor {n}"),
            area_at(monitor_slot, 0, 0, w, h, 2, 2),
            &mut ops,
        );
        let side = ((f64::from(w) * f64::from(h)).sqrt() * 0.5).round() as i32;
        let side = side.clamp(1, w.min(h));
        upsert_area(
            writer,
            program_target,
            resolution,
            &format!("Monitor {n} Center Square"),
            area_at(
                monitor_slot,
                (w - side) / 2,
                (h - side) / 2,
                (w + side) / 2,
                (h + side) / 2,
                1,
                1,
            ),
            &mut ops,
        );
        let right = w - 1;
        let bottom = h - 1;
        let points: [(&str, i32, i32); 9] = [
            ("Top Left", 0, 0),
            ("Top Right", right, 0),
            ("Bottom Left", 0, bottom),
            ("Bottom Right", right, bottom),
            ("Center", w / 2, h / 2),
            ("Top Left Mid", w / 4, h / 4),
            ("Top Right Mid", (3 * w) / 4, h / 4),
            ("Bottom Left Mid", w / 4, (3 * h) / 4),
            ("Bottom Right Mid", (3 * w) / 4, (3 * h) / 4),
        ];
        for (suffix, x, y) in points {
            upsert_point(
                writer,
                program_target,
                resolution,
                &format!("Monitor {n} {suffix}"),
                point_at(monitor_slot, x, y),
                &mut ops,
            );
        }
    }
    // Well-known references, seeded only when absent.
    ensure_point(
        writer,
        program_target,
        resolution,
        sqyre_next_domain::IMAGE_SEARCH_REFERENCE,
        Point {
            monitor: MonitorSlot::FIRST,
            x: text("{foundX}"),
            y: text("{foundY}"),
        },
        &mut ops,
    );
    ensure_point(
        writer,
        program_target,
        resolution,
        sqyre_next_domain::CELL_COORDINATES,
        Point {
            monitor: MonitorSlot::FIRST,
            x: text("{CellX}"),
            y: text("{CellY}"),
        },
        &mut ops,
    );
    ensure_area(
        writer,
        program_target,
        resolution,
        sqyre_next_domain::CELL_BOUNDS,
        SearchArea {
            monitor: MonitorSlot::FIRST,
            left_x: text("{CellLeft}"),
            top_y: text("{CellTop}"),
            right_x: text("{CellRight}"),
            bottom_y: text("{CellBottom}"),
            rows: GridSize::ONE,
            cols: GridSize::ONE,
        },
        &mut ops,
    );

    // Prune generated entities past the last monitor.
    let count = rects.len();
    if let Some(program) = writer.library().program(&general_key) {
        if let Some(coordinates) = program.coordinates.get(&resolution) {
            for (name, _point) in coordinates.points.iter() {
                if is_generated_beyond(name.as_str(), count) {
                    if let Some(id) = coordinates.points.id(name.key()) {
                        if let Some(target) = writer.library().target::<kind::Point>(id) {
                            ops.push(Op::delete(target));
                        }
                    }
                }
            }
            for (name, _area) in coordinates.search_areas.iter() {
                if is_generated_beyond(name.as_str(), count) {
                    if let Some(id) = coordinates.search_areas.id(name.key()) {
                        if let Some(target) = writer.library().target::<kind::SearchArea>(id) {
                            ops.push(Op::delete(target));
                        }
                    }
                }
            }
        }
    }

    if !ops.is_empty() {
        commit(writer, ops, live)?;
    }
    // The hub is created with General (and its locked face repaired
    // when present), through the door's one hub seam.
    writer.ensure_quick_access_hub(LiveHolders {
        hotkey_tag_filters: live,
    })?;
    Ok(())
}

/// Ensure the Temporary program recorded points land in exists
/// (seeded through the door when absent, like General).
pub fn ensure_temporary_program(
    handle: &mut LibraryHandle,
    live: &mut Vec<TagName>,
) -> SeedResult<()> {
    let Some(writer) = handle.writer() else {
        return Ok(());
    };
    writer.ensure_temporary_program(LiveHolders {
        hotkey_tag_filters: live,
    })?;
    Ok(())
}

fn coordinate_point(
    writer: &Writer,
    resolution: Resolution,
    name: &str,
) -> Option<(sqyre_next_domain::EntityId<kind::Point>, Point)> {
    let key = NameKey::of(name);
    let program = writer
        .library()
        .program(&NameKey::of(sqyre_next_domain::GENERAL_PROGRAM))?;
    let coordinates = program.coordinates.get(&resolution)?;
    Some((
        coordinates.points.id(&key)?,
        coordinates.points.get(&key)?.clone(),
    ))
}

fn coordinate_area(
    writer: &Writer,
    resolution: Resolution,
    name: &str,
) -> Option<(sqyre_next_domain::EntityId<kind::SearchArea>, SearchArea)> {
    let key = NameKey::of(name);
    let program = writer
        .library()
        .program(&NameKey::of(sqyre_next_domain::GENERAL_PROGRAM))?;
    let coordinates = program.coordinates.get(&resolution)?;
    Some((
        coordinates.search_areas.id(&key)?,
        coordinates.search_areas.get(&key)?.clone(),
    ))
}

fn upsert_point(
    writer: &Writer,
    program: Target<kind::Program>,
    resolution: Resolution,
    name: &str,
    desired: Point,
    ops: &mut Vec<Op>,
) {
    match coordinate_point(writer, resolution, name) {
        None => ops.push(Op::create::<Point>(
            InProgram {
                program,
                at: resolution,
                name: EntityName::new(name.to_string()),
            },
            desired,
        )),
        Some((id, current)) if current != desired => {
            if let Some(target) = writer.library().target::<kind::Point>(id) {
                if let Some(mut draft) = writer.library().draft::<Point>(target) {
                    draft.value = desired;
                    ops.push(Op::update(draft));
                }
            }
        }
        Some(_) => {}
    }
}

fn upsert_area(
    writer: &Writer,
    program: Target<kind::Program>,
    resolution: Resolution,
    name: &str,
    desired: SearchArea,
    ops: &mut Vec<Op>,
) {
    match coordinate_area(writer, resolution, name) {
        None => ops.push(Op::create::<SearchArea>(
            InProgram {
                program,
                at: resolution,
                name: EntityName::new(name.to_string()),
            },
            desired,
        )),
        Some((id, current)) if current != desired => {
            if let Some(target) = writer.library().target::<kind::SearchArea>(id) {
                if let Some(mut draft) = writer.library().draft::<SearchArea>(target) {
                    draft.value = desired;
                    ops.push(Op::update(draft));
                }
            }
        }
        Some(_) => {}
    }
}

fn ensure_point(
    writer: &Writer,
    program: Target<kind::Program>,
    resolution: Resolution,
    name: &str,
    desired: Point,
    ops: &mut Vec<Op>,
) {
    if coordinate_point(writer, resolution, name).is_none() {
        ops.push(Op::create::<Point>(
            InProgram {
                program,
                at: resolution,
                name: EntityName::new(name.to_string()),
            },
            desired,
        ));
    }
}

fn ensure_area(
    writer: &Writer,
    program: Target<kind::Program>,
    resolution: Resolution,
    name: &str,
    desired: SearchArea,
    ops: &mut Vec<Op>,
) {
    if coordinate_area(writer, resolution, name).is_none() {
        ops.push(Op::create::<SearchArea>(
            InProgram {
                program,
                at: resolution,
                name: EntityName::new(name.to_string()),
            },
            desired,
        ));
    }
}

fn is_generated_beyond(name: &str, monitor_count: usize) -> bool {
    let Some(rest) = name.strip_prefix("Monitor ") else {
        return false;
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    let Ok(n) = digits.parse::<usize>() else {
        return false;
    };
    if n <= monitor_count {
        return false;
    }
    let suffix = &rest[digits.len()..];
    suffix.is_empty()
        || suffix == " Center Square"
        || POINT_SUFFIXES
            .iter()
            .any(|known| suffix == format!(" {known}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The seeded Center Square covers a quarter of its monitor
    /// (search-detection.md): on a 1920x1080 monitor its side is 720,
    /// centered.
    #[test]
    fn the_seeded_center_square_covers_a_quarter_of_the_monitor() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = sqyre_next_persist::DataDir::at(dir.path().join("data"));
        data.create().expect("data dir");
        let mut handle = LibraryHandle::load(&data);
        let monitors = sqyre_next_ports::test_support::FixedMonitors::new(vec![DesktopRect::new(
            0, 0, 1920, 1080,
        )]);
        seed_general(&mut handle, &monitors, &mut Vec::new()).expect("seeds");
        let general = handle
            .library()
            .program(&NameKey::of("General"))
            .expect("General seeded");
        let area = general
            .coordinates
            .values()
            .next()
            .expect("a bucket")
            .search_areas
            .get(&NameKey::of("Monitor 1 Center Square"))
            .expect("center square seeded");
        let edge = |value: &ScalarValue| match value {
            ScalarValue::Int(n) => *n,
            other => panic!("edge is a whole number: {other:?}"),
        };
        let (left, top, right, bottom) = (
            edge(&area.left_x),
            edge(&area.top_y),
            edge(&area.right_x),
            edge(&area.bottom_y),
        );
        assert_eq!(
            (left, top, right, bottom),
            (600, 180, 1320, 900),
            "centered on the monitor"
        );
        assert_eq!(
            (right - left) * (bottom - top),
            1920 * 1080 / 4,
            "a quarter of the monitor's area"
        );
    }

    #[test]
    fn generated_monitor_names_are_recognised() {
        assert!(is_generated_beyond("Monitor 3 Center Square", 2));
        assert!(is_generated_beyond("Monitor 3 Top Left", 2));
        assert!(!is_generated_beyond("Monitor 2 Center Square", 2));
        assert!(!is_generated_beyond("Monitor 3 Left Half", 2));
        assert!(!is_generated_beyond("Whole Screen", 0));
    }
}
