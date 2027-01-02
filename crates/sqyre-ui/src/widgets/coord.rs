//! Coordinate drawing (I15's hand-written drawing views):
//! recorded-space canvases over a monitor rectangle — a search
//! area's rect dragged by its corners or body, a point placed by
//! click, and a cell selection painted over a grid (today's
//! collection cell picker semantics: left adds/unions, right
//! removes/subtracts). A place is drawn close up, over the
//! screen as the app last looked at it ([`MonitorLook`]): the
//! canvas asks for a look, the app takes it. The drag in flight is
//! widget state ([`super::temp`]).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sqyre_domain::{
    cell_containing, grid_cell_rect, kind, CellSelection, EntityName, MonitorSlot, NameKey,
    PathStep, Point, ScalarValue, SearchArea,
};
use sqyre_ports::ImageBuf;
use sqyre_theme::{Blink, Line, Marker, Picture, Radius, Theme};

use super::button::{preview_buttons, PreviewButton};
use super::drawn::{Pen, Points};
use super::icon::glyph;
use super::image_view::{fit_scale, full_uv, paint_border, Edge};
use super::temp::{set_temp_state, temp_state};
use crate::intent::Intent;
use crate::shell::to_egui_color;
use crate::view::{FrameCx, Rest, ShowCx, View};

/// `(left, top, right, bottom)` in recorded pixels.
pub(super) type Edges = (i32, i32, i32, i32);

/// The least room shown on each side of a place, and the least
/// a close-up shows across, in recorded pixels.
const CLOSE_UP_MARGIN: i64 = 48;
const CLOSE_UP_MIN: i64 = 320;

/// What a look at one monitor came to.
#[derive(Clone, Debug, Default)]
pub struct MonitorLook {
    /// The last picture taken, kept while another is.
    pub picture: Option<MonitorPicture>,
    /// Why the last look gave none.
    pub error: Option<String>,
}

impl MonitorLook {
    /// Whether it is still to come to something.
    pub(super) fn under_way(&self) -> bool {
        self.picture.is_none() && self.error.is_none()
    }
}

/// One monitor's screen.
#[derive(Clone, Debug)]
pub struct MonitorPicture {
    /// Its own for every picture: the texture is kept by it.
    pub id: u64,
    pub image: ImageBuf,
    /// The display scale (DPI / 96) it was taken at.
    pub scale: f64,
}

impl MonitorPicture {
    /// The recorded pixels it covers, for places recorded at `scale`.
    fn covers(&self, scale: f64) -> egui::Vec2 {
        let whole = |scale: f64| if scale > 0.0 { scale } else { 1.0 };
        let factor = (whole(scale) / whole(self.scale)) as f32;
        egui::vec2(self.image.width() as f32, self.image.height() as f32) * factor
    }
}

/// The monitor a place was recorded on, its pixels, and the display
/// scale it was recorded at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecordedOn {
    pub monitor: MonitorSlot,
    pub monitor_size: (u32, u32),
    pub scale: f64,
}

/// One search area's recorded geometry, as the app derived it for
/// the walk's cell canvas: where it was recorded, the area rect
/// (left, top, right, bottom), its grid (rows, cols), and its
/// saved example image's bytes when one is on disk — the grid
/// paints over it (`data-editor-forms.md`).
#[derive(Clone, Debug, PartialEq)]
pub struct AreaGeometry {
    pub on: RecordedOn,
    pub rect: (i32, i32, i32, i32),
    pub grid: (u32, u32),
    pub image: Option<std::sync::Arc<[u8]>>,
}

/// One point's recorded geometry: where it was recorded, and the point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointGeometry {
    pub on: RecordedOn,
    pub point: (i32, i32),
}

/// Recorded coordinate geometry by (program, entity) name key,
/// derived by the app at commit and read by the walk (derived
/// data reaches the walk already made, I15).
#[derive(Clone, Debug, Default)]
pub struct CoordGeometries {
    areas: HashMap<(NameKey, NameKey), AreaGeometry>,
    points: HashMap<(NameKey, NameKey), PointGeometry>,
    paths: HashMap<(NameKey, NameKey), Arc<[PathStep]>>,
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

    pub fn insert_path(
        &mut self,
        program: &EntityName<kind::Program>,
        path: &EntityName<kind::MousePath>,
        steps: Arc<[PathStep]>,
    ) {
        self.paths
            .insert((program.key().clone(), path.key().clone()), steps);
    }

    pub(crate) fn path(&self, program: &NameKey, name: &NameKey) -> Option<&Arc<[PathStep]>> {
        self.paths.get(&(program.clone(), name.clone()))
    }

    pub(crate) fn area(&self, program: &NameKey, name: &NameKey) -> Option<&AreaGeometry> {
        self.areas.get(&(program.clone(), name.clone()))
    }

    pub(crate) fn point(&self, program: &NameKey, name: &NameKey) -> Option<&PointGeometry> {
        self.points.get(&(program.clone(), name.clone()))
    }
}

/// Recorded pixels → canvas points and back, for one monitor canvas.
pub(super) struct CanvasMap {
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

/// `from..to` with room on both sides, kept on a monitor `across`
/// pixels long as far as it fits there.
fn with_room(from: i32, to: i32, across: u32) -> (i32, i32) {
    let (from, to) = (i64::from(from.min(to)), i64::from(from.max(to)));
    let across = i64::from(across.max(1));
    let size = to - from;
    let wanted = (size + 2 * CLOSE_UP_MARGIN.max(size / 4))
        .max(CLOSE_UP_MIN)
        .min(across);
    let start = (from + (size - wanted) / 2).clamp(0, across - wanted);
    // An area may reach past its monitor; all of it shows anyway.
    let edge = |at: i64| i32::try_from(at).unwrap_or(i32::MAX);
    (edge(start.min(from)), edge((start + wanted).max(to)))
}

/// The part of the monitor shown around `rect`.
pub(super) fn close_up(rect: Edges, monitor_size: (u32, u32)) -> Edges {
    let (left, right) = with_room(rect.0, rect.2, monitor_size.0);
    let (top, bottom) = with_room(rect.1, rect.3, monitor_size.1);
    (left, top, right, bottom)
}

/// How large the part `shown` of a monitor is, at least one pixel.
pub(super) fn size_of(shown: Edges) -> egui::Vec2 {
    egui::vec2(
        (shown.2 as f32 - shown.0 as f32).max(1.0),
        (shown.3 as f32 - shown.1 as f32).max(1.0),
    )
}

/// A close-up ready to draw a place on: `painter` is clipped to the
/// part of the monitor shown.
struct CloseUp {
    map: CanvasMap,
    response: egui::Response,
    painter: egui::Painter,
    /// What shows of it, inside its border.
    picture: egui::Rect,
}

/// Allocate a canvas showing the monitor close up around `place`, and
/// paint the last look at it, when there is one.
fn show_close_up(
    ui: &mut egui::Ui,
    textures: &mut super::texture::TextureStore,
    theme: &Theme,
    place: Edges,
    on: RecordedOn,
    screen: Option<&MonitorPicture>,
) -> CloseUp {
    // The view stands still under a drag, and follows the place after it.
    let id = ui.next_auto_id();
    let shown_id = id.with("close-up");
    let held =
        temp_state::<Option<Edges>>(ui.ctx(), shown_id).filter(|_| ui.ctx().is_being_dragged(id));
    let shown = held.unwrap_or_else(|| close_up(place, on.monitor_size));
    set_temp_state(ui.ctx(), shown_id, Some(shown));

    let size = size_of(shown);
    let available = ui.available_width();
    let box_h = Picture::Form.height(available * size.y / size.x);
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(available, box_h), egui::Sense::click_and_drag());
    let (map, painter, picture) = paint_close_up(ui, textures, theme, rect, shown, on, screen);
    CloseUp {
        map,
        response,
        painter,
        picture,
    }
}

/// Whether the marker of `place` on canvas `id` shows now: it blinks, from
/// when the canvas opens or the place changes. `cx` hears since when.
pub(super) fn marker_shows(ctx: &egui::Context, cx: &FrameCx, id: egui::Id, place: Edges) -> bool {
    let id = id.with("blink");
    let pass = ctx.cumulative_pass_nr();
    let (painted, blink, began) = temp_state::<(u64, Blink<Edges>, Option<Instant>)>(ctx, id);
    // A canvas that was away opens with its marker showing.
    let there = pass <= painted + 1;
    let mut blink = if there { blink } else { Blink::default() };
    let now = Duration::from_secs_f64(ctx.input(|i| i.time).max(0.0));
    let before = blink.since();
    let (shows, left) = blink.at(now, place);
    let began = began
        .filter(|_| blink.since() == before)
        .unwrap_or_else(|| {
            // The app hears of it when it is next polled.
            crate::Repaint::Tick.apply(ctx);
            Instant::now()
        });
    cx.marker_blinks(began);
    set_temp_state(ctx, id, (pass, blink, Some(began)));
    crate::Repaint::At(left).apply(ctx);
    shows
}

/// Paint the part `shown` of a monitor in `rect`, with the last look at
/// it, when there is one: where its pixels are, a painter clipped to
/// them, and what shows inside the border.
pub(super) fn paint_close_up(
    ui: &egui::Ui,
    textures: &mut super::texture::TextureStore,
    theme: &Theme,
    rect: egui::Rect,
    shown: Edges,
    on: RecordedOn,
    screen: Option<&MonitorPicture>,
) -> (CanvasMap, egui::Painter, egui::Rect) {
    let size = size_of(shown);
    Pen::new(ui.painter()).rect_filled(
        rect,
        Points::from(Radius::Sm),
        to_egui_color(theme.palette().canvas),
    );
    let scale = fit_scale(size.x, size.y, rect.width(), rect.height());
    let content = egui::Rect::from_center_size(rect.center(), size * scale);
    let map = CanvasMap {
        origin: content.min - egui::vec2(shown.0 as f32, shown.1 as f32) * scale,
        scale,
        monitor_w: on.monitor_size.0.max(1) as f32,
        monitor_h: on.monitor_size.1.max(1) as f32,
    };
    let painter = ui
        .painter()
        .with_clip_rect(content.intersect(ui.clip_rect()));
    let pen = Pen::new(&painter);
    if let Some(screen) = screen {
        let tex = textures.picture(ui.ctx(), screen.id, &screen.image);
        let covered = egui::Rect::from_min_size(map.origin, screen.covers(on.scale) * scale);
        pen.image(tex.id(), covered, full_uv(), egui::Color32::WHITE);
    }
    paint_monitor(&pen, theme, &map);
    let pen = Pen::new(ui.painter());
    let picture = paint_border(&pen, textures, theme, Edge::Checkered, rect, content);
    (map, painter, picture)
}

/// The app's look at `monitor`, asked for while there is none, as there is
/// none while a run has the screen.
pub(super) fn look_at(rest: &mut Rest<'_>, monitor: MonitorSlot) -> Option<MonitorLook> {
    let look = rest.cx.monitor_look(monitor);
    if look.is_none() {
        rest.intents.push(Intent::Look(monitor));
    }
    look
}

/// The buttons over the canvas `under`, whose `picture` it takes another
/// look at: before that one, `pick`, which picks the canvas's cells on
/// the desktop instead.
fn canvas_buttons(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    monitor: MonitorSlot,
    under: egui::Id,
    picture: egui::Rect,
    pick: Option<Intent>,
) {
    let pick = pick.map(|intent| PreviewButton {
        glyph: glyph::MAP_PIN,
        label: "Pick cells on screen".to_string(),
        intent,
    });
    let again = PreviewButton {
        glyph: glyph::ARROW_CLOCKWISE,
        label: "Look at the screen again".to_string(),
        intent: Intent::Look(monitor),
    };
    let buttons = [pick, Some(again)];
    preview_buttons(ui, rest.theme, under, picture, rest.intents, buttons);
}

/// That the first look is under way, or why the last gave no picture:
/// nothing when there is neither.
fn look_said(cx: &mut ShowCx<'_>, look: Option<&MonitorLook>) {
    let under_way = look.is_some_and(MonitorLook::under_way);
    let error = look.and_then(|look| look.error.as_ref());
    if !under_way && error.is_none() {
        return;
    }
    cx.horizontal(|cx| {
        if under_way {
            cx.loading("Looking at the screen…");
        }
        if let Some(error) = error {
            cx.text(error);
        }
    });
}

/// Outline the monitor, where its edges show.
fn paint_monitor(pen: &Pen<'_>, theme: &Theme, map: &CanvasMap) {
    let size = egui::vec2(map.monitor_w, map.monitor_h) * map.scale;
    pen.rect_stroke(
        egui::Rect::from_min_size(map.origin, size),
        Points::ZERO,
        pen.stroke(
            Points::from(Line::Mark),
            to_egui_color(theme.palette().info_line),
        ),
        egui::StrokeKind::Inside,
    );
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
    let reach = Marker::HandleReach.points();
    for (index, corner) in corner_points(map, rect).iter().enumerate() {
        if (pos - *corner).length() <= reach {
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
    let (rows, cols) = (grid.0.max(1) as i32, grid.1.max(1) as i32);
    let (x, y) = map.to_recorded(pos);
    cell_containing(rect, rows, cols, x, y)
}

/// Where a cell is on the canvas; `None` when the grid has no such
/// cell (a reference may keep cells its area's grid no longer has).
fn cell_rect_canvas(
    map: &CanvasMap,
    rect: Edges,
    grid: (u32, u32),
    row: i32,
    col: i32,
) -> Option<egui::Rect> {
    let rows = i32::try_from(grid.0.max(1)).ok()?;
    let cols = i32::try_from(grid.1.max(1)).ok()?;
    let cell = grid_cell_rect(rect, rows, cols, row, col, row, col)?;
    Some(map.rect_canvas(cell))
}

#[derive(Clone)]
struct CellDrag {
    anchor: (i32, i32),
    add: bool,
    base: CellSelection,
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

/// What an area canvas needs beyond the rect it edits: where it was
/// recorded, its grid (rows, cols), optionally the cell selection
/// being picked (which fixes the rect), and the saved example image
/// the grid paints over.
pub(crate) struct AreaCanvas<'a> {
    pub on: RecordedOn,
    pub grid: (u32, u32),
    pub cells: Option<&'a mut CellSelection>,
    pub image: Option<&'a [u8]>,
    /// What picks the cells on the desktop, where that can be done.
    pub pick: Option<Intent>,
}

/// The search-area canvas over a look at its monitor, which it asks
/// for while there is none, with the button for another over its corner.
/// Returns whether anything changed.
pub(crate) fn area_preview(
    cx: &mut ShowCx<'_>,
    rect: &mut Edges,
    canvas: AreaCanvas<'_>,
    alt: &str,
) -> bool {
    let monitor = canvas.on.monitor;
    let (rows, cols) = canvas.grid;
    let within = |cell: i32, count: u32| u32::try_from(cell).is_ok_and(|cell| cell <= count.max(1));
    let strays = canvas.cells.as_ref().is_some_and(|cells| {
        cells
            .iter()
            .any(|(row, col)| !within(row, rows) || !within(col, cols))
    });
    let (ui, mut rest) = cx.split();
    let look = look_at(&mut rest, monitor);
    let changed = area_canvas(
        ui,
        &mut rest,
        rect,
        canvas,
        look.as_ref().and_then(|look| look.picture.as_ref()),
        alt,
    );
    look_said(cx, look.as_ref());
    if strays {
        cx.text(&format!(
            "Some selected cells are outside this search area's {rows} × {cols} grid"
        ));
    }
    changed
}

/// A search area to paint: its edges, its grid (rows, cols), the cells
/// selected in it, and its saved example image.
pub(super) struct AreaDrawn<'a> {
    pub(super) rect: Edges,
    pub(super) grid: (u32, u32),
    pub(super) cells: Option<&'a CellSelection>,
    pub(super) image: Option<&'a egui::TextureHandle>,
    /// Whether its box shows: it blinks.
    pub(super) boxed: bool,
}

/// Paint `area` over a close-up, which has a picture of the screen or
/// not (`screen`).
pub(super) fn paint_area(
    painter: &egui::Painter,
    theme: &Theme,
    map: &CanvasMap,
    area: &AreaDrawn<'_>,
    screen: bool,
) {
    let palette = theme.palette();
    let pen = Pen::new(painter);
    let area_rect = map.rect_canvas(area.rect);
    // The saved example image under the grid, else a wash where
    // there is no screen to see either.
    match area.image {
        Some(tex) => pen.image(tex.id(), area_rect, full_uv(), egui::Color32::WHITE),
        None if !screen => {
            pen.rect_filled(area_rect, Points::ZERO, to_egui_color(palette.accent_wash))
        }
        None => {}
    }
    let stroke = pen.stroke(Points::from(Line::Hairline), to_egui_color(palette.accent));
    let outline = |rect| {
        pen.rect_stroke(rect, Points::ZERO, stroke, egui::StrokeKind::Inside);
    };
    if area.boxed {
        outline(area_rect);
    }
    paint_grid(&pen, theme, map, area.rect, area.grid);
    let cells = area.cells.into_iter().flat_map(CellSelection::iter);
    let cells =
        cells.filter_map(|(row, col)| cell_rect_canvas(map, area.rect, area.grid, row, col));
    for cell in cells {
        let fill = to_egui_color(palette.accent_selected);
        pen.rect_filled(cell, Points::ZERO, fill);
        // Each selected cell paints its own stroke
        // inside the cell (`data-editor-forms.md`).
        outline(cell);
    }
}

/// The search-area canvas: the area rect close up on its monitor,
/// draggable by body or corners, its saved example image under
/// the grid when one is on disk. With `cells`, the rect is fixed
/// and primary/secondary drags select cells instead (today's
/// collection picker semantics). Returns whether anything changed.
fn area_canvas(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    rect: &mut Edges,
    canvas: AreaCanvas<'_>,
    screen: Option<&MonitorPicture>,
    alt: &str,
) -> bool {
    let AreaCanvas {
        on,
        grid,
        cells,
        image,
        pick,
    } = canvas;
    let theme = rest.theme;
    let CloseUp {
        map,
        response,
        painter,
        picture,
    } = show_close_up(ui, rest.textures, theme, *rect, on, screen);
    let image = image.and_then(|bytes| rest.textures.bytes(ui.ctx(), "search-area", bytes));
    let drawn = AreaDrawn {
        rect: *rect,
        grid,
        cells: cells.as_deref(),
        image: image.as_ref(),
        boxed: marker_shows(ui.ctx(), rest.cx, response.id, *rect),
    };
    paint_area(&painter, theme, &map, &drawn, screen.is_some());
    let changed = match cells {
        Some(selection) => update_cell_selection(ui, &response, &map, *rect, grid, selection),
        None => {
            let pen = Pen::new(&painter);
            let accent = to_egui_color(theme.palette().accent);
            let side = egui::Vec2::splat(Marker::Handle.points());
            for corner in corner_points(&map, *rect) {
                let handle = egui::Rect::from_center_size(corner, side);
                pen.rect_filled(handle, Points::ZERO, accent);
            }
            update_rect_drag(ui, &response, &map, rect, on.monitor_size)
        }
    };
    super::labeled(&response, egui::Role::Label, true, alt);
    canvas_buttons(ui, rest, on.monitor, response.id, picture, pick);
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
        // A drag from beside the area holds nothing.
        let drag = start.and_then(|start| {
            Some(RectDrag {
                grab: grab_at(map, *rect, start)?,
                start_pos: start,
                start_rect: *rect,
            })
        });
        set_temp_state(ui.ctx(), id, drag);
    }
    if response.dragged() {
        let drag = temp_state::<Option<RectDrag>>(ui.ctx(), id);
        let (Some(drag), Some(pos)) = (drag, response.interact_pointer_pos()) else {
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
            .or_else(|| response.interact_pointer_pos())
            .and_then(|pos| cell_at(map, rect, grid, pos));
        let add = !ui.input(|i| i.pointer.button_down(egui::PointerButton::Secondary));
        // A drag from beside the grid selects nothing.
        let drag = anchor.map(|anchor| CellDrag {
            anchor,
            add,
            base: selection.clone(),
        });
        set_temp_state(ui.ctx(), id, drag);
    }
    if response.drag_started() || response.dragged() {
        let drag = temp_state::<Option<CellDrag>>(ui.ctx(), id);
        if let (Some(current_cell), Some(drag)) = (cell, drag) {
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

/// The point canvas over a look at its monitor: a marker, placed by
/// click or drag. Returns whether it moved.
fn point_preview(cx: &mut ShowCx<'_>, on: RecordedOn, point: &mut (i32, i32), alt: &str) -> bool {
    let (ui, mut rest) = cx.split();
    let look = look_at(&mut rest, on.monitor);
    let moved = point_canvas(
        ui,
        &mut rest,
        on,
        point,
        look.as_ref().and_then(|look| look.picture.as_ref()),
        alt,
    );
    look_said(cx, look.as_ref());
    moved
}

/// Mark `point` on a close-up with a thin ring and cross.
pub(super) fn paint_point(
    painter: &egui::Painter,
    theme: &Theme,
    map: &CanvasMap,
    point: (i32, i32),
) {
    let palette = theme.palette();
    let pen = Pen::new(painter);
    let centre = map.to_canvas(point.0, point.1);
    let stroke = pen.stroke(Points::from(Line::Hairline), to_egui_color(palette.accent));
    pen.circle_stroke(centre, Points::from(Marker::PointRing), stroke);
    let arm = Marker::PointArm.points();
    for arm in [egui::vec2(arm, 0.0), egui::vec2(0.0, arm)] {
        pen.segment([centre - arm, centre + arm], stroke);
    }
}

/// Mark `point` on a picture too small for its ring: a dot.
pub(super) fn paint_dot(
    painter: &egui::Painter,
    theme: &Theme,
    map: &CanvasMap,
    point: (i32, i32),
) {
    let centre = map.to_canvas(point.0, point.1);
    let fill = to_egui_color(theme.palette().accent);
    Pen::new(painter).circle_filled(centre, Points::from(Marker::PointDot), fill);
}

fn point_canvas(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    on: RecordedOn,
    point: &mut (i32, i32),
    screen: Option<&MonitorPicture>,
    alt: &str,
) -> bool {
    let place = (point.0, point.1, point.0, point.1);
    let CloseUp {
        map,
        response,
        painter,
        picture,
    } = show_close_up(ui, rest.textures, rest.theme, place, on, screen);
    if marker_shows(ui.ctx(), rest.cx, response.id, place) {
        paint_point(&painter, rest.theme, &map, *point);
    }
    super::labeled(&response, egui::Role::Label, true, alt);
    canvas_buttons(ui, rest, on.monitor, response.id, picture, None);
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
    /// The display scale the area was recorded at.
    pub scale: f64,
    pub image: Option<std::sync::Arc<[u8]>>,
}

impl View for SearchAreaEditor<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        match literal_rect(self.area) {
            Some(mut rect) => {
                let grid = (self.area.rows.get(), self.area.cols.get());
                let image = self.image.clone();
                let changed = area_preview(
                    cx,
                    &mut rect,
                    AreaCanvas {
                        on: RecordedOn {
                            monitor: self.area.monitor,
                            monitor_size: self.monitor_size,
                            scale: self.scale,
                        },
                        grid,
                        cells: None,
                        pick: None,
                        image: image.as_deref(),
                    },
                    "Search area",
                );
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

/// The point entity editor: its marker close up on its monitor
/// (click or drag to place), numeric fields below.
pub struct PointEditor<'a> {
    pub point: &'a mut Point,
    pub monitor_size: (u32, u32),
    /// The display scale the point was recorded at.
    pub scale: f64,
}

impl View for PointEditor<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        match (self.point.x.as_literal_i32(), self.point.y.as_literal_i32()) {
            (Some(x), Some(y)) => {
                let mut at = (x, y);
                let on = RecordedOn {
                    monitor: self.point.monitor,
                    monitor_size: self.monitor_size,
                    scale: self.scale,
                };
                if point_preview(cx, on, &mut at, "Point") {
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

    /// A close-up has room around the area, holds still on the
    /// monitor's edges, and never leaves any of the area out.
    #[test]
    fn a_close_up_has_room_around_the_area() {
        let monitor = (2880, 1920);
        // A quarter of its size on each side.
        assert_eq!(
            close_up((496, 969, 2385, 1381), monitor),
            (24, 866, 2857, 1484)
        );
        // A small one, in a corner: the least size, moved onto the monitor.
        assert_eq!(close_up((0, 1900, 20, 1920), monitor), (0, 1600, 320, 1920));
        assert_eq!(close_up((0, 0, 2880, 1920), monitor), (0, 0, 2880, 1920));
        let (_, _, right, _) = close_up((2800, 0, 3200, 100), monitor);
        assert_eq!(right, 3200, "past the monitor's edge");
    }

    /// A place's preview is ringed like any other (layout.md), with a
    /// picture of its screen or without.
    #[test]
    fn a_place_preview_is_bordered() {
        let theme = Theme::brand();
        let picture = MonitorPicture {
            id: 1,
            image: ImageBuf::new(400, 200, vec![0; 400 * 200 * 3]).expect("its size"),
            scale: 1.0,
        };
        let on = RecordedOn {
            monitor: MonitorSlot::FIRST,
            monitor_size: (400, 200),
            scale: 1.0,
        };
        let line = Line::Hairline.width();
        for screen in [None, Some(&picture)] {
            let mut textures = super::super::texture::TextureStore::new();
            let output = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
                show_close_up(ui, &mut textures, &theme, (10, 10, 60, 60), on, screen);
            });
            let side = |shape: &&egui::epaint::ClippedShape| match &shape.shape {
                egui::Shape::Mesh(mesh) => mesh.calc_bounds().size().min_elem() == line,
                _ => false,
            };
            assert_eq!(output.shapes.iter().filter(side).count(), 4, "one ring");
            output.drop_without_applying_deltas();
        }
    }

    /// A picture taken at another scale than the area was recorded at
    /// still shows each place under its own coordinates.
    #[test]
    fn a_picture_covers_recorded_pixels_at_its_scale() {
        let picture = MonitorPicture {
            id: 1,
            image: ImageBuf::new(400, 200, vec![0; 400 * 200 * 3]).expect("its size"),
            scale: 2.0,
        };
        assert_eq!(picture.covers(2.0), egui::vec2(400.0, 200.0));
        assert_eq!(picture.covers(1.0), egui::vec2(200.0, 100.0));
    }

    /// Cells the area's grid does not have are nowhere on the canvas.
    #[test]
    fn a_cell_outside_the_grid_has_no_place() {
        let map = CanvasMap {
            origin: egui::Pos2::ZERO,
            scale: 1.0,
            monitor_w: 200.0,
            monitor_h: 100.0,
        };
        let area = (10, 10, 90, 50);
        let whole = cell_rect_canvas(&map, area, (1, 1), 1, 1).expect("the one cell");
        assert_eq!(whole, map.rect_canvas(area));
        assert_eq!(cell_rect_canvas(&map, area, (1, 1), 1, 2), None);
        assert_eq!(cell_rect_canvas(&map, area, (2, 4), 3, 1), None);
    }

    #[test]
    fn geometries_key_by_name_key() {
        use sqyre_domain::{kind, EntityName};
        let mut geometries = CoordGeometries::new();
        geometries.insert_area(
            &EntityName::<kind::Program>::new("Game"),
            &EntityName::<kind::SearchArea>::new("Grid"),
            AreaGeometry {
                on: RecordedOn {
                    monitor: MonitorSlot::FIRST,
                    monitor_size: (200, 100),
                    scale: 1.0,
                },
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
