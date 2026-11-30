//! Pure atlas layout: Collections placed by screen bounds, neighbors by geometry.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};

/// One Collection member of an atlas, with resolved pixel bounds and grid size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasNode {
    pub collection: String,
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

/// Axis-aligned union of cells in a grid over `bounds` (left, top, right, bottom).
/// Cells are 1-based inclusive `(r1,c1)-(r2,c2)`. `rows`/`cols` are the full grid.
pub fn grid_cell_rect(
    bounds: (i32, i32, i32, i32),
    rows: i32,
    cols: i32,
    r1: i32,
    c1: i32,
    r2: i32,
    c2: i32,
) -> Option<(i32, i32, i32, i32)> {
    if rows < 1 || cols < 1 {
        return None;
    }
    let (r1, r2) = if r1 <= r2 { (r1, r2) } else { (r2, r1) };
    let (c1, c2) = if c1 <= c2 { (c1, c2) } else { (c2, c1) };
    if r1 < 1 || c1 < 1 || r2 > rows || c2 > cols {
        return None;
    }
    let (left_x, top_y, right_x, bottom_y) = bounds;
    let width = right_x - left_x;
    let height = bottom_y - top_y;
    if width <= 0 || height <= 0 {
        return None;
    }
    Some((
        left_x + (c1 - 1) * width / cols,
        top_y + (r1 - 1) * height / rows,
        left_x + c2 * width / cols,
        top_y + r2 * height / rows,
    ))
}

/// 1-based cell containing screen pixel `(x, y)`.
///
/// Cell edges match [`grid_cell_rect`]: each cell is half-open `[start, end)`
/// on both axes, and `end` of the grid is the bounds' right/bottom.
pub fn cell_containing(
    bounds: (i32, i32, i32, i32),
    rows: i32,
    cols: i32,
    x: i32,
    y: i32,
) -> Option<(i32, i32)> {
    if rows < 1 || cols < 1 {
        return None;
    }
    let (left, top, right, bottom) = bounds;
    let col = axis_index(left, right, cols, x)?;
    let row = axis_index(top, bottom, rows, y)?;
    Some((row, col))
}

fn axis_index(origin: i32, end: i32, n: i32, pos: i32) -> Option<i32> {
    let span = end - origin;
    if span <= 0 || pos < origin || pos >= end {
        return None;
    }
    let mut start = origin;
    for i in 1..=n {
        let stop = origin + i * span / n;
        if pos >= start && pos < stop {
            return Some(i);
        }
        start = stop;
    }
    None
}

/// One sliding footprint placement inside a collection grid selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GridPlacement {
    /// Pixel union of the covered cells `(left, top, right, bottom)`.
    pub rect: (i32, i32, i32, i32),
    /// Inclusive 1-based cell range covered by this footprint.
    pub r1: i32,
    pub c1: i32,
    pub r2: i32,
    pub c2: i32,
}

impl GridPlacement {
    /// Every cell `(row, col)` covered by this footprint.
    pub fn cells(self) -> impl Iterator<Item = (i32, i32)> {
        let r1 = self.r1;
        let r2 = self.r2;
        let c1 = self.c1;
        let c2 = self.c2;
        (r1..=r2).flat_map(move |r| (c1..=c2).map(move |c| (r, c)))
    }

    /// True when any covered cell is already claimed.
    pub fn overlaps_occupied(self, occupied: &HashSet<(i32, i32)>) -> bool {
        self.cells().any(|cell| occupied.contains(&cell))
    }

    /// Mark every covered cell as claimed.
    pub fn claim_into(self, occupied: &mut HashSet<(i32, i32)>) {
        occupied.extend(self.cells());
    }
}

/// Selected collection cells, 1-based `(row, col)`.
///
/// A filled block encodes as `r1,c1-r2,c2`. Any other set encodes as sorted
/// cells joined by `+` (`1,1+1,3+2,2`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CellSelection {
    cells: BTreeSet<(i32, i32)>,
}

impl CellSelection {
    /// Every cell in the inclusive rectangle. Corners are normalized.
    /// Coordinates below 1 are skipped.
    pub fn from_range(r1: i32, c1: i32, r2: i32, c2: i32) -> Self {
        let mut cells = Self::default();
        cells.union_rect(r1, c1, r2, c2);
        cells
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// Row-major `(row, col)`.
    pub fn iter(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.cells.iter().copied()
    }

    pub fn contains(&self, row: i32, col: i32) -> bool {
        self.cells.contains(&(row, col))
    }

    pub fn insert(&mut self, row: i32, col: i32) {
        if row >= 1 && col >= 1 {
            self.cells.insert((row, col));
        }
    }

    pub fn remove(&mut self, row: i32, col: i32) {
        self.cells.remove(&(row, col));
    }

    /// Add every cell of the inclusive rectangle.
    pub fn union_rect(&mut self, r1: i32, c1: i32, r2: i32, c2: i32) {
        let (r1, c1, r2, c2) = normalize_cell_rect(r1, c1, r2, c2);
        if r2 < 1 || c2 < 1 {
            return;
        }
        let r1 = r1.max(1);
        let c1 = c1.max(1);
        for row in r1..=r2 {
            for col in c1..=c2 {
                self.cells.insert((row, col));
            }
        }
    }

    /// Remove every cell of the inclusive rectangle.
    pub fn subtract_rect(&mut self, r1: i32, c1: i32, r2: i32, c2: i32) {
        let (r1, c1, r2, c2) = normalize_cell_rect(r1, c1, r2, c2);
        self.cells
            .retain(|&(row, col)| row < r1 || row > r2 || col < c1 || col > c2);
    }

    /// Inclusive corners of the smallest rectangle that contains every cell.
    pub fn bounding_range(&self) -> Option<(i32, i32, i32, i32)> {
        let mut iter = self.cells.iter().copied();
        let (row, col) = iter.next()?;
        let (mut r1, mut c1, mut r2, mut c2) = (row, col, row, col);
        for (row, col) in iter {
            r1 = r1.min(row);
            c1 = c1.min(col);
            r2 = r2.max(row);
            c2 = c2.max(col);
        }
        Some((r1, c1, r2, c2))
    }

    /// True when every cell inside [`Self::bounding_range`] is selected.
    pub fn is_filled_rect(&self) -> bool {
        let Some((r1, c1, r2, c2)) = self.bounding_range() else {
            return false;
        };
        let rows = i64::from(r2 - r1 + 1);
        let cols = i64::from(c2 - c1 + 1);
        self.cells.len() as i64 == rows * cols
    }

    /// Wire suffix without the leading `@`. Empty when the set is empty.
    pub fn encode_suffix(&self) -> String {
        let Some((r1, c1, r2, c2)) = self.bounding_range() else {
            return String::new();
        };
        if self.is_filled_rect() {
            return format!("{r1},{c1}-{r2},{c2}");
        }
        self.cells
            .iter()
            .map(|(row, col)| format!("{row},{col}"))
            .collect::<Vec<_>>()
            .join("+")
    }

    /// Parse a suffix written by [`Self::encode_suffix`].
    ///
    /// `r1,c1-r2,c2` is a filled block. `r,c+r,c` is an explicit cell list.
    /// Non-positive coordinates and empty `+` pieces fail the parse.
    pub fn parse_suffix(suffix: &str) -> Option<Self> {
        let suffix = suffix.trim();
        if suffix.is_empty() {
            return None;
        }
        if suffix.contains('+') {
            let mut cells = Self::default();
            for piece in suffix.split('+') {
                let (row, col) = parse_cell_pair(piece)?;
                cells.insert(row, col);
            }
            Some(cells)
        } else {
            let (start, end) = suffix.split_once('-')?;
            let (r1, c1) = parse_cell_pair(start)?;
            let (r2, c2) = parse_cell_pair(end)?;
            Some(Self::from_range(r1, c1, r2, c2))
        }
    }
}

fn normalize_cell_rect(r1: i32, c1: i32, r2: i32, c2: i32) -> (i32, i32, i32, i32) {
    let (r1, r2) = if r1 <= r2 { (r1, r2) } else { (r2, r1) };
    let (c1, c2) = if c1 <= c2 { (c1, c2) } else { (c2, c1) };
    (r1, c1, r2, c2)
}

fn parse_cell_pair(s: &str) -> Option<(i32, i32)> {
    let (row, col) = s.split_once(',')?;
    let row: i32 = row.trim().parse().ok()?;
    let col: i32 = col.trim().parse().ok()?;
    if row < 1 || col < 1 {
        None
    } else {
        Some((row, col))
    }
}

/// Slide an `item` rows×cols footprint through selected cells.
///
/// Each placement is the pixel union of that many cells. The origin steps by
/// one selected cell, and the footprint is kept only when every covered cell
/// is selected. `item` below 1 is treated as 1. `grid` is `(rows, cols)`.
pub fn grid_item_placements(
    bounds: (i32, i32, i32, i32),
    grid: (i32, i32),
    selection: &CellSelection,
    item: (i32, i32),
) -> Vec<GridPlacement> {
    let (grid_rows, grid_cols) = grid;
    let item_rows = item.0.max(1);
    let item_cols = item.1.max(1);
    let mut out = Vec::new();
    for (row, col) in selection.iter() {
        let r2 = row + item_rows - 1;
        let c2 = col + item_cols - 1;
        let covered = (row..=r2).all(|r| (col..=c2).all(|c| selection.contains(r, c)));
        if !covered {
            continue;
        }
        if let Some(rect) = grid_cell_rect(bounds, grid_rows, grid_cols, row, col, r2, c2) {
            out.push(GridPlacement {
                rect,
                r1: row,
                c1: col,
                r2,
                c2,
            });
        }
    }
    out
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

    /// Index of the node named `collection`, if present.
    pub fn find_collection(&self, collection: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.collection == collection)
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
    /// geometrically adjacent member. When no neighbor exists, wraps or clamps
    /// within the current collection per `wrap`.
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

    fn node(name: &str, bounds: (i32, i32, i32, i32), rows: i32, cols: i32) -> AtlasNode {
        AtlasNode {
            collection: name.into(),
            bounds,
            rows,
            cols,
        }
    }

    #[test]
    fn grid_cell_rect_2x2() {
        assert_eq!(
            grid_cell_rect((0, 0, 100, 100), 2, 2, 1, 1, 1, 1),
            Some((0, 0, 50, 50))
        );
        assert_eq!(
            grid_cell_rect((0, 0, 100, 100), 2, 2, 1, 2, 2, 2),
            Some((50, 0, 100, 100))
        );
        assert_eq!(
            grid_cell_rect((0, 0, 100, 100), 2, 2, 1, 1, 2, 2),
            Some((0, 0, 100, 100))
        );
        assert!(grid_cell_rect((0, 0, 100, 100), 2, 2, 1, 1, 3, 1).is_none());
        assert_eq!(cell_containing((0, 0, 40, 40), 2, 2, 5, 5), Some((1, 1)));
        assert_eq!(cell_containing((0, 0, 40, 40), 2, 2, 25, 5), Some((1, 2)));
        assert_eq!(cell_containing((0, 0, 40, 40), 2, 2, 39, 39), Some((2, 2)));
        assert_eq!(cell_containing((0, 0, 40, 40), 2, 2, 40, 5), None);
    }

    #[test]
    fn grid_item_placements_slide_by_cell() {
        let bounds = (0, 0, 40, 40);
        let sel = CellSelection::from_range(1, 1, 2, 2);
        assert_eq!(grid_item_placements(bounds, (2, 2), &sel, (1, 1)).len(), 4);
        assert_eq!(
            grid_item_placements(bounds, (2, 2), &sel, (2, 2)),
            vec![GridPlacement {
                rect: (0, 0, 40, 40),
                r1: 1,
                c1: 1,
                r2: 2,
                c2: 2,
            }]
        );
        assert_eq!(
            grid_item_placements(bounds, (2, 2), &sel, (2, 1)),
            vec![
                GridPlacement {
                    rect: (0, 0, 20, 40),
                    r1: 1,
                    c1: 1,
                    r2: 2,
                    c2: 1,
                },
                GridPlacement {
                    rect: (20, 0, 40, 40),
                    r1: 1,
                    c1: 2,
                    r2: 2,
                    c2: 2,
                },
            ]
        );
        assert!(grid_item_placements(bounds, (2, 2), &sel, (3, 1)).is_empty());
        assert_eq!(grid_item_placements(bounds, (2, 2), &sel, (0, 0)).len(), 4);
        let one = grid_item_placements(bounds, (2, 2), &sel, (1, 1))[0];
        assert_eq!(one.cells().collect::<Vec<_>>(), vec![(1, 1)]);
        let mut occupied = HashSet::from([(1, 1)]);
        assert!(one.overlaps_occupied(&occupied));
        one.claim_into(&mut occupied);
        assert_eq!(occupied.len(), 1);
    }

    #[test]
    fn grid_item_placements_skip_unselected_cells() {
        let bounds = (0, 0, 40, 40);
        let sel = CellSelection::parse_suffix("1,1+2,2").unwrap();
        assert!(grid_item_placements(bounds, (2, 2), &sel, (2, 2)).is_empty());
        let placed = grid_item_placements(bounds, (2, 2), &sel, (1, 1));
        assert_eq!(placed.len(), 2);
        assert_eq!((placed[0].r1, placed[0].c1), (1, 1));
        assert_eq!((placed[1].r1, placed[1].c1), (2, 2));
    }

    #[test]
    fn cell_selection_suffix_roundtrip() {
        let filled = CellSelection::parse_suffix("2,3-1,1").unwrap();
        assert!(filled.is_filled_rect());
        assert_eq!(filled.bounding_range(), Some((1, 1, 2, 3)));
        assert_eq!(filled.encode_suffix(), "1,1-2,3");
        assert_eq!(filled.len(), 6);

        let sparse = CellSelection::parse_suffix("2,2+1,1+1,1").unwrap();
        assert!(!sparse.is_filled_rect());
        assert_eq!(sparse.encode_suffix(), "1,1+2,2");
        let wide = CellSelection::parse_suffix("1,3+2,1").unwrap();
        assert_eq!(wide.bounding_range(), Some((1, 1, 2, 3)));
        assert!(sparse.contains(1, 1));
        assert!(sparse.contains(2, 2));

        let mut edited = sparse.clone();
        edited.union_rect(1, 2, 2, 1);
        assert!(edited.is_filled_rect());
        edited.subtract_rect(2, 2, 2, 2);
        assert!(!edited.contains(2, 2));
        assert!(edited.contains(1, 1));

        assert!(CellSelection::parse_suffix("0,1-1,1").is_none());
        assert!(CellSelection::parse_suffix("1,1+").is_none());
        assert!(CellSelection::parse_suffix("1,1-2,2+3,3").is_none());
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
