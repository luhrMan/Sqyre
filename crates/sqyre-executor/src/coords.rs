//! Points and search areas on the live desktop.
//!
//! A program records each point and search area per screen resolution, on a
//! monitor, at a display scale. A run reads the position recorded at the
//! primary monitor's resolution (else the first recorded), scales it by the
//! live display scale over the recorded one, and adds the monitor's origin.
//! A position that reads a `{variable}` already holds live screen pixels
//! (an Image Search's find), so it is neither scaled nor moved.

use sqyre_domain::{
    grid_cell_rect, kind, resolve_coordinate, AreaTarget, CellSelection, CoordEntity, CoordRef,
    Coordinates, Entities, EntityName, EntityRef, MonitorSlot, PathStep, PointTarget, Program,
    Resolution, ResolveError, ScalarValue, TrackError, VariableStore,
};
use sqyre_ports::{DesktopRect, Monitor, MonitorLayout};
use std::sync::Arc;
use thiserror::Error;

/// A rectangle's edges: left, top, right and bottom, in desktop pixels.
pub(crate) type Edges = (i32, i32, i32, i32);

/// Why a point or search area could not be placed on the desktop.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum CoordError {
    #[error("no {0} is chosen")]
    Unset(&'static str),
    #[error("the {0} is not a reference")]
    Malformed(&'static str),
    #[error("the variable {name} is not set")]
    UnsetVariable { name: EntityName<kind::Variable> },
    #[error("the variable {name} does not hold a {kind} reference")]
    NotARef {
        name: EntityName<kind::Variable>,
        kind: &'static str,
    },
    #[error("there is no program {program}")]
    NoProgram { program: EntityName<kind::Program> },
    #[error("{program} has no point {point}")]
    NoPoint {
        program: EntityName<kind::Program>,
        point: EntityName<kind::Point>,
    },
    #[error("{program} has no search area {area}")]
    NoArea {
        program: EntityName<kind::Program>,
        area: EntityName<kind::SearchArea>,
    },
    #[error("{program} has no atlas {atlas}")]
    NoAtlas {
        program: EntityName<kind::Program>,
        atlas: EntityName<kind::Atlas>,
    },
    #[error("{program} has no mouse path {path}")]
    NoPath {
        program: EntityName<kind::Program>,
        path: EntityName<kind::MousePath>,
    },
    #[error("the mouse path {path} has no steps to follow")]
    Track {
        path: EntityName<kind::MousePath>,
        #[source]
        source: TrackError,
    },
    #[error("monitor {slot} is not connected ({live} connected)")]
    NoMonitor { slot: u32, live: usize },
    #[error("the {field} does not resolve")]
    Value {
        field: &'static str,
        #[source]
        source: ResolveError,
    },
    #[error("the cells are outside {area}'s grid")]
    Cells { area: EntityName<kind::SearchArea> },
}

/// A search area placed on the desktop, with its grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Grid {
    pub(crate) edges: Edges,
    pub(crate) rows: i32,
    pub(crate) cols: i32,
}

impl Grid {
    /// The edges of the cells from (`r1`, `c1`) to (`r2`, `c2`), 1-based.
    pub(crate) fn cells(
        &self,
        area: &EntityName<kind::SearchArea>,
        (r1, c1, r2, c2): (i32, i32, i32, i32),
    ) -> Result<Edges, CoordError> {
        grid_cell_rect(self.edges, self.rows, self.cols, r1, c1, r2, c2)
            .ok_or_else(|| CoordError::Cells { area: area.clone() })
    }

    /// The edges of `selection`'s bounding block.
    pub(crate) fn selection(
        &self,
        area: &EntityName<kind::SearchArea>,
        selection: &CellSelection,
    ) -> Result<Edges, CoordError> {
        let range = selection
            .bounding_range()
            .ok_or_else(|| CoordError::Cells { area: area.clone() })?;
        self.cells(area, range)
    }
}

/// The desktop rectangle between `edges`.
pub(crate) fn rect(edges: Edges) -> DesktopRect {
    DesktopRect::from_corners(edges.0, edges.1, edges.2, edges.3)
}

pub(crate) fn center(edges: Edges) -> (i32, i32) {
    ((edges.0 + edges.2) / 2, (edges.1 + edges.3) / 2)
}

/// Places points and search areas over the live monitors.
pub(crate) struct Coords<'a> {
    programs: &'a Entities<kind::Program, Program>,
    monitors: Vec<Monitor>,
    resolution: Option<Resolution>,
    scale: f64,
}

impl<'a> Coords<'a> {
    pub(crate) fn new(
        programs: &'a Entities<kind::Program, Program>,
        layout: &dyn MonitorLayout,
    ) -> Self {
        Self {
            programs,
            monitors: layout.monitors(),
            resolution: layout.primary_resolution(),
            scale: layout.primary_scale().filter(|s| *s > 0.0).unwrap_or(1.0),
        }
    }

    pub(crate) fn programs(&self) -> &'a Entities<kind::Program, Program> {
        self.programs
    }

    /// The target a `{variable}` reference names now.
    pub(crate) fn target<K: CoordEntity>(
        r: &CoordRef<K>,
        vars: &VariableStore,
        noun: &'static str,
    ) -> Result<K::Target, CoordError> {
        match r {
            CoordRef::Entity(target) => Ok(target.clone()),
            CoordRef::Unset => Err(CoordError::Unset(noun)),
            CoordRef::Malformed(_) => Err(CoordError::Malformed(noun)),
            CoordRef::Var(name) => {
                let value = vars
                    .get(name.key())
                    .ok_or_else(|| CoordError::UnsetVariable { name: name.clone() })?;
                match CoordRef::<K>::parse(&value.as_display()) {
                    CoordRef::Entity(target) => Ok(target),
                    _ => Err(CoordError::NotARef {
                        name: name.clone(),
                        kind: noun,
                    }),
                }
            }
        }
    }

    fn program(&self, program: &EntityName<kind::Program>) -> Result<&'a Program, CoordError> {
        self.programs
            .get(program.key())
            .ok_or_else(|| CoordError::NoProgram {
                program: program.clone(),
            })
    }

    fn origin(&self, slot: MonitorSlot) -> Result<(i32, i32), CoordError> {
        Monitor::origin(&self.monitors, slot).ok_or(CoordError::NoMonitor {
            slot: slot.get(),
            live: self.monitors.len(),
        })
    }

    /// Pixels recorded in `recorded` on `slot`, on the live desktop.
    fn place(
        &self,
        recorded: &Coordinates,
        slot: MonitorSlot,
        at: (i32, i32),
    ) -> Result<(i32, i32), CoordError> {
        Ok(recorded.on_desktop(at, self.scale, self.origin(slot)?))
    }

    pub(crate) fn point(
        &self,
        r: &CoordRef<kind::Point>,
        vars: &VariableStore,
    ) -> Result<(i32, i32), CoordError> {
        match Self::target(r, vars, "point")? {
            PointTarget::Point(point) => self.named_point(&point, vars),
            PointTarget::Cell { area, cells } => {
                let grid = self.grid(&area, vars)?;
                let edges = if cells.is_filled_rect() {
                    grid.selection(&area.name, &cells)?
                } else {
                    let first = cells.iter().next().ok_or_else(|| CoordError::Cells {
                        area: area.name.clone(),
                    })?;
                    grid.cells(&area.name, (first.0, first.1, first.0, first.1))?
                };
                Ok(center(edges))
            }
        }
    }

    /// The steps of the mouse path `r` names.
    pub(crate) fn steps(
        &self,
        r: &EntityRef<kind::MousePath>,
    ) -> Result<Arc<[PathStep]>, CoordError> {
        let program = self.program(&r.program)?;
        let path = program
            .mouse_paths
            .get(r.name.key())
            .ok_or_else(|| CoordError::NoPath {
                program: r.program.clone(),
                path: r.name.clone(),
            })?;
        path.track.clone().map_err(|source| CoordError::Track {
            path: r.name.clone(),
            source,
        })
    }

    fn named_point(
        &self,
        r: &EntityRef<kind::Point>,
        vars: &VariableStore,
    ) -> Result<(i32, i32), CoordError> {
        let program = self.program(&r.program)?;
        let (coords, point) = program
            .recordings(self.resolution)
            .find_map(|c| Some((c, c.points.get(r.name.key())?)))
            .ok_or_else(|| CoordError::NoPoint {
                program: r.program.clone(),
                point: r.name.clone(),
            })?;
        let x = value("point's X", &point.x, vars)?;
        let y = value("point's Y", &point.y, vars)?;
        if live(&[&point.x, &point.y]) {
            return Ok((x, y));
        }
        self.place(coords, point.monitor, (x, y))
    }

    /// The whole search area `r` names, with its grid.
    pub(crate) fn grid(
        &self,
        r: &EntityRef<kind::SearchArea>,
        vars: &VariableStore,
    ) -> Result<Grid, CoordError> {
        let program = self.program(&r.program)?;
        let (coords, area) = program
            .recordings(self.resolution)
            .find_map(|c| Some((c, c.search_areas.get(r.name.key())?)))
            .ok_or_else(|| CoordError::NoArea {
                program: r.program.clone(),
                area: r.name.clone(),
            })?;
        let left = value("search area's left", &area.left_x, vars)?;
        let top = value("search area's top", &area.top_y, vars)?;
        let right = value("search area's right", &area.right_x, vars)?;
        let bottom = value("search area's bottom", &area.bottom_y, vars)?;
        let edges = if live(&[&area.left_x, &area.top_y, &area.right_x, &area.bottom_y]) {
            (left, top, right, bottom)
        } else {
            let (l, t) = self.place(coords, area.monitor, (left, top))?;
            let (r, b) = self.place(coords, area.monitor, (right, bottom))?;
            (l, t, r, b)
        };
        Ok(Grid {
            edges,
            rows: area.rows.get() as i32,
            cols: area.cols.get() as i32,
        })
    }

    /// The edges of the area, or of its selected cells' block.
    pub(crate) fn area(
        &self,
        target: &AreaTarget,
        vars: &VariableStore,
    ) -> Result<Edges, CoordError> {
        let grid = self.grid(&target.area, vars)?;
        match &target.cells {
            None => Ok(grid.edges),
            Some(cells) => grid.selection(&target.area.name, cells),
        }
    }
}

fn value(field: &'static str, v: &ScalarValue, vars: &VariableStore) -> Result<i32, CoordError> {
    resolve_coordinate(v, vars).map_err(|source| CoordError::Value { field, source })
}

/// Whether any of `values` reads a variable: live screen pixels.
fn live(values: &[&ScalarValue]) -> bool {
    values
        .iter()
        .any(|v| matches!(v, ScalarValue::String(s) if sqyre_domain::text_has_var_ref(s)))
}

#[cfg(test)]
mod tests;
