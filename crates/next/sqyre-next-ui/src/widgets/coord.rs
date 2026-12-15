//! Coordinate drawing (I15's hand-written drawing views):
//! recorded-space canvases over a monitor rectangle — a search
//! area's rect dragged by its corners or body, a point placed by
//! click, and a cell selection painted over a grid (today's
//! collection cell picker semantics: left adds/unions, right
//! removes/subtracts). Today's editors drew over live captures;
//! these draw the recorded geometry the fields actually hold, so
//! they need no capture service. Widget drag state lives in
//! egui's memory under the canvas's `Id` (typed, by path) — the
//! one sanctioned use of temp memory (not app state).

use std::collections::HashMap;

use sqyre_next_domain::{kind, CellSelection, EntityName, NameKey, Point, ScalarValue, SearchArea};
use sqyre_next_theme::{Line, Radius, Size, Theme};

use super::drawn::{Pen, Points};
use super::image_view::fit_scale;
use crate::intent::Intent;
use crate::shell::to_egui_color;
use crate::view::{ShowCx, View};

/// One search area's recorded geometry, as the app derived it for
/// the walk's cell canvas: monitor pixels, the area rect
/// (left, top, right, bottom), its grid (rows, cols), and its
/// saved example image's bytes when one is on disk — the grid
/// paints over it (`data-editor-forms.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AreaGeometry {
    pub monitor_size: (u32, u32),
    pub rect: (i32, i32, i32, i32),
    pub grid: (u32, u32),
    pub image: Option<std::sync::Arc<Vec<u8>>>,
}

/// One point's recorded geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointGeometry {
    pub monitor_size: (u32, u32),
    pub point: (i32, i32),
}

/// Recorded coordinate geometry by (program, entity) name key,
/// derived by the app at commit and read by the walk (derived
/// data reaches the walk already made, I15).
#[derive(Clone, Debug, Default)]
pub struct CoordGeometries {
    areas: HashMap<(NameKey, NameKey), AreaGeometry>,
    points: HashMap<(NameKey, NameKey), PointGeometry>,
}

impl CoordGeometries {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert_area(
        &mut self,
        program: &EntityName<kind::Program>,
        area: &EntityName<kind::SearchArea>,
        geometry: AreaGeometry,
    ) {
        self.areas
            .insert((program.key().clone(), area.key().clone()), geometry);
    }

    pub fn insert_point(
        &mut self,
        program: &EntityName<kind::Program>,
        point: &EntityName<kind::Point>,
        geometry: PointGeometry,
    ) {
        self.points
            .insert((program.key().clone(), point.key().clone()), geometry);
    }

    pub(crate) fn area(&self, program: &NameKey, name: &NameKey) -> Option<&AreaGeometry> {
        self.areas.get(&(program.clone(), name.clone()))
    }

    pub(crate) fn point(&self, program: &NameKey, name: &NameKey) -> Option<&PointGeometry> {
        self.points.get(&(program.clone(), name.clone()))
    }
}

/// Recorded pixels → canvas points and back, for one monitor canvas.
struct CanvasMap {
    origin: egui::Pos2,
    scale: f32,
    monitor_w: f32,
    monitor_h: f32,
}

impl CanvasMap {
    fn to_canvas(&self, x: i32, y: i32) -> egui::Pos2 {
        egui::pos2(
            self.origin.x + x as f32 * self.scale,
            self.origin.y + y as f32 * self.scale,
        )
    }

    fn rect_canvas(&self, rect: (i32, i32, i32, i32)) -> egui::Rect {
        let (l, t, r, b) = rect;
        egui::Rect::from_min_max(self.to_canvas(l, t), self.to_canvas(r, b))
    }

    fn to_recorded(&self, pos: egui::Pos2) -> (i32, i32) {
        let x = ((pos.x - self.origin.x) / self.scale).round();
        let y = ((pos.y - self.origin.y) / self.scale).round();
        (
            x.clamp(0.0, self.monitor_w) as i32,
            y.clamp(0.0, self.monitor_h) as i32,
        )
    }
}

/// Allocate the monitor canvas, paint its background and outline,
/// and return the map plus the interaction response.
fn allocate_canvas(
    ui: &mut egui::Ui,
    theme: &Theme,
    monitor_size: (u32, u32),
) -> (CanvasMap, egui::Response) {
    let (mw, mh) = (monitor_size.0.max(1) as f32, monitor_size.1.max(1) as f32);
    let available = ui.available_width();
    let box_h = (available * mh / mw).clamp(Size::EditorMin.points(), 240.0);
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(available, box_h), egui::Sense::click_and_drag());
    let palette = theme.palette();
    let pen = Pen::new(ui.painter());
    pen.rect_filled(
        rect,
        Points::from(Radius::Sm),
        to_egui_color(palette.canvas),
    );
    let scale = fit_scale(mw, mh, rect.width(), rect.height());
    let origin = egui::pos2(
        rect.left() + (rect.width() - mw * scale) * 0.5,
        rect.top() + (rect.height() - mh * scale) * 0.5,
    );
    let content = egui::Rect::from_min_size(origin, egui::vec2(mw * scale, mh * scale));
    pen.rect_stroke(
        content,
        Points::measured(0.0),
        pen.stroke(Points::from(Line::Mark), to_egui_color(palette.info_line)),
        egui::StrokeKind::Inside,
    );
    (
        CanvasMap {
            origin,
            scale,
            monitor_w: mw,
            monitor_h: mh,
        },
        response,
    )
}

/// Typed widget state in egui's memory under the canvas `Id`:
/// the drag in flight (never app state).
#[expect(
    clippy::disallowed_methods,
    reason = "widget drag state by path lives in egui memory (widgets/ is a permitted site)"
)]
pub(crate) fn temp_state<S: Clone + Default + Send + Sync + 'static>(
    ctx: &egui::Context,
    id: egui::Id,
) -> S {
    ctx.data_mut(|d| d.get_temp::<S>(id)).unwrap_or_default()
}

#[expect(
    clippy::disallowed_methods,
    reason = "widget drag state by path lives in egui memory (widgets/ is a permitted site)"
)]
pub(crate) fn set_temp_state<S: Clone + Send + Sync + 'static>(
    ctx: &egui::Context,
    id: egui::Id,
    state: S,
) {
    ctx.data_mut(|d| d.insert_temp(id, state));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Grab {
    Move,
    /// Corner index: 0 TL, 1 TR, 2 BL, 3 BR.
    Corner(u8),
}

#[derive(Clone)]
struct RectDrag {
    grab: Grab,
    start_pos: egui::Pos2,
    start_rect: (i32, i32, i32, i32),
}

impl Default for RectDrag {
    fn default() -> Self {
        Self {
            grab: Grab::Move,
            start_pos: egui::Pos2::ZERO,
            start_rect: (0, 0, 0, 0),
        }
    }
}

fn corner_points(map: &CanvasMap, rect: (i32, i32, i32, i32)) -> [egui::Pos2; 4] {
    let (l, t, r, b) = rect;
    [
        map.to_canvas(l, t),
        map.to_canvas(r, t),
        map.to_canvas(l, b),
        map.to_canvas(r, b),
    ]
}

fn grab_at(map: &CanvasMap, rect: (i32, i32, i32, i32), pos: egui::Pos2) -> Option<Grab> {
    for (index, corner) in corner_points(map, rect).iter().enumerate() {
        if (pos - *corner).length() <= 10.0 {
            return Some(Grab::Corner(index as u8));
        }
    }
    map.rect_canvas(rect).contains(pos).then_some(Grab::Move)
}

fn dragged_rect(
    start: (i32, i32, i32, i32),
    grab: Grab,
    dx: i32,
    dy: i32,
    monitor_w: i32,
    monitor_h: i32,
) -> (i32, i32, i32, i32) {
    let (mut l, mut t, mut r, mut b) = start;
    match grab {
        Grab::Move => {
            let w = r - l;
            let h = b - t;
            l = (l + dx).clamp(0, (monitor_w - w).max(0));
            t = (t + dy).clamp(0, (monitor_h - h).max(0));
            r = l + w;
            b = t + h;
        }
        Grab::Corner(0) => {
            l = (l + dx).clamp(0, r - 1);
            t = (t + dy).clamp(0, b - 1);
        }
        Grab::Corner(1) => {
            r = (r + dx).clamp(l + 1, monitor_w);
            t = (t + dy).clamp(0, b - 1);
        }
        Grab::Corner(2) => {
            l = (l + dx).clamp(0, r - 1);
            b = (b + dy).clamp(t + 1, monitor_h);
        }
        Grab::Corner(_) => {
            r = (r + dx).clamp(l + 1, monitor_w);
            b = (b + dy).clamp(t + 1, monitor_h);
        }
    }
    (l, t, r, b)
}

fn paint_grid(
    pen: &Pen<'_>,
    theme: &Theme,
    map: &CanvasMap,
    rect: (i32, i32, i32, i32),
    grid: (u32, u32),
) {
    let (rows, cols) = (grid.0.max(1) as i32, grid.1.max(1) as i32);
    if rows == 1 && cols == 1 {
        return;
    }
    let (l, t, r, b) = rect;
    let stroke = pen.stroke(
        Points::from(Line::Hairline),
        to_egui_color(theme.palette().accent_line),
    );
    for i in 1..cols {
        let x = l + (r - l) * i / cols;
        pen.segment([map.to_canvas(x, t), map.to_canvas(x, b)], stroke);
    }
    for i in 1..rows {
        let y = t + (b - t) * i / rows;
        pen.segment([map.to_canvas(l, y), map.to_canvas(r, y)], stroke);
    }
}

fn cell_at(
    map: &CanvasMap,
    rect: (i32, i32, i32, i32),
    grid: (u32, u32),
    pos: egui::Pos2,
) -> Option<(i32, i32)> {
    let (l, t, r, b) = rect;
    let (rows, cols) = (grid.0.max(1) as i32, grid.1.max(1) as i32);
    if r <= l || b <= t {
        return None;
    }
    let (x, y) = map.to_recorded(pos);
    if x < l || x >= r || y < t || y >= b {
        return None;
    }
    let col = (x - l) * cols / (r - l) + 1;
    let row = (y - t) * rows / (b - t) + 1;
    Some((row.min(rows), col.min(cols)))
}

fn cell_rect_canvas(
    map: &CanvasMap,
    rect: (i32, i32, i32, i32),
    grid: (u32, u32),
    row: i32,
    col: i32,
) -> egui::Rect {
    let (l, t, r, b) = rect;
    let (rows, cols) = (grid.0.max(1) as i32, grid.1.max(1) as i32);
    let x0 = l + (r - l) * (col - 1) / cols;
    let x1 = l + (r - l) * col / cols;
    let y0 = t + (b - t) * (row - 1) / rows;
    let y1 = t + (b - t) * row / rows;
    map.rect_canvas((x0, y0, x1, y1))
}

#[derive(Clone)]
struct CellDrag {
    anchor: (i32, i32),
    add: bool,
    base: CellSelection,
}

impl Default for CellDrag {
    fn default() -> Self {
        Self {
            anchor: (1, 1),
            add: true,
            base: CellSelection::default(),
        }
    }
}

fn preview_selection(drag: &CellDrag, current: (i32, i32)) -> CellSelection {
    let mut sel = drag.base.clone();
    if drag.add {
        sel.union_rect(drag.anchor.0, drag.anchor.1, current.0, current.1);
    } else {
        sel.subtract_rect(drag.anchor.0, drag.anchor.1, current.0, current.1);
    }
    sel
}

/// What an area canvas needs beyond the rect it edits: the
/// monitor it sits on, its grid (rows, cols), optionally the
/// cell selection being picked (which fixes the rect), and the
/// saved example image the grid paints over.
pub(crate) struct AreaCanvas<'a> {
    pub monitor_size: (u32, u32),
    pub grid: (u32, u32),
    pub cells: Option<&'a mut CellSelection>,
    pub image: Option<&'a [u8]>,
}

/// The search-area canvas: the area rect over its monitor,
/// draggable by body or corners, its saved example image under
/// the grid when one is on disk. With `cells`, the rect is fixed
/// and primary/secondary drags select cells instead (today's
/// collection picker semantics). Returns whether anything changed.
pub(crate) fn area_canvas(
    ui: &mut egui::Ui,
    textures: &mut super::texture::TextureStore,
    theme: &Theme,
    rect: &mut (i32, i32, i32, i32),
    canvas: AreaCanvas<'_>,
    alt: &str,
) -> bool {
    let AreaCanvas {
        monitor_size,
        grid,
        cells,
        image,
    } = canvas;
    let (map, response) = allocate_canvas(ui, theme, monitor_size);
    let palette = theme.palette();
    let pen = Pen::new(ui.painter());
    let area_rect = map.rect_canvas(*rect);
    // The saved example image under the grid, else the wash.
    match image.and_then(|bytes| textures.bytes(ui.ctx(), "search-area", bytes)) {
        Some(tex) => pen.image(
            tex.id(),
            area_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        ),
        None => pen.rect_filled(
            area_rect,
            Points::measured(0.0),
            to_egui_color(palette.accent_wash),
        ),
    }
    pen.rect_stroke(
        area_rect,
        Points::measured(0.0),
        pen.stroke(Points::from(Line::Focus), to_egui_color(palette.accent)),
        egui::StrokeKind::Inside,
    );
    paint_grid(&pen, theme, &map, *rect, grid);
    let changed = match cells {
        Some(selection) => {
            let fill = to_egui_color(palette.accent_selected);
            let stroke = pen.stroke(Points::from(Line::Focus), to_egui_color(palette.accent));
            for (row, col) in selection.iter() {
                let cell = cell_rect_canvas(&map, *rect, grid, row, col);
                pen.rect_filled(cell, Points::measured(0.0), fill);
                // Each selected cell paints its own stroke
                // inside the cell (`data-editor-forms.md`).
                pen.rect_stroke(
                    cell,
                    Points::measured(0.0),
                    stroke,
                    egui::StrokeKind::Inside,
                );
            }
            update_cell_selection(ui, &response, &map, *rect, grid, selection)
        }
        None => {
            for corner in corner_points(&map, *rect) {
                let handle = egui::Rect::from_center_size(corner, egui::Vec2::splat(9.0));
                pen.rect_filled(handle, Points::measured(0.0), to_egui_color(palette.accent));
            }
            update_rect_drag(ui, &response, &map, rect, monitor_size)
        }
    };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, alt));
    changed
}

fn update_rect_drag(
    ui: &egui::Ui,
    response: &egui::Response,
    map: &CanvasMap,
    rect: &mut (i32, i32, i32, i32),
    monitor_size: (u32, u32),
) -> bool {
    let id = response.id;
    if response.drag_started() {
        // By the drag-started frame the pointer has already moved;
        // the press origin is where the grab began.
        let start = ui
            .input(|i| i.pointer.press_origin())
            .or_else(|| response.interact_pointer_pos());
        if let Some(start) = start {
            if let Some(grab) = grab_at(map, *rect, start) {
                set_temp_state(
                    ui.ctx(),
                    id,
                    RectDrag {
                        grab,
                        start_pos: start,
                        start_rect: *rect,
                    },
                );
            }
        }
    }
    if response.dragged() {
        let drag: RectDrag = temp_state(ui.ctx(), id);
        let Some(pos) = response.interact_pointer_pos() else {
            return false;
        };
        let dx = ((pos.x - drag.start_pos.x) / map.scale).round() as i32;
        let dy = ((pos.y - drag.start_pos.y) / map.scale).round() as i32;
        if dx == 0 && dy == 0 {
            return false;
        }
        let next = dragged_rect(
            drag.start_rect,
            drag.grab,
            dx,
            dy,
            monitor_size.0 as i32,
            monitor_size.1 as i32,
        );
        if next == *rect {
            return false;
        }
        *rect = next;
        return true;
    }
    false
}

fn update_cell_selection(
    ui: &egui::Ui,
    response: &egui::Response,
    map: &CanvasMap,
    rect: (i32, i32, i32, i32),
    grid: (u32, u32),
    selection: &mut CellSelection,
) -> bool {
    let before = selection.clone();
    let cell = response
        .interact_pointer_pos()
        .and_then(|pos| cell_at(map, rect, grid, pos));
    let id = response.id;
    if response.drag_started() {
        // Anchor at the press origin, not the already-moved pointer.
        let anchor = ui
            .input(|i| i.pointer.press_origin())
            .and_then(|pos| cell_at(map, rect, grid, pos))
            .or(cell);
        if let Some(anchor) = anchor {
            let add = !ui.input(|i| i.pointer.button_down(egui::PointerButton::Secondary));
            set_temp_state(
                ui.ctx(),
                id,
                CellDrag {
                    anchor,
                    add,
                    base: selection.clone(),
                },
            );
        }
    }
    if response.drag_started() || response.dragged() {
        if let (Some(current_cell), Some(drag)) = (cell, Some(temp_state::<CellDrag>(ui.ctx(), id)))
        {
            *selection = preview_selection(&drag, current_cell);
        }
    }
    if response.clicked() && !response.dragged() {
        if let Some((row, col)) = cell {
            selection.insert(row, col);
        }
    }
    if response.secondary_clicked() && !response.dragged() {
        if let Some((row, col)) = cell {
            selection.remove(row, col);
        }
    }
    *selection != before
}

/// The point canvas: a marker on the monitor, placed by click or drag.
pub(crate) fn point_canvas(
    ui: &mut egui::Ui,
    theme: &Theme,
    monitor_size: (u32, u32),
    point: &mut (i32, i32),
    alt: &str,
) -> bool {
    let (map, response) = allocate_canvas(ui, theme, monitor_size);
    let palette = theme.palette();
    let pen = Pen::new(ui.painter());
    let centre = map.to_canvas(point.0, point.1);
    let stroke = pen.stroke(Points::from(Line::Focus), to_egui_color(palette.accent));
    pen.circle_stroke(centre, Points::measured(6.0), stroke);
    pen.segment(
        [
            egui::pos2(centre.x - 10.0, centre.y),
            egui::pos2(centre.x + 10.0, centre.y),
        ],
        stroke,
    );
    pen.segment(
        [
            egui::pos2(centre.x, centre.y - 10.0),
            egui::pos2(centre.x, centre.y + 10.0),
        ],
        stroke,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, alt));
    if response.clicked() || response.dragged() {
        if let Some(pos) = response.interact_pointer_pos() {
            let next = map.to_recorded(pos);
            if next != *point {
                *point = next;
                return true;
            }
        }
    }
    false
}

fn literal_rect(area: &SearchArea) -> Option<(i32, i32, i32, i32)> {
    Some((
        area.left_x.as_literal_i32()?,
        area.top_y.as_literal_i32()?,
        area.right_x.as_literal_i32()?,
        area.bottom_y.as_literal_i32()?,
    ))
}

/// The search-area entity editor: its rect drawn on its monitor
/// (dragged by body or corners) over its saved example image
/// when one is on disk, numeric fields below.
pub struct SearchAreaEditor<'a> {
    pub area: &'a mut SearchArea,
    pub monitor_size: (u32, u32),
    pub image: Option<std::sync::Arc<Vec<u8>>>,
}

impl View for SearchAreaEditor<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        match literal_rect(self.area) {
            Some(mut rect) => {
                let grid = (self.area.rows.get(), self.area.cols.get());
                let image = self.image.clone();
                let changed = {
                    let (ui, _view_cx, _intents, theme, _place, textures) = cx.parts();
                    area_canvas(
                        ui,
                        textures,
                        theme,
                        &mut rect,
                        AreaCanvas {
                            monitor_size: self.monitor_size,
                            grid,
                            cells: None,
                            image: image.as_ref().map(|v| v.as_slice()),
                        },
                        "Search area",
                    )
                };
                if changed {
                    self.area.left_x = ScalarValue::Int(rect.0 as i64);
                    self.area.top_y = ScalarValue::Int(rect.1 as i64);
                    self.area.right_x = ScalarValue::Int(rect.2 as i64);
                    self.area.bottom_y = ScalarValue::Int(rect.3 as i64);
                    cx.intent(Intent::Edited(cx.path().clone()));
                }
            }
            None => {
                cx.text("Edges are expressions — edit them numerically below.");
            }
        }
        cx.form(self.area);
    }
}

/// The point entity editor: its marker on its monitor (click or
/// drag to place), numeric fields below.
pub struct PointEditor<'a> {
    pub point: &'a mut Point,
    pub monitor_size: (u32, u32),
}

impl View for PointEditor<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let theme: &Theme = cx.theme();
        match (self.point.x.as_literal_i32(), self.point.y.as_literal_i32()) {
            (Some(x), Some(y)) => {
                let mut at = (x, y);
                if point_canvas(cx.ui(), theme, self.monitor_size, &mut at, "Point") {
                    self.point.x = ScalarValue::Int(at.0 as i64);
                    self.point.y = ScalarValue::Int(at.1 as i64);
                    cx.intent(Intent::Edited(cx.path().clone()));
                }
            }
            _ => {
                cx.text("Coordinates are expressions — edit them numerically below.");
            }
        }
        cx.form(self.point);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragged_rect_moves_clamps_and_resizes() {
        // Move clamps inside the monitor, keeping size.
        assert_eq!(
            dragged_rect((10, 10, 60, 60), Grab::Move, 500, -50, 200, 100),
            (150, 0, 200, 50)
        );
        // Each corner keeps the opposite edges fixed and a 1px minimum.
        assert_eq!(
            dragged_rect((10, 10, 60, 60), Grab::Corner(0), 5, 5, 200, 100),
            (15, 15, 60, 60)
        );
        assert_eq!(
            dragged_rect((10, 10, 60, 60), Grab::Corner(3), 500, 500, 200, 100),
            (10, 10, 200, 100)
        );
        assert_eq!(
            dragged_rect((10, 10, 60, 60), Grab::Corner(3), -100, -100, 200, 100),
            (10, 10, 11, 11)
        );
    }

    #[test]
    fn geometries_key_by_name_key() {
        use sqyre_next_domain::{kind, EntityName};
        let mut geometries = CoordGeometries::new();
        geometries.insert_area(
            &EntityName::<kind::Program>::new("Game"),
            &EntityName::<kind::SearchArea>::new("Grid"),
            AreaGeometry {
                monitor_size: (200, 100),
                rect: (0, 0, 80, 60),
                grid: (3, 4),
                image: None,
            },
        );
        // A case-only twin spelling finds the same geometry.
        let found = geometries.area(
            &EntityName::<kind::Program>::new("game").key().clone(),
            &EntityName::<kind::SearchArea>::new("GRID").key().clone(),
        );
        assert!(found.is_some());
        assert!(geometries
            .area(
                &EntityName::<kind::Program>::new("Other").key().clone(),
                &EntityName::<kind::SearchArea>::new("Grid").key().clone(),
            )
            .is_none());
    }
}
