//! Pure atlas layout: search areas and points placed by screen bounds.

use crate::grid::grid_cell_rect;
use crate::AtlasTarget;
use thiserror::Error;

/// One atlas member with resolved pixel bounds and grid size.
///
/// Points use a 1×1 grid and a 1px rect `(x, y, x+1, y+1)` so neighbor
/// overlap stays strict (`a0 < b1 && b0 < a1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtlasNode {
    pub member: AtlasTarget,
    /// Inclusive screen rect `(left, top, right, bottom)`.
    pub bounds: (i32, i32, i32, i32),
    pub rows: i32,
    pub cols: i32,
}

/// Catalog-free atlas geometry used by the executor and editor preview.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AtlasLayout {
    nodes: Vec<AtlasNode>,
}

/// Current cell within an [`AtlasLayout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasPos {
    pub node: usize,
    /// 1-based row.
    pub row: i32,
    /// 1-based column.
    pub col: i32,
}

/// Cardinal navigation direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavDir {
    Up,
    Down,
    Left,
    Right,
}

/// Allowed perpendicular overlap slack when judging edge clearance (pixels).
const EDGE_SLACK: i32 = 4;

/// Why one atlas member could not become an [`AtlasNode`]; `E` is the
/// error the caller's `lookup` and `resolve_bounds` give, kept as the source.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AtlasMemberFault<E: std::error::Error + 'static> {
    #[error("lookup {member}: {source}")]
    Lookup {
        member: AtlasTarget,
        #[source]
        source: E,
    },
    #[error("invalid grid {rows}x{cols} for {member}")]
    BadGrid {
        member: AtlasTarget,
        rows: i32,
        cols: i32,
    },
    #[error("resolve bounds for {member}: {source}")]
    Bounds {
        member: AtlasTarget,
        #[source]
        source: E,
    },
}

impl<E: std::error::Error + 'static> AtlasMemberFault<E> {
    pub fn member(&self) -> &AtlasTarget {
        match self {
            Self::Lookup { member, .. }
            | Self::BadGrid { member, .. }
            | Self::Bounds { member, .. } => member,
        }
    }

    pub fn name(&self) -> &str {
        self.member().name()
    }
}

/// Resolve each member into an [`AtlasNode`].
///
/// `lookup` returns `(rows, cols)` for a search area, or `(1, 1)` for a point.
/// `resolve_bounds` returns the member's pixel rect. A failure is recorded and
/// the remaining members still run.
pub fn assemble_atlas_nodes<E: std::error::Error + 'static>(
    members: &[AtlasTarget],
    lookup: impl Fn(&AtlasTarget) -> Result<(i32, i32), E>,
    resolve_bounds: impl Fn(&AtlasTarget) -> Result<(i32, i32, i32, i32), E>,
) -> (Vec<AtlasNode>, Vec<AtlasMemberFault<E>>) {
    let mut nodes = Vec::with_capacity(members.len());
    let mut faults = Vec::new();
    for member in members {
        let (rows, cols) = match lookup(member) {
            Ok(grid) => grid,
            Err(source) => {
                faults.push(AtlasMemberFault::Lookup {
                    member: member.clone(),
                    source,
                });
                continue;
            }
        };
        if rows < 1 || cols < 1 {
            faults.push(AtlasMemberFault::BadGrid {
                member: member.clone(),
                rows,
                cols,
            });
            continue;
        }
        match resolve_bounds(member) {
            Ok(bounds) => nodes.push(AtlasNode {
                member: member.clone(),
                bounds,
                rows,
                cols,
            }),
            Err(source) => faults.push(AtlasMemberFault::Bounds {
                member: member.clone(),
                source,
            }),
        }
    }
    (nodes, faults)
}

impl AtlasLayout {
    pub fn new(nodes: Vec<AtlasNode>) -> Self {
        Self { nodes }
    }

    pub fn nodes(&self) -> &[AtlasNode] {
        &self.nodes
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Index of the first node with this name, if present.
    ///
    /// Start input is a name. When a point and a search area share it, the
    /// earlier member wins.
    pub fn find_name(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.member.name() == name)
    }

    /// Index of the node with this id, if present.
    pub fn find_member(&self, id: &AtlasTarget) -> Option<usize> {
        self.nodes.iter().position(|n| &n.member == id)
    }

    /// Pixel rect of a single cell (1-based). Returns `None` when out of range.
    pub fn cell_rect(&self, pos: AtlasPos) -> Option<(i32, i32, i32, i32)> {
        let node = self.nodes.get(pos.node)?;
        grid_cell_rect(
            node.bounds,
            node.rows,
            node.cols,
            pos.row,
            pos.col,
            pos.row,
            pos.col,
        )
    }

    /// Center of a cell, or `None` when out of range.
    pub fn cell_center(&self, pos: AtlasPos) -> Option<(i32, i32)> {
        let (lx, ty, rx, by) = self.cell_rect(pos)?;
        Some(((lx + rx) / 2, (ty + by) / 2))
    }

    /// Move one step in `dir`. Stays in-grid when possible; otherwise hops to a
    /// geometrically adjacent member. A 1×1 area or point leaves the member
    /// immediately. When no neighbor exists, wraps or clamps within the
    /// current member per `wrap`.
    pub fn step(&self, pos: AtlasPos, dir: NavDir, wrap: bool) -> AtlasPos {
        let Some(node) = self.nodes.get(pos.node) else {
            return pos;
        };
        let (next_row, next_col) = match dir {
            NavDir::Up => (pos.row - 1, pos.col),
            NavDir::Down => (pos.row + 1, pos.col),
            NavDir::Left => (pos.row, pos.col - 1),
            NavDir::Right => (pos.row, pos.col + 1),
        };
        if next_row >= 1 && next_row <= node.rows && next_col >= 1 && next_col <= node.cols {
            return AtlasPos {
                node: pos.node,
                row: next_row,
                col: next_col,
            };
        }
        if let Some(hop) = self.find_neighbor(pos, dir) {
            return hop;
        }
        let (row, col) = match dir {
            NavDir::Up => {
                if wrap {
                    (node.rows, pos.col)
                } else {
                    (1, pos.col)
                }
            }
            NavDir::Down => {
                if wrap {
                    (1, pos.col)
                } else {
                    (node.rows, pos.col)
                }
            }
            NavDir::Left => {
                if wrap {
                    (pos.row, node.cols)
                } else {
                    (pos.row, 1)
                }
            }
            NavDir::Right => {
                if wrap {
                    (pos.row, 1)
                } else {
                    (pos.row, node.cols)
                }
            }
        };
        AtlasPos {
            node: pos.node,
            row: row.clamp(1, node.rows.max(1)),
            col: col.clamp(1, node.cols.max(1)),
        }
    }

    /// Derived neighbor for each cardinal direction from `from`, if any.
    pub fn neighbor_links(&self, from: usize) -> Vec<(NavDir, usize)> {
        let dirs = [NavDir::Up, NavDir::Down, NavDir::Left, NavDir::Right];
        let Some(node) = self.nodes.get(from) else {
            return Vec::new();
        };
        // Probe from the center cell so perpendicular alignment is stable.
        let probe = AtlasPos {
            node: from,
            row: ((node.rows + 1) / 2).max(1),
            col: ((node.cols + 1) / 2).max(1),
        };
        dirs.into_iter()
            .filter_map(|dir| {
                let hop = self.find_neighbor(probe, dir)?;
                Some((dir, hop.node))
            })
            .collect()
    }

    fn find_neighbor(&self, pos: AtlasPos, dir: NavDir) -> Option<AtlasPos> {
        let cur = self.nodes.get(pos.node)?;
        let (cl, ct, cr, cb) = cur.bounds;
        let cx = (cl + cr) / 2;
        let cy = (ct + cb) / 2;
        let exit_center = self.cell_center(pos).unwrap_or((cx, cy));

        let mut best: Option<(i32, i32, usize)> = None; // (gap, perp_dist, idx)
        for (i, cand) in self.nodes.iter().enumerate() {
            if i == pos.node {
                continue;
            }
            let (nl, nt, nr, nb) = cand.bounds;
            let nx = (nl + nr) / 2;
            let ny = (nt + nb) / 2;

            let (beyond, gap, perp_overlap, perp_dist) = match dir {
                NavDir::Right => {
                    let beyond = nx > cx;
                    let gap = nl - cr;
                    let overlap = spans_overlap(ct, cb, nt, nb);
                    let perp = (ny - cy).abs();
                    (beyond, gap, overlap, perp)
                }
                NavDir::Left => {
                    let beyond = nx < cx;
                    let gap = cl - nr;
                    let overlap = spans_overlap(ct, cb, nt, nb);
                    let perp = (ny - cy).abs();
                    (beyond, gap, overlap, perp)
                }
                NavDir::Down => {
                    let beyond = ny > cy;
                    let gap = nt - cb;
                    let overlap = spans_overlap(cl, cr, nl, nr);
                    let perp = (nx - cx).abs();
                    (beyond, gap, overlap, perp)
                }
                NavDir::Up => {
                    let beyond = ny < cy;
                    let gap = ct - nb;
                    let overlap = spans_overlap(cl, cr, nl, nr);
                    let perp = (nx - cx).abs();
                    (beyond, gap, overlap, perp)
                }
            };
            if !beyond || !perp_overlap {
                continue;
            }
            // Near edge must clear the current far edge (allow small overlap slack).
            if gap < -EDGE_SLACK {
                continue;
            }
            let rank = (gap.max(0), perp_dist, i);
            match best {
                None => best = Some(rank),
                Some(prev) if rank < prev => best = Some(rank),
                _ => {}
            }
        }

        let (_, _, idx) = best?;
        let entry = self.entry_cell(idx, dir, exit_center)?;
        Some(entry)
    }

    fn entry_cell(
        &self,
        node_idx: usize,
        dir: NavDir,
        exit_center: (i32, i32),
    ) -> Option<AtlasPos> {
        let node = self.nodes.get(node_idx)?;
        if node.rows < 1 || node.cols < 1 {
            return None;
        }
        let (edge_row, edge_col_fixed) = match dir {
            // Entering from the left (we moved right) → left edge.
            NavDir::Right => (None, Some(1)),
            NavDir::Left => (None, Some(node.cols)),
            NavDir::Down => (Some(1), None),
            NavDir::Up => (Some(node.rows), None),
        };

        let mut best: Option<(i32, AtlasPos)> = None;
        match (edge_row, edge_col_fixed) {
            (None, Some(col)) => {
                for row in 1..=node.rows {
                    let p = AtlasPos {
                        node: node_idx,
                        row,
                        col,
                    };
                    let Some((cx, cy)) = self.cell_center(p) else {
                        continue;
                    };
                    let dist = (cy - exit_center.1).abs() + (cx - exit_center.0).abs() / 4;
                    if best.map(|(d, _)| dist < d).unwrap_or(true) {
                        best = Some((dist, p));
                    }
                }
            }
            (Some(row), None) => {
                for col in 1..=node.cols {
                    let p = AtlasPos {
                        node: node_idx,
                        row,
                        col,
                    };
                    let Some((cx, cy)) = self.cell_center(p) else {
                        continue;
                    };
                    let dist = (cx - exit_center.0).abs() + (cy - exit_center.1).abs() / 4;
                    if best.map(|(d, _)| dist < d).unwrap_or(true) {
                        best = Some((dist, p));
                    }
                }
            }
            _ => return None,
        }
        best.map(|(_, p)| p)
    }
}

fn spans_overlap(a0: i32, a1: i32, b0: i32, b1: i32) -> bool {
    a0 < b1 && b0 < a1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assemble_keeps_good_members_and_records_faults() {
        let members = vec![
            AtlasTarget::SearchArea(crate::EntityName::new("Ok")),
            AtlasTarget::SearchArea(crate::EntityName::new("Bad")),
            AtlasTarget::Point(crate::EntityName::new("Miss")),
            AtlasTarget::SearchArea(crate::EntityName::new("Area")),
        ];
        let (nodes, faults) = assemble_atlas_nodes(
            &members,
            |member| match member.name() {
                "Ok" | "Area" => Ok((2, 3)),
                "Bad" => Ok((0, 2)),
                _ => Err(Fault::Missing),
            },
            |member| {
                if member.name() == "Area" {
                    Err(Fault::NoArea)
                } else {
                    Ok((0, 0, 10, 10))
                }
            },
        );
        assert_eq!(nodes.len(), 1);
        assert_eq!(
            nodes[0].member,
            AtlasTarget::SearchArea(crate::EntityName::new("Ok"))
        );
        assert_eq!(nodes[0].bounds, (0, 0, 10, 10));
        assert_eq!(nodes[0].rows, 2);
        assert_eq!(nodes[0].cols, 3);
        assert!(matches!(
            &faults[0],
            AtlasMemberFault::BadGrid {
                member,
                rows: 0,
                cols: 2,
            } if member.name() == "Bad"
        ));
        assert!(matches!(
            &faults[1],
            AtlasMemberFault::Lookup { member, source: Fault::Missing }
                if matches!(member, AtlasTarget::Point(name) if name.as_str() == "Miss")
        ));
        assert!(matches!(
            &faults[2],
            AtlasMemberFault::Bounds { member, source: Fault::NoArea }
                if member.name() == "Area"
        ));
        let source = std::error::Error::source(&faults[2]).map(ToString::to_string);
        assert_eq!(source.as_deref(), Some("no area"));
    }

    /// A caller's resolve error, kept as each fault's source.
    #[derive(Debug, PartialEq, Error)]
    enum Fault {
        #[error("missing")]
        Missing,
        #[error("no area")]
        NoArea,
    }

    #[test]
    fn one_by_one_and_point_step_to_a_neighbor() {
        let layout = AtlasLayout::new(vec![
            node("Cell", (0, 0, 10, 10), 1, 1),
            AtlasNode {
                member: AtlasTarget::Point(crate::EntityName::new("Mark")),
                bounds: (20, 0, 21, 10),
                rows: 1,
                cols: 1,
            },
        ]);
        let hop = layout.step(
            AtlasPos {
                node: 0,
                row: 1,
                col: 1,
            },
            NavDir::Right,
            false,
        );
        assert_eq!(hop.node, 1);
        assert!(matches!(
            layout.nodes()[hop.node].member,
            AtlasTarget::Point(_)
        ));
    }

    fn node(name: &str, bounds: (i32, i32, i32, i32), rows: i32, cols: i32) -> AtlasNode {
        AtlasNode {
            member: AtlasTarget::SearchArea(crate::EntityName::new(name)),
            bounds,
            rows,
            cols,
        }
    }

    #[test]
    fn in_grid_step() {
        let layout = AtlasLayout::new(vec![node("A", (0, 0, 100, 100), 3, 3)]);
        let start = AtlasPos {
            node: 0,
            row: 2,
            col: 2,
        };
        assert_eq!(
            layout.step(start, NavDir::Up, false),
            AtlasPos {
                node: 0,
                row: 1,
                col: 2
            }
        );
        assert_eq!(
            layout.step(start, NavDir::Right, false),
            AtlasPos {
                node: 0,
                row: 2,
                col: 3
            }
        );
    }

    #[test]
    fn wrap_and_clamp_at_edge_without_neighbor() {
        let layout = AtlasLayout::new(vec![node("A", (0, 0, 100, 100), 2, 2)]);
        let top_left = AtlasPos {
            node: 0,
            row: 1,
            col: 1,
        };
        assert_eq!(
            layout.step(top_left, NavDir::Up, true),
            AtlasPos {
                node: 0,
                row: 2,
                col: 1
            }
        );
        assert_eq!(
            layout.step(top_left, NavDir::Up, false),
            AtlasPos {
                node: 0,
                row: 1,
                col: 1
            }
        );
        assert_eq!(
            layout.step(top_left, NavDir::Left, true),
            AtlasPos {
                node: 0,
                row: 1,
                col: 2
            }
        );
        assert_eq!(
            layout.step(top_left, NavDir::Left, false),
            AtlasPos {
                node: 0,
                row: 1,
                col: 1
            }
        );
    }

    #[test]
    fn cross_edge_equal_rows() {
        // A left of B, same vertical span, both 3x2.
        let layout = AtlasLayout::new(vec![
            node("A", (0, 0, 100, 90), 3, 2),
            node("B", (120, 0, 220, 90), 3, 2),
        ]);
        let from = AtlasPos {
            node: 0,
            row: 2,
            col: 2,
        };
        let hop = layout.step(from, NavDir::Right, false);
        assert_eq!(hop.node, 1);
        assert_eq!(hop.col, 1);
        assert_eq!(hop.row, 2);

        let back = layout.step(hop, NavDir::Left, false);
        assert_eq!(back.node, 0);
        assert_eq!(back.col, 2);
        assert_eq!(back.row, 2);
    }

    #[test]
    fn cross_edge_mismatched_row_counts() {
        // 4-row bag → 3-row equip: entry row chosen by nearest pixel center.
        let layout = AtlasLayout::new(vec![
            node("Bag", (0, 0, 100, 120), 4, 2),
            node("Equip", (120, 0, 200, 120), 3, 2),
        ]);
        // Leaving bag row 1 (center y ≈ 15) should land near equip row 1 (center y ≈ 20).
        let from_r1 = AtlasPos {
            node: 0,
            row: 1,
            col: 2,
        };
        let hop = layout.step(from_r1, NavDir::Right, false);
        assert_eq!(hop.node, 1);
        assert_eq!(hop.col, 1);
        assert_eq!(hop.row, 1);

        // Leaving bag row 4 (center y ≈ 105) → equip row 3 (center y ≈ 100).
        let from_r4 = AtlasPos {
            node: 0,
            row: 4,
            col: 2,
        };
        let hop = layout.step(from_r4, NavDir::Right, false);
        assert_eq!(hop.node, 1);
        assert_eq!(hop.row, 3);
    }

    #[test]
    fn diagonal_member_rejected() {
        // B is to the right but vertically disjoint from A.
        let layout = AtlasLayout::new(vec![
            node("A", (0, 0, 100, 50), 2, 2),
            node("B", (120, 80, 220, 130), 2, 2),
        ]);
        let from = AtlasPos {
            node: 0,
            row: 1,
            col: 2,
        };
        // No neighbor → clamp at right edge.
        let stay = layout.step(from, NavDir::Right, false);
        assert_eq!(
            stay,
            AtlasPos {
                node: 0,
                row: 1,
                col: 2
            }
        );
    }

    #[test]
    fn neighbor_links_report_derived_edges() {
        let layout = AtlasLayout::new(vec![
            node("A", (0, 0, 100, 100), 2, 2),
            node("B", (120, 0, 220, 100), 2, 2),
            node("C", (0, 120, 100, 220), 2, 2),
        ]);
        let links = layout.neighbor_links(0);
        assert!(links.contains(&(NavDir::Right, 1)));
        assert!(links.contains(&(NavDir::Down, 2)));
        assert!(!links.iter().any(|(d, _)| *d == NavDir::Left));
        assert!(!links.iter().any(|(d, _)| *d == NavDir::Up));
    }
}
