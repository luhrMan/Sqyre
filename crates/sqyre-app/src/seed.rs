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
//! `Op::create::<OverlayButton>` still refuses it.

use std::num::NonZeroU32;

use sqyre_domain::{
    kind, Coordinates, Creatable, Deletable, Entities, EntityName, GridSize, MonitorSlot, NameKey,
    Point, ProgramMeta, Resolution, ScalarValue, SearchArea, TagName,
};
use sqyre_persist::{
    CommitError, Entity, Held, InProgram, Library, LibraryHandle, LiveHolders, OfProgram, Op,
    SaveError, Target, Writer,
};
use sqyre_ports::{DesktopRect, MonitorLayout};

/// Why seeding failed: the commit that would have seeded was refused.
#[derive(Debug, thiserror::Error)]
pub enum SeedError {
    #[error(transparent)]
    Commit(Box<CommitError>),
    #[error(transparent)]
    Save(#[from] SaveError),
    #[error(transparent)]
    Temporary(Box<sqyre_persist::SeedTemporaryError>),
    #[error(transparent)]
    Hub(Box<sqyre_persist::SeedHubError>),
}

impl From<CommitError> for SeedError {
    fn from(error: CommitError) -> Self {
        Self::Commit(Box::new(error))
    }
}

impl From<sqyre_persist::SeedTemporaryError> for SeedError {
    fn from(error: sqyre_persist::SeedTemporaryError) -> Self {
        Self::Temporary(Box::new(error))
    }
}

impl From<sqyre_persist::SeedHubError> for SeedError {
    fn from(error: sqyre_persist::SeedHubError) -> Self {
        Self::Hub(Box::new(error))
    }
}

type SeedResult<T> = Result<T, SeedError>;

/// Preview and commit `ops` as one step.
pub(crate) fn commit(writer: &mut Writer, ops: Vec<Op>, live: &mut Vec<TagName>) -> SeedResult<()> {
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

/// The resolution assumed while no monitor says its own.
pub(crate) fn fallback_resolution() -> Resolution {
    Resolution::new(
        NonZeroU32::new(1920).expect("1920 is nonzero"),
        NonZeroU32::new(1080).expect("1080 is nonzero"),
    )
}

/// Seed what every library has: `General`, aligned with the live monitors,
/// and Temporary. A read-only library (load failed) is left alone.
pub fn seed_library(
    handle: &mut LibraryHandle,
    capture: &dyn MonitorLayout,
    live: &mut Vec<TagName>,
) -> SeedResult<()> {
    seed_general(handle, capture, live)?;
    ensure_temporary_program(handle, live)
}

/// Seed or align `General` with the live monitors.
fn seed_general(
    handle: &mut LibraryHandle,
    capture: &dyn MonitorLayout,
    live: &mut Vec<TagName>,
) -> SeedResult<()> {
    let Some(writer) = handle.writer() else {
        return Ok(());
    };
    let mut rects: Vec<DesktopRect> = Vec::new();
    let mut resolution = fallback_resolution();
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

    let general_key = NameKey::of(sqyre_domain::GENERAL_PROGRAM);
    if writer.library().programs().id(&general_key).is_none() {
        commit(
            writer,
            vec![Op::create::<ProgramMeta>(
                EntityName::<kind::Program>::new(sqyre_domain::GENERAL_PROGRAM),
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

    let mut seeding = Seeding {
        library: writer.library(),
        program: program_target,
        at: resolution,
        ops: Vec::new(),
    };
    for (index, rect) in rects.iter().enumerate() {
        let n = index + 1;
        let monitor_slot = slot(n);
        let w = rect.w;
        let h = rect.h;
        seeding.upsert(
            |at| &at.search_areas,
            &format!("Monitor {n}"),
            area_at(monitor_slot, 0, 0, w, h, 2, 2),
        );
        let side = ((f64::from(w) * f64::from(h)).sqrt() * 0.5).round() as i32;
        let side = side.clamp(1, w.min(h));
        seeding.upsert(
            |at| &at.search_areas,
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
            seeding.upsert(
                |at| &at.points,
                &format!("Monitor {n} {suffix}"),
                point_at(monitor_slot, x, y),
            );
        }
    }
    // Well-known references, seeded only when absent.
    seeding.ensure(
        |at| &at.points,
        sqyre_domain::IMAGE_SEARCH_REFERENCE,
        Point {
            monitor: MonitorSlot::FIRST,
            x: text("{foundX}"),
            y: text("{foundY}"),
        },
    );
    seeding.ensure(
        |at| &at.points,
        sqyre_domain::CELL_COORDINATES,
        Point {
            monitor: MonitorSlot::FIRST,
            x: text("{CellX}"),
            y: text("{CellY}"),
        },
    );
    seeding.ensure(
        |at| &at.search_areas,
        sqyre_domain::CELL_BOUNDS,
        SearchArea {
            monitor: MonitorSlot::FIRST,
            left_x: text("{CellLeft}"),
            top_y: text("{CellTop}"),
            right_x: text("{CellRight}"),
            bottom_y: text("{CellBottom}"),
            rows: GridSize::ONE,
            cols: GridSize::ONE,
        },
    );

    // Prune generated entities past the last monitor.
    seeding.prune(|at| &at.points, rects.len());
    seeding.prune(|at| &at.search_areas, rects.len());

    let ops = seeding.ops;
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

/// The changes that align `General`'s generated entities with the live
/// monitors, at the primary resolution. Its methods take the list of the
/// kind they change.
struct Seeding<'a> {
    library: &'a Library,
    program: Target<kind::Program>,
    at: Resolution,
    ops: Vec<Op>,
}

impl<'a> Seeding<'a> {
    fn coordinates(&self) -> Option<&'a Coordinates> {
        let general = NameKey::of(sqyre_domain::GENERAL_PROGRAM);
        self.library.program(&general)?.coordinates.get(&self.at)
    }

    /// Give `name` the value `desired`, whether it exists or not.
    fn upsert<K, E>(
        &mut self,
        held: impl Fn(&Coordinates) -> &Entities<K, E>,
        name: &str,
        desired: E,
    ) where
        K: OfProgram<At = Resolution> + Creatable + Held,
        E: Entity<Kind = K, Place = InProgram<K>> + PartialEq,
    {
        let list = self.coordinates().map(held);
        let Some(id) = list.and_then(|list| list.id(&NameKey::of(name))) else {
            return self.create(name, desired);
        };
        let target = self.library.target(id);
        let draft = target.and_then(|target| self.library.draft::<E>(target));
        if let Some(mut draft) = draft.filter(|draft| draft.value != desired) {
            draft.value = desired;
            self.ops.push(Op::update(draft));
        }
    }

    /// Give `name` the value `value` unless it exists.
    fn ensure<K, E>(&mut self, held: impl Fn(&Coordinates) -> &Entities<K, E>, name: &str, value: E)
    where
        K: OfProgram<At = Resolution> + Creatable + Held,
        E: Entity<Kind = K, Place = InProgram<K>>,
    {
        let list = self.coordinates().map(held);
        if !list.is_some_and(|list| list.contains(&NameKey::of(name))) {
            self.create(name, value);
        }
    }

    fn create<K, E>(&mut self, name: &str, value: E)
    where
        K: OfProgram<At = Resolution> + Creatable + Held,
        E: Entity<Kind = K, Place = InProgram<K>>,
    {
        let place = InProgram {
            program: self.program,
            at: self.at,
            name: EntityName::new(name),
        };
        self.ops.push(Op::create(place, value));
    }

    /// Delete the generated entities past monitor `count`.
    fn prune<K: Held + Deletable, E>(
        &mut self,
        held: impl Fn(&Coordinates) -> &Entities<K, E>,
        count: usize,
    ) {
        if let Some(held) = self.coordinates().map(held) {
            let beyond = |name: &str| is_generated_beyond(name, count);
            self.ops.extend(deletes(self.library, held, beyond));
        }
    }
}

/// What deletes each of `held` whose name `goes`.
pub(crate) fn deletes<K: Held + Deletable, E>(
    library: &Library,
    held: &Entities<K, E>,
    goes: impl Fn(&str) -> bool,
) -> Vec<Op> {
    let gone = held.entries().filter(|(_, name, _)| goes(name.as_str()));
    let targets = gone.filter_map(|(id, _, _)| library.target(id));
    targets.map(Op::delete).collect()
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
        let data = sqyre_persist::DataDir::at(dir.path().join("data"));
        data.create().expect("data dir");
        let mut handle = LibraryHandle::load(&data);
        let monitors =
            sqyre_ports::test_support::FixedMonitors::new(vec![DesktopRect::new(0, 0, 1920, 1080)]);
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

    /// Seeding again aligns General with the monitors there are now: the
    /// generated places follow a changed size, those past the last monitor
    /// go, and the well-known references keep what the user made of them.
    #[test]
    fn seeding_again_follows_the_monitors() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = sqyre_persist::DataDir::at(dir.path().join("data"));
        data.create().expect("data dir");
        let mut handle = LibraryHandle::load(&data);
        let seed = |handle: &mut LibraryHandle, rects: &[(i32, i32, i32, i32)]| {
            let rects = rects
                .iter()
                .map(|&(x, y, w, h)| DesktopRect::new(x, y, w, h));
            let monitors = sqyre_ports::test_support::FixedMonitors::new(rects.collect());
            seed_general(handle, &monitors, &mut Vec::new()).expect("seeds");
        };
        let coordinates = |handle: &LibraryHandle| {
            let general = handle.library().program(&NameKey::of("General"));
            let buckets = &general.expect("General seeded").coordinates;
            assert_eq!(buckets.len(), 1, "one resolution");
            buckets.values().next().expect("a bucket").clone()
        };
        let two = [(0, 0, 1920, 1080), (1920, 0, 1280, 720)];
        seed(&mut handle, &two);
        let first = coordinates(&handle);
        let reference = NameKey::of(sqyre_domain::CELL_COORDINATES);
        let moved = NameKey::of("Monitor 2 Bottom Right");
        assert_eq!(
            first.points.get(&moved),
            Some(&point_at(slot(2), 1279, 719))
        );

        let id = first.points.id(&reference).expect("reference seeded");
        let writer = handle.writer().expect("writable");
        let target = writer.library().target(id).expect("held");
        let mut draft = writer.library().draft::<Point>(target).expect("a draft");
        let mine = point_at(MonitorSlot::FIRST, 7, 8);
        draft.value = mine.clone();
        commit(writer, vec![Op::update(draft)], &mut Vec::new()).expect("saves");

        let wider = [(0, 0, 1920, 1080), (1920, 0, 1600, 900)];
        seed(&mut handle, &wider);
        let second = coordinates(&handle);
        assert_eq!(second.points.id(&moved), first.points.id(&moved));
        assert_eq!(
            second.points.get(&moved),
            Some(&point_at(slot(2), 1599, 899))
        );
        assert_eq!(
            second.search_areas.get(&NameKey::of("Monitor 2")),
            Some(&area_at(slot(2), 0, 0, 1600, 900, 2, 2))
        );
        assert_eq!(second.points.get(&reference), Some(&mine));

        seed(&mut handle, &wider[..1]);
        let third = coordinates(&handle);
        let generated = |name: &str| name.starts_with("Monitor 2");
        assert!(!third
            .points
            .iter()
            .any(|(name, _)| generated(name.as_str())));
        assert!(!third
            .search_areas
            .iter()
            .any(|(name, _)| generated(name.as_str())));
        assert_eq!(third.points.len(), second.points.len() - 9);
        assert_eq!(third.search_areas.len(), second.search_areas.len() - 2);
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
