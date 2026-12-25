//! Where recorded places are on the desktop now.

use sqyre_domain::{
    cell_containing, kind, Coordinates, EntityRef, MonitorSlot, NameKey, Point, PointTarget,
    Resolution, ScalarValue, SearchArea,
};
use sqyre_persist::Library;
use sqyre_ports::DesktopRect;

use crate::SqyreApp;

/// Live placement facts a snapshot rebuild resolves against.
pub(crate) struct PlaceCtx {
    pub(crate) monitors: Vec<sqyre_ports::Monitor>,
    pub(crate) primary: Option<Resolution>,
    pub(crate) live_scale: f64,
    pub(crate) ui_scale: f32,
}

/// A search area's edges: left, top, right, bottom in desktop pixels.
pub(crate) type Edges = (i32, i32, i32, i32);

impl SqyreApp {
    /// What places are resolved against now.
    pub(crate) fn place_ctx(&self) -> PlaceCtx {
        PlaceCtx {
            monitors: self.core.platform.adapters.monitors.monitors(),
            primary: self.core.platform.adapters.monitors.primary_resolution(),
            live_scale: self
                .core
                .platform
                .adapters
                .monitors
                .primary_scale()
                .filter(|s| *s > 0.0)
                .unwrap_or(1.0),
            ui_scale: self.overlay_ui_scale(),
        }
    }

    pub(crate) fn overlay_ui_scale(&self) -> f32 {
        let os_scale = self
            .core
            .platform
            .adapters
            .monitors
            .primary_scale()
            .filter(|s| *s > 0.0)
            .unwrap_or(1.0);
        (os_scale * self.core.settings.value.ui.ui_scale.max(0.01)) as f32
    }
}

/// Pixels recorded in `recorded` on `slot`, on the desktop. A monitor that
/// is not connected counts as starting at 0,0; a run refuses it.
fn placed(recorded: &Coordinates, slot: MonitorSlot, at: (i32, i32), ctx: &PlaceCtx) -> (i32, i32) {
    let index = slot.get() as usize - 1;
    let origin = ctx
        .monitors
        .get(index)
        .map(|m| (m.rect.x, m.rect.y))
        .unwrap_or((0, 0));
    recorded.on_desktop(at, ctx.live_scale, origin)
}

fn int_value(value: &ScalarValue) -> Option<i32> {
    match value {
        ScalarValue::Int(v) => i32::try_from(*v).ok(),
        _ => None,
    }
}

/// Where `target` is on the desktop; `None` where it is a variable, or
/// it is not there.
pub(crate) fn point_place(
    library: &Library,
    target: &PointTarget,
    ctx: &PlaceCtx,
) -> Option<(i32, i32)> {
    match target {
        PointTarget::Point(r) => resolve_named_point(library, r, ctx),
        PointTarget::Cell { area, cells } => {
            let grid = placed_grid(library, area, ctx)?;
            let cell = if cells.is_filled_rect() {
                let (r1, c1, r2, c2) = cells.bounding_range()?;
                grid.rect((r1, c1), (r2, c2))
            } else {
                let first = cells.iter().next()?;
                grid.rect(first, first)
            };
            cell.map(centre)
        }
    }
}

fn resolve_named_point(
    library: &Library,
    r: &EntityRef<kind::Point>,
    ctx: &PlaceCtx,
) -> Option<(i32, i32)> {
    let program = library.program(r.program.key())?;
    for coords in program.recordings(ctx.primary) {
        if let Some(point) = coords.points.get(r.name.key()) {
            return placed_point(coords, point, ctx);
        }
    }
    None
}

/// Where a point of `recorded` is on the desktop.
pub(crate) fn placed_point(
    recorded: &Coordinates,
    point: &Point,
    ctx: &PlaceCtx,
) -> Option<(i32, i32)> {
    let at = (int_value(&point.x)?, int_value(&point.y)?);
    Some(placed(recorded, point.monitor, at, ctx))
}

/// Where a search area of `recorded` is on the desktop.
pub(crate) fn placed_area(
    recorded: &Coordinates,
    area: &SearchArea,
    ctx: &PlaceCtx,
) -> Option<Edges> {
    let from = (int_value(&area.left_x)?, int_value(&area.top_y)?);
    let to = (int_value(&area.right_x)?, int_value(&area.bottom_y)?);
    let (left, top) = placed(recorded, area.monitor, from, ctx);
    let (right, bottom) = placed(recorded, area.monitor, to, ctx);
    Some((left, top, right, bottom))
}

/// The saved point nearest `(x, y)`, no further off than `within` pixels
/// either way, and how far. The Temporary program's are not saved ones.
pub(crate) fn nearest_point(
    library: &Library,
    (x, y): (i32, i32),
    within: i32,
    ctx: &PlaceCtx,
) -> Option<(EntityRef<kind::Point>, i32)> {
    let temporary = NameKey::of(sqyre_domain::TEMPORARY_PROGRAM);
    let programs = library.programs().iter();
    let points = programs
        .filter(|(name, _)| *name.key() != temporary)
        .flat_map(|(name, program)| {
            let held = program.coordinates.values();
            let points = held.flat_map(|coordinates| coordinates.points.entries());
            points.map(|(_, point, _)| EntityRef::<kind::Point>::new(name.as_str(), point.as_str()))
        });
    points
        .filter_map(|point| {
            let (px, py) = resolve_named_point(library, &point, ctx)?;
            let off = px.abs_diff(x).max(py.abs_diff(y));
            let off = i32::try_from(off).ok().filter(|off| *off <= within)?;
            Some((point, off))
        })
        .min_by_key(|(_, off)| *off)
}

/// The middle of `rect`.
pub(crate) fn centre(rect: DesktopRect) -> (i32, i32) {
    ((rect.x + rect.right()) / 2, (rect.y + rect.bottom()) / 2)
}

/// A search area's grid, where it is on the desktop.
pub(crate) struct PlacedGrid {
    edges: Edges,
    rows: i32,
    cols: i32,
}

/// A cell of a grid, 1-based: row and column.
type Cell = (i32, i32);

impl PlacedGrid {
    /// The whole area.
    pub(crate) fn whole(&self) -> DesktopRect {
        let (left, top, right, bottom) = self.edges;
        DesktopRect::from_corners(left, top, right, bottom)
    }

    /// The block of cells between two corner cells.
    pub(crate) fn rect(&self, from: Cell, to: Cell) -> Option<DesktopRect> {
        let (rows, cols) = (self.rows, self.cols);
        sqyre_domain::grid_cell_rect(self.edges, rows, cols, from.0, from.1, to.0, to.1)
            .map(|(left, top, right, bottom)| DesktopRect::from_corners(left, top, right, bottom))
    }

    /// The corner cells of a drag from `press` to `release`, which stops
    /// at the grid's edge; none when it began beside the grid.
    pub(crate) fn block(&self, press: (i32, i32), release: (i32, i32)) -> Option<(Cell, Cell)> {
        let cell = |(x, y)| cell_containing(self.edges, self.rows, self.cols, x, y);
        let from = cell(press)?;
        let (left, top, right, bottom) = self.edges;
        let within = (
            release.0.clamp(left, right - 1),
            release.1.clamp(top, bottom - 1),
        );
        Some((from, cell(within)?))
    }
}

/// The grid of the search area `r` names, as placed now; `None` where an
/// edge is a variable, or it is not there.
pub(crate) fn placed_grid(
    library: &Library,
    r: &EntityRef<kind::SearchArea>,
    ctx: &PlaceCtx,
) -> Option<PlacedGrid> {
    let program = library.program(r.program.key())?;
    for coords in program.recordings(ctx.primary) {
        if let Some(area) = coords.search_areas.get(r.name.key()) {
            return Some(PlacedGrid {
                edges: placed_area(coords, area, ctx)?,
                rows: i32::try_from(area.rows.get()).ok()?,
                cols: i32::try_from(area.cols.get()).ok()?,
            });
        }
    }
    None
}

/// Where a search area is on the desktop; `None` where an edge is a
/// variable, or it is not there.
pub(crate) fn area_rect(
    library: &Library,
    area: &EntityRef<kind::SearchArea>,
    ctx: &PlaceCtx,
) -> Option<DesktopRect> {
    Some(placed_grid(library, area, ctx)?.whole())
}
