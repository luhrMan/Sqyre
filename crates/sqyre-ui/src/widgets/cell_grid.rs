//! A rows × cols grid laid over a rect: collection cells, search-area grids.

use egui::{Pos2, Rect, Vec2};

/// `rows` × `cols` equal cells over `rect`; rows and cols are at least 1 and
/// cells are addressed 1-based as `(row, col)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CellGrid {
    rect: Rect,
    rows: i32,
    cols: i32,
}

impl CellGrid {
    pub(crate) fn new(rect: Rect, rows: i32, cols: i32) -> Self {
        Self {
            rect,
            rows: rows.max(1),
            cols: cols.max(1),
        }
    }

    fn cell_size(&self) -> Vec2 {
        self.rect.size() / Vec2::new(self.cols as f32, self.rows as f32)
    }

    /// Screen rect of cell `(row, col)`.
    pub(crate) fn cell_rect(&self, row: i32, col: i32) -> Rect {
        let size = self.cell_size();
        let min = self.rect.min + Vec2::new((col - 1) as f32, (row - 1) as f32) * size;
        Rect::from_min_size(min, size)
    }

    /// Cell `(row, col)` under `pos`, or `None` outside the grid.
    pub(crate) fn cell_at(&self, pos: Pos2) -> Option<(i32, i32)> {
        if !self.rect.contains(pos) {
            return None;
        }
        let at = (pos - self.rect.min) / self.cell_size();
        let row = (at.y.floor() as i32 + 1).clamp(1, self.rows);
        let col = (at.x.floor() as i32 + 1).clamp(1, self.cols);
        Some((row, col))
    }

    /// Interior row and column lines, then the frame stroked outside `rect`
    /// (so the grid never covers the pixels it outlines).
    pub(crate) fn paint_lines(&self, painter: &egui::Painter, stroke: egui::Stroke) {
        let size = self.cell_size();
        for row in 1..self.rows {
            let y = self.rect.top() + size.y * row as f32;
            painter.hline(self.rect.x_range(), y, stroke);
        }
        for col in 1..self.cols {
            let x = self.rect.left() + size.x * col as f32;
            painter.vline(x, self.rect.y_range(), stroke);
        }
        painter.rect_stroke(self.rect, 0.0, stroke, egui::StrokeKind::Outside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> CellGrid {
        // 3 rows × 4 cols of 25×20 cells from (10, 10).
        CellGrid::new(
            Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(100.0, 60.0)),
            3,
            4,
        )
    }

    #[test]
    fn cell_rects_tile_the_grid_one_based() {
        let g = grid();
        assert_eq!(
            g.cell_rect(1, 1),
            Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(25.0, 20.0))
        );
        assert_eq!(
            g.cell_rect(3, 4),
            Rect::from_min_size(egui::pos2(85.0, 50.0), egui::vec2(25.0, 20.0))
        );
    }

    #[test]
    fn cell_at_finds_the_cell_and_ignores_outside() {
        let g = grid();
        assert_eq!(g.cell_at(egui::pos2(11.0, 11.0)), Some((1, 1)));
        assert_eq!(g.cell_at(egui::pos2(60.0, 35.0)), Some((2, 3)));
        assert_eq!(g.cell_at(egui::pos2(110.0, 70.0)), Some((3, 4)), "far edge");
        assert_eq!(g.cell_at(egui::pos2(5.0, 35.0)), None);
        for (row, col) in [(1, 1), (2, 3), (3, 4)] {
            assert_eq!(g.cell_at(g.cell_rect(row, col).center()), Some((row, col)));
        }
    }

    #[test]
    fn zero_rows_or_cols_is_one_cell() {
        let g = CellGrid::new(
            Rect::from_min_size(Pos2::ZERO, egui::vec2(40.0, 40.0)),
            0,
            -2,
        );
        assert_eq!(
            g.cell_rect(1, 1),
            Rect::from_min_size(Pos2::ZERO, egui::vec2(40.0, 40.0))
        );
        assert_eq!(g.cell_at(egui::pos2(39.0, 39.0)), Some((1, 1)));
    }

    #[test]
    fn paint_lines_draws_interior_lines_and_an_outside_frame() {
        let ctx = egui::Context::default();
        let stroke = egui::Stroke::new(1.0, egui::Color32::RED);
        let shapes = crate::widgets::test_util::paint(&ctx, egui::RawInput::default(), |ui| {
            grid().paint_lines(ui.painter(), stroke);
        });
        let lines = shapes
            .iter()
            .filter(|c| matches!(c.shape, egui::Shape::LineSegment { .. }))
            .count();
        assert_eq!(lines, 2 + 3, "rows-1 plus cols-1 interior lines");
        let frame = shapes.iter().any(|c| {
            matches!(&c.shape, egui::Shape::Rect(r)
                if r.stroke == stroke && r.stroke_kind == egui::StrokeKind::Outside)
        });
        assert!(frame, "frame stroked outside the grid");
    }
}
