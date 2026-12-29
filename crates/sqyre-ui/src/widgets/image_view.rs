//! Zoomable image preview: fitted, wheel-zoomed at the cursor and
//! drag-panned over a transparency checkerboard (today's
//! `widgets/image_view.rs` core, on the texture store). The view
//! state (zoom, pan, drag) is caller-owned view state, never egui
//! temporary memory.

use egui::emath::GuiRounding;
use sqyre_theme::Theme;

use super::button::{preview_buttons, PreviewButton};
use super::drawn::{Pen, Points};
use super::texture::{TextureKey, TextureStore};
use crate::shell::to_egui_color;

/// Zoom at fit-out (slightly under full fit).
pub(super) const IMAGE_ZOOM_DEFAULT: f32 = 0.92;
const IMAGE_ZOOM_MIN: f32 = 0.5;
const IMAGE_ZOOM_MAX: f32 = 16.0;
const IMAGE_ZOOM_WHEEL_STEP: f32 = 0.035;
const IMAGE_ZOOM_SCROLL_NOTCH: f32 = 50.0;
const IMAGE_PAN_EDGE_PAD: f32 = 8.0 * 4.0;

/// Screen-space edge of one checkerboard square, in points.
const TRANSPARENCY_TILE: f32 = 8.0;

/// Per-preview zoom/pan state, owned by the showing view.
#[derive(Debug, Clone, Copy)]
pub struct ImageViewState {
    pub(crate) zoom: f32,
    pub(crate) pan: egui::Vec2,
    pan_drag: Option<(egui::Pos2, egui::Vec2)>,
}

impl Default for ImageViewState {
    fn default() -> Self {
        Self {
            zoom: IMAGE_ZOOM_DEFAULT,
            pan: egui::Vec2::ZERO,
            pan_drag: None,
        }
    }
}

impl ImageViewState {
    pub fn reset(&mut self) {
        self.zoom = IMAGE_ZOOM_DEFAULT;
        self.pan = egui::Vec2::ZERO;
        self.pan_drag = None;
    }

    pub fn is_zoomed(&self) -> bool {
        self.zoom > 1.01
    }

    /// Whether a pan drag is in flight (hover probes pause then).
    pub(crate) fn is_pan_dragging(&self) -> bool {
        self.pan_drag.is_some()
    }
}

pub(crate) fn clamp_image_zoom(z: f32) -> f32 {
    z.clamp(IMAGE_ZOOM_MIN, IMAGE_ZOOM_MAX)
}

pub(crate) fn scroll_zoom_factor(delta_y: f32) -> f32 {
    if delta_y == 0.0 {
        return 1.0;
    }
    (1.0 + IMAGE_ZOOM_WHEEL_STEP).powf(delta_y / IMAGE_ZOOM_SCROLL_NOTCH)
}

/// Aspect-preserving fit scale of `w`×`h` inside a box.
pub(crate) fn fit_scale(w: f32, h: f32, max_w: f32, max_h: f32) -> f32 {
    let w = w.max(1.0);
    let h = h.max(1.0);
    (max_w / w).min(max_h / h)
}

/// Image pixels (`image_size`, origin top-left) → screen points in
/// `display`; `.inverse()` maps pointer positions back.
pub(crate) fn image_to_screen(
    image_size: egui::Vec2,
    display: egui::Rect,
) -> egui::emath::RectTransform {
    let image = egui::Rect::from_min_size(egui::Pos2::ZERO, image_size.max(egui::Vec2::splat(1.0)));
    egui::emath::RectTransform::from_to(image, display)
}

/// Displayed image rect inside the viewport at `zoom`/`pan`.
pub(crate) fn image_content_rect(
    viewport: egui::Rect,
    image_size: egui::Vec2,
    zoom: f32,
    pan: egui::Vec2,
) -> egui::Rect {
    if viewport.width() <= 0.0 || viewport.height() <= 0.0 {
        return egui::Rect::NOTHING;
    }
    if image_size.x <= 0.0 || image_size.y <= 0.0 {
        return viewport;
    }
    let scale = fit_scale(
        image_size.x,
        image_size.y,
        viewport.width(),
        viewport.height(),
    ) * zoom;
    let w = image_size.x * scale;
    let h = image_size.y * scale;
    let x = viewport.left() + (viewport.width() - w) * 0.5 + pan.x;
    let y = viewport.top() + (viewport.height() - h) * 0.5 + pan.y;
    egui::Rect::from_min_size(egui::pos2(x, y), egui::Vec2::new(w, h))
}

pub(crate) fn clamp_image_pan(
    viewport: egui::Rect,
    image_size: egui::Vec2,
    zoom: f32,
    mut pan: egui::Vec2,
) -> egui::Vec2 {
    let content = image_content_rect(viewport, image_size, zoom, pan);
    pan.x = clamp_pan_axis(viewport.x_range(), content.x_range(), pan.x);
    pan.y = clamp_pan_axis(viewport.y_range(), content.y_range(), pan.y);
    pan
}

/// `pan` along one axis, moved so `content` keeps within the edge pad of
/// `view`; none while it fits.
fn clamp_pan_axis(view: egui::Rangef, content: egui::Rangef, pan: f32) -> f32 {
    if content.span() <= view.span() {
        return 0.0;
    }
    let min = view.max - content.span() - IMAGE_PAN_EDGE_PAD;
    let max = view.min + IMAGE_PAN_EDGE_PAD;
    if content.min < min {
        pan + (min - content.min)
    } else if content.min > max {
        pan + (max - content.min)
    } else {
        pan
    }
}

pub(crate) fn zoom_image_at_cursor(
    viewport: egui::Rect,
    image_size: egui::Vec2,
    zoom: f32,
    pan: egui::Vec2,
    cursor: egui::Pos2,
    factor: f32,
) -> (f32, egui::Vec2) {
    if factor <= 0.0 || image_size.x <= 0.0 || image_size.y <= 0.0 {
        return (zoom, pan);
    }
    let content = image_content_rect(viewport, image_size, zoom, pan);
    if content.width() <= 0.0 || content.height() <= 0.0 {
        return (zoom, pan);
    }
    let u = (cursor.x - content.left()) / content.width();
    let v = (cursor.y - content.top()) / content.height();
    let new_zoom = clamp_image_zoom(zoom * factor);
    if (new_zoom - zoom).abs() < f32::EPSILON {
        return (zoom, pan);
    }
    let mut pan = pan;
    let after = image_content_rect(viewport, image_size, new_zoom, pan);
    pan.x += (cursor.x - u * after.width()) - after.left();
    pan.y += (cursor.y - v * after.height()) - after.top();
    let pan = clamp_image_pan(viewport, image_size, new_zoom, pan);
    (new_zoom, pan)
}

/// What a saved image is of, which says how large it is shown
/// (`layout.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageKind {
    /// An icon or a mask: no larger than a cell of an icon grid.
    #[default]
    Icon,
    /// A picture of the screen, which needs the room.
    Screen,
}

/// The border round what shows of an image (`layout.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    /// An item's icons.
    Hairline,
    /// Every other preview: a ring of the transparency checkerboard.
    Checkered,
}

impl ImageKind {
    /// The border of a saved image of this kind.
    pub(crate) fn edge(self) -> Edge {
        match self {
            Self::Icon => Edge::Hairline,
            Self::Screen => Edge::Checkered,
        }
    }

    /// What the saved images of a `kind` are of.
    pub(crate) fn of(kind: sqyre_domain::EntityKind) -> Self {
        use sqyre_domain::{EntityKind, ProgramEntityKind};
        match kind {
            EntityKind::Of(ProgramEntityKind::SearchArea) => Self::Screen,
            _ => Self::Icon,
        }
    }

    /// The box it takes in a column `width` wide.
    fn preview_size(self, width: f32) -> egui::Vec2 {
        match self {
            Self::Icon => egui::Vec2::splat(sqyre_theme::Size::GridCell.points()),
            Self::Screen => preview_size(width),
        }
    }

    /// The largest it gets in a tooltip.
    fn hover_box(self) -> egui::Vec2 {
        match self {
            Self::Icon => egui::Vec2::splat(sqyre_theme::Size::GridCell.points()),
            Self::Screen => HOVER_BOX,
        }
    }

    /// The largest each of `count` gets in the tooltip `ui`, together no
    /// higher than one screen picture, or than a small window has room for
    /// above a line of text.
    pub(super) fn hover_share(self, ui: &egui::Ui, count: usize) -> egui::Vec2 {
        let room = ui.available_height() - ui.spacing().interact_size.y;
        let high = HOVER_BOX
            .y
            .min(room.max(sqyre_theme::Size::GridCell.points()));
        let mut max = self.hover_box();
        max.y = max.y.min(high / count as f32);
        max
    }

    /// [`Self::hover_share`] in an action's tooltip, where a picture gets
    /// no larger than half a screen picture each way.
    pub(super) fn small_hover_share(self, ui: &egui::Ui, count: usize) -> egui::Vec2 {
        self.hover_share(ui, count).min(HOVER_BOX / 2.0)
    }
}

/// The box a screen picture's preview takes in a column `width` wide.
pub(crate) fn preview_size(width: f32) -> egui::Vec2 {
    egui::vec2(width, (width * 0.75).clamp(80.0, 240.0))
}

/// UV rect covering a whole texture.
pub(super) fn full_uv() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::ONE)
}

fn transparency_texture(
    ctx: &egui::Context,
    textures: &mut TextureStore,
    theme: &Theme,
) -> egui::TextureHandle {
    let (light, dark) = (
        to_egui_color(theme.palette().checker_light),
        to_egui_color(theme.palette().checker_dark),
    );
    textures.get_or_load(
        ctx,
        TextureKey::Checkerboard,
        "sqyre_transparency_grid",
        egui::TextureOptions {
            magnification: egui::TextureFilter::Nearest,
            minification: egui::TextureFilter::Nearest,
            wrap_mode: egui::TextureWrapMode::Repeat,
            mipmap_mode: None,
        },
        || egui::ColorImage::new([2, 2], vec![light, dark, dark, light]),
    )
}

/// Checkerboard painted under image content so transparent pixels
/// — and the real image edges — are visible. Paint before the image.
pub(crate) fn paint_checkerboard(
    pen: &Pen<'_>,
    textures: &mut TextureStore,
    theme: &Theme,
    rect: egui::Rect,
    radius: Points,
) {
    if !rect.is_positive() {
        return;
    }
    let tex = transparency_texture(pen.ctx(), textures, theme);
    let uv = checker_uv(rect, rect.min);
    pen.rect_textured(rect, radius, egui::Color32::WHITE, tex.id(), uv);
}

/// The part of the checkerboard texture that covers `rect` of a board
/// starting at `origin`.
fn checker_uv(rect: egui::Rect, origin: egui::Pos2) -> egui::Rect {
    // One texture repeat covers two squares in each axis.
    let repeat = 2.0 * TRANSPARENCY_TILE;
    egui::Rect::from_min_max(
        ((rect.min - origin) / repeat).to_pos2(),
        ((rect.max - origin) / repeat).to_pos2(),
    )
}

/// The checkerboard round the inside of `outer`, `width` wide, its edges
/// on whole pixels. Four strips of one board, so their squares run on
/// round the corners.
fn paint_ring(
    pen: &Pen<'_>,
    textures: &mut TextureStore,
    theme: &Theme,
    outer: egui::Rect,
    width: Points,
) {
    let tex = transparency_texture(pen.ctx(), textures, theme);
    let outer = outer.round_to_pixels(pen.ctx().pixels_per_point());
    let inner = outer.shrink(width.get());
    let strips = [
        [outer.min, egui::pos2(outer.right(), inner.top())],
        [egui::pos2(outer.left(), inner.bottom()), outer.max],
        [egui::pos2(outer.left(), inner.top()), inner.left_bottom()],
        [inner.right_top(), egui::pos2(outer.right(), inner.bottom())],
    ];
    for [min, max] in strips {
        let strip = egui::Rect::from_min_max(min, max);
        let uv = checker_uv(strip, outer.min);
        pen.image(tex.id(), strip, uv, egui::Color32::WHITE);
    }
}

/// `tex` over a square-cornered checkerboard flush with `rect`.
pub(crate) fn paint_checkered_image(
    pen: &Pen<'_>,
    textures: &mut TextureStore,
    theme: &Theme,
    rect: egui::Rect,
    tex: egui::TextureId,
) {
    paint_checkerboard(pen, textures, theme, rect, Points::measured(0.0));
    pen.image(tex, rect, full_uv(), egui::Color32::WHITE);
}

/// The rect a preview's border goes around: the part of `content`
/// that shows in `viewport`, less the border's own `width` at the
/// viewport's edge, so the border is whole at any zoom.
fn bordered_rect(viewport: egui::Rect, content: egui::Rect, width: Points) -> egui::Rect {
    content.intersect(viewport.shrink(width.get()))
}

/// The border every preview image has, just outside what shows of it,
/// which it returns.
pub(super) fn paint_border(
    pen: &Pen<'_>,
    textures: &mut TextureStore,
    theme: &Theme,
    edge: Edge,
    viewport: egui::Rect,
    content: egui::Rect,
) -> egui::Rect {
    let width = Points::from(sqyre_theme::Line::Hairline);
    let shown = bordered_rect(viewport, content, width);
    if !shown.is_positive() {
        return shown;
    }
    match edge {
        Edge::Hairline => pen.rect_stroke(
            shown,
            Points::measured(0.0),
            pen.stroke(width, to_egui_color(theme.palette().accent_line)),
            egui::StrokeKind::Outside,
        ),
        Edge::Checkered => paint_ring(pen, textures, theme, shown.expand(width.get()), width),
    }
    shown
}

/// Paint `tex` (or the bare checkerboard when `None`) and what lies
/// `over` it fitted, zoomed and panned into `viewport`, bordered and
/// clipped to it. Returns the content rect actually painted (callers overlay above
/// it) and the part of it that shows.
pub(crate) fn paint_image(
    painter: &egui::Painter,
    textures: &mut TextureStore,
    theme: &Theme,
    viewport: egui::Rect,
    [tex, over]: [Option<&egui::TextureHandle>; 2],
    state: &ImageViewState,
    edge: Edge,
) -> [egui::Rect; 2] {
    let clipped = painter.with_clip_rect(viewport);
    let pen = Pen::new(&clipped);
    let content = match tex {
        None => {
            paint_checkerboard(&pen, textures, theme, viewport, Points::measured(0.0));
            viewport
        }
        Some(tex) => {
            let content =
                image_content_rect(viewport, tex.resolution_vec2(), state.zoom, state.pan);
            paint_checkered_image(&pen, textures, theme, content, tex.id());
            content
        }
    };
    if let Some(over) = over {
        pen.image(over.id(), content, full_uv(), egui::Color32::WHITE);
    }
    let shown = paint_border(&pen, textures, theme, edge, viewport, content);
    [content, shown]
}

/// Wheel-zoom at the cursor (consumes the scroll delta so parents
/// do not also scroll). Call while `hovered`.
fn handle_scroll_zoom(
    ui: &egui::Ui,
    viewport: egui::Rect,
    image_size: egui::Vec2,
    view: &mut ImageViewState,
    hovered: bool,
) {
    if !hovered {
        return;
    }
    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
    if scroll == 0.0 {
        return;
    }
    let cursor = ui
        .input(|i| i.pointer.hover_pos())
        .unwrap_or(viewport.center());
    let factor = scroll_zoom_factor(scroll);
    let (z, p) = zoom_image_at_cursor(viewport, image_size, view.zoom, view.pan, cursor, factor);
    view.zoom = z;
    view.pan = p;
    ui.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
}

/// Dragging with the left or middle button pans while zoomed: held
/// from where the drag started, clamped to the image, over when it
/// stops.
fn handle_pan_drag(
    resp: &egui::Response,
    viewport: egui::Rect,
    image_size: egui::Vec2,
    view: &mut ImageViewState,
) {
    if !view.is_zoomed() {
        view.pan_drag = None;
        return;
    }
    if resp.drag_started_by(egui::PointerButton::Primary)
        || resp.drag_started_by(egui::PointerButton::Middle)
    {
        view.pan_drag = resp.interact_pointer_pos().map(|pos| (pos, view.pan));
    }
    if resp.dragged() {
        if let (Some((start, base)), Some(pos)) = (view.pan_drag, resp.interact_pointer_pos()) {
            view.pan = clamp_image_pan(viewport, image_size, view.zoom, base + (pos - start));
        }
    }
    if resp.drag_stopped() {
        view.pan_drag = None;
    }
    if resp.hovered() {
        resp.ctx.set_cursor_icon(egui::CursorIcon::Grab);
    }
}

/// The input every zoomable image takes: wheel zoom at the cursor,
/// and panning while zoomed.
pub(crate) fn handle_zoom_and_pan(
    ui: &egui::Ui,
    resp: &egui::Response,
    viewport: egui::Rect,
    image_size: egui::Vec2,
    view: &mut ImageViewState,
) {
    handle_scroll_zoom(ui, viewport, image_size, view, resp.hovered());
    handle_pan_drag(resp, viewport, image_size, view);
}

/// A zoomable image as it was shown.
pub(crate) struct ShownImage {
    response: egui::Response,
    viewport: egui::Rect,
    /// Where the image was painted, which can reach past `viewport`.
    content: egui::Rect,
    /// What shows of it, inside its border.
    picture: egui::Rect,
}

/// The box a preview is shown in: its size, its border and its accessible
/// name.
#[derive(Clone, Copy)]
pub(crate) struct PreviewBox<'a> {
    pub(crate) size: egui::Vec2,
    pub(crate) edge: Edge,
    pub(crate) alt: &'a str,
}

/// What [`image_view`] and [`log_image_view`] share: allocate
/// its box, paint the image and what lies over it fitted and
/// zoomed in it, take its input and name it.
pub(super) fn zoomable_image(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    state: &mut ImageViewState,
    layers: [Option<&egui::TextureHandle>; 2],
    shape: PreviewBox<'_>,
    theme: &Theme,
) -> ShownImage {
    let PreviewBox { size, edge, alt } = shape;
    let (viewport, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let painter = ui.painter();
    let [content, picture] = paint_image(painter, textures, theme, viewport, layers, state, edge);
    if let Some(tex) = layers[0] {
        handle_zoom_and_pan(ui, &response, viewport, tex.resolution_vec2(), state);
    }
    super::labeled(&response, egui::Role::Label, true, alt);
    ShownImage {
        response,
        viewport,
        content,
        picture,
    }
}

/// The zoomable image preview widget: allocates its box, paints
/// the decoded `bytes` (checkerboard when undecodable) fitted and
/// zoomed, and takes wheel-zoom and pan-while-zoomed input.
pub(crate) fn image_view(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    state: &mut ImageViewState,
    bytes: &[u8],
    shape: PreviewBox<'_>,
    theme: &Theme,
) -> ShownImage {
    let tex = textures.bytes(ui.ctx(), "image-view", bytes);
    let layers = [tex.as_ref(), None];
    zoomable_image(ui, textures, state, layers, shape, theme)
}

/// Stroke `marks` (rectangles in the image's own pixels) over the
/// `content` painted for an image of `image_size`, clipped to
/// `clip`.
fn stroke_rects(
    pen: &Pen<'_>,
    theme: &Theme,
    image_size: egui::Vec2,
    content: egui::Rect,
    clip: egui::Rect,
    marks: &[sqyre_ports::DesktopRect],
    line: sqyre_theme::Line,
) {
    if marks.is_empty() || !content.is_positive() {
        return;
    }
    let transform = image_to_screen(image_size, content);
    let accent = crate::shell::to_egui_color(theme.palette().accent);
    let stroke = pen.stroke(Points::from(line), accent);
    for mark in marks {
        let corners = egui::Rect::from_min_max(
            egui::pos2(mark.x as f32, mark.y as f32),
            egui::pos2(mark.right() as f32, mark.bottom() as f32),
        );
        let shown = transform.transform_rect(corners).intersect(clip);
        if shown.is_positive() {
            pen.rect_stroke(
                shown,
                Points::from(sqyre_theme::Radius::Xs),
                stroke,
                egui::StrokeKind::Inside,
            );
        }
    }
}

/// Stroke a log image's `rest` marks, then its `hot` ones (the
/// hovered or pinned find) on top in the heavier line
/// (`action-logs.md`).
fn stroke_marks(
    pen: &Pen<'_>,
    theme: &Theme,
    image_size: egui::Vec2,
    content: egui::Rect,
    clip: egui::Rect,
    rest: &[sqyre_ports::DesktopRect],
    hot: &[sqyre_ports::DesktopRect],
) {
    use sqyre_theme::Line;
    stroke_rects(pen, theme, image_size, content, clip, rest, Line::Mark);
    stroke_rects(pen, theme, image_size, content, clip, hot, Line::Focus);
}

/// The largest a hover tooltip's screen picture gets: the old logs'
/// hover box, in points.
const HOVER_BOX: egui::Vec2 = egui::vec2(360.0, 270.0);

/// Room in a tooltip for a picture of `size`, fitted to `max` and never
/// wider than the tooltip offers.
pub(super) fn allocate_fitted(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    max: egui::Vec2,
) -> (egui::Rect, egui::Response) {
    let width = max.x.min(ui.available_width());
    let size = size * fit_scale(size.x, size.y, width, max.y);
    ui.allocate_exact_size(size, egui::Sense::hover())
}

/// A tooltip's row for the saved image `tex`: the image, no larger than
/// `max`, and its size in pixels.
pub(super) fn saved_image_row(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    tex: &egui::TextureHandle,
    max: egui::Vec2,
    edge: Edge,
) {
    let [w, h] = tex.resolution();
    crate::layout::centred_row(ui, |ui| {
        paint_hover_texture(ui, textures, theme, tex, max, edge);
        ui.label(format!("{w}×{h} px"));
    });
}

/// `tex` fitted to `max` (never wider than the tooltip offers),
/// bordered: the one image a tooltip shows. Returns the painted rect.
pub(super) fn paint_hover_texture(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    tex: &egui::TextureHandle,
    max: egui::Vec2,
    edge: Edge,
) -> egui::Rect {
    let (rect, _response) = allocate_fitted(ui, tex.resolution_vec2(), max);
    let pen = Pen::new(ui.painter());
    paint_checkered_image(&pen, textures, theme, rect, tex.id());
    paint_border(&pen, textures, theme, edge, rect, rect);
    rect
}

/// A log image as [`paint_hover_texture`] shows it, its `rest` marks stroked, then its `hot` marks
/// (the hovered find) stroked on top in the heavier line: the
/// shared tooltip preview every log image display shows
/// (`action-logs.md`). Returns the painted rect.
pub(crate) fn paint_hover_image(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    image: &sqyre_ports::LogImage,
    rest: &[sqyre_ports::DesktopRect],
    hot: &[sqyre_ports::DesktopRect],
) -> egui::Rect {
    let Some(tex) = textures.rgba(
        ui.ctx(),
        "log-image",
        image.width,
        image.height,
        &image.rgba,
    ) else {
        return egui::Rect::NOTHING;
    };
    let max = ImageKind::Screen.hover_share(ui, 1);
    let rect = paint_hover_texture(ui, textures, theme, &tex, max, Edge::Checkered);
    let pen = Pen::new(ui.painter());
    stroke_marks(&pen, theme, tex.resolution_vec2(), rect, rect, rest, hot);
    rect
}

/// A log image's marks to draw: every find's rect, plus the
/// hovered or pinned find's own rect stroked on top
/// (`action-logs.md`).
pub(crate) struct LogImageMarks<'a> {
    pub marks: &'a [sqyre_ports::DesktopRect],
    pub hot: Option<&'a sqyre_ports::DesktopRect>,
}

/// A run log's kept frame (`image`): fitted and zoomable like
/// [`image_view`], with `marks` (rectangles in the image's own
/// pixels: its annotations and the finds shown on it) outlined over
/// the painted content. Returns whether it was clicked (the caller
/// expands it to its zoom view) and its response (the caller's
/// hover anchor).
pub(crate) fn log_image_view(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    state: &mut ImageViewState,
    image: &sqyre_ports::LogImage,
    marks: LogImageMarks<'_>,
    box_size: egui::Vec2,
    theme: &Theme,
) -> (bool, egui::Response) {
    let tex = textures.rgba(
        ui.ctx(),
        "log-image",
        image.width,
        image.height,
        &image.rgba,
    );
    let shown = zoomable_image(
        ui,
        textures,
        state,
        [tex.as_ref(), None],
        PreviewBox {
            size: box_size,
            edge: Edge::Checkered,
            alt: &image.label,
        },
        theme,
    );
    if let Some(tex) = &tex {
        stroke_marks(
            &Pen::new(ui.painter()),
            theme,
            tex.resolution_vec2(),
            shown.content,
            shown.viewport,
            marks.marks,
            marks.hot.map_or(&[], std::slice::from_ref),
        );
    }
    (shown.response.clicked(), shown.response)
}

/// The zoomable image view as a walk node: the same fitted,
/// wheel-zoomed, pannable preview `image_view` paints, for callers
/// (the Data Editor's item image) that show saved bytes under a
/// path. `alt` is its accessible name.
pub struct ImageView<'a> {
    pub bytes: &'a [u8],
    pub alt: &'a str,
    pub kind: ImageKind,
    pub state: &'a mut ImageViewState,
    /// For a picture that can be taken anew: its refresh button's name
    /// and what that asks for.
    pub refresh: Option<(&'a str, crate::Intent)>,
}

impl crate::view::View for ImageView<'_> {
    fn show(&mut self, cx: &mut crate::view::ShowCx<'_>) {
        let theme: &Theme = cx.theme();
        let (
            ui,
            crate::view::Rest {
                textures, intents, ..
            },
        ) = cx.split();
        let available = ui.available_width();
        let box_size = self.kind.preview_size(available);
        let shape = PreviewBox {
            size: box_size,
            edge: self.kind.edge(),
            alt: self.alt,
        };
        let shown = image_view(ui, textures, self.state, self.bytes, shape, theme);
        let refresh = self.refresh.as_ref().map(|(label, intent)| PreviewButton {
            glyph: super::icon::glyph::ARROW_CLOCKWISE,
            label: (*label).to_string(),
            intent: intent.clone(),
        });
        let (under, picture) = (shown.response.id, shown.picture);
        preview_buttons(ui, theme, under, picture, intents, [refresh]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_clamps_and_scroll_factor_is_symmetric() {
        assert_eq!(clamp_image_zoom(0.01), IMAGE_ZOOM_MIN);
        assert_eq!(clamp_image_zoom(100.0), IMAGE_ZOOM_MAX);
        assert_eq!(scroll_zoom_factor(0.0), 1.0);
        let step = scroll_zoom_factor(IMAGE_ZOOM_SCROLL_NOTCH);
        assert!(step > 1.0 && step < 1.1, "one notch {step}");
        let back = scroll_zoom_factor(-IMAGE_ZOOM_SCROLL_NOTCH);
        assert!((step * back - 1.0).abs() < 1e-6, "symmetric: {step} {back}");
    }

    #[test]
    fn default_zoom_is_fit_out_and_unzoomed() {
        let state = ImageViewState::default();
        assert_eq!(state.zoom, IMAGE_ZOOM_DEFAULT);
        assert!(!state.is_zoomed());
    }

    #[test]
    fn fit_scale_preserves_aspect_and_bounds() {
        assert_eq!(fit_scale(200.0, 100.0, 100.0, 100.0), 0.5);
        assert_eq!(fit_scale(100.0, 200.0, 100.0, 100.0), 0.5);
        assert_eq!(fit_scale(50.0, 50.0, 100.0, 100.0), 2.0);
        // Degenerate sources count as 1px, never a divide by zero.
        assert!(fit_scale(0.0, 0.0, 100.0, 100.0).is_finite());
    }

    #[test]
    fn content_rect_centers_at_zoom_one() {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(200.0, 100.0));
        let content = image_content_rect(
            viewport,
            egui::Vec2::new(100.0, 100.0),
            1.0,
            egui::Vec2::ZERO,
        );
        assert_eq!(content.width(), 100.0);
        assert_eq!(content.height(), 100.0);
        assert_eq!(content.center(), viewport.center());
    }

    /// What a square image shown at `zoom` paints last, and the
    /// checkerboard's texture.
    fn painted_over(
        viewport: egui::Rect,
        zoom: f32,
        edge: Edge,
    ) -> (Vec<egui::Shape>, egui::TextureId) {
        let ctx = egui::Context::default();
        let theme = Theme::brand();
        let mut textures = TextureStore::new();
        let state = ImageViewState {
            zoom,
            ..Default::default()
        };
        let input = egui::RawInput {
            screen_rect: Some(viewport.expand(50.0)),
            ..Default::default()
        };
        let mut board = egui::TextureId::default();
        let output = ctx.run_ui(input, |ui| {
            let image = egui::ColorImage::filled([100, 100], egui::Color32::RED);
            let tex = ui
                .ctx()
                .load_texture("border-test", image, egui::TextureOptions::NEAREST);
            paint_image(
                ui.painter(),
                &mut textures,
                &theme,
                viewport,
                [Some(&tex), Some(&tex)],
                &state,
                edge,
            );
            board = transparency_texture(ui.ctx(), &mut textures, &theme).id();
        });
        let shapes = output.shapes.iter().map(|clipped| clipped.shape.clone());
        // The board under the image, the image and what lies over it.
        let over = shapes.skip_while(|shape| !matches!(shape, egui::Shape::Rect(_)));
        let over = over.skip(3).collect();
        output.drop_without_applying_deltas();
        (over, board)
    }

    /// The box round the checkerboard ring painted last, each of its four
    /// sides `width` thick.
    fn ring(viewport: egui::Rect, zoom: f32, width: f32) -> egui::Rect {
        let (over, board) = painted_over(viewport, zoom, Edge::Checkered);
        let sides: Vec<egui::Rect> = over
            .iter()
            .map(|shape| match shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == board => mesh.calc_bounds(),
                other => panic!("the ring is all that lies over the image: {other:?}"),
            })
            .collect();
        assert_eq!(sides.len(), 4, "a side each");
        for side in &sides {
            assert_eq!(side.width().min(side.height()), width, "{side:?}");
        }
        sides.into_iter().reduce(egui::Rect::union).expect("sides")
    }

    /// A preview's ring goes just outside the image, and round what shows
    /// of it once it is zoomed past its box (layout.md).
    #[test]
    fn a_preview_has_a_checkered_ring_at_every_zoom() {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(200.0, 100.0));
        let line = sqyre_theme::Line::Hairline.width();
        let image = egui::Rect::from_center_size(viewport.center(), egui::Vec2::splat(50.0));
        let fitted = ring(viewport, 0.5, line);
        assert_eq!(fitted, image.expand(line), "round the image, not its box");
        let zoomed = ring(viewport, 8.0, line);
        assert_eq!(zoomed, viewport, "the whole ring stays inside the box");
    }

    /// An item's icons keep a hairline round them.
    #[test]
    fn an_item_icon_is_bordered_with_a_hairline() {
        use sqyre_domain::{EntityKind, ProgramEntityKind};
        let edge = ImageKind::of(EntityKind::Of(ProgramEntityKind::Item)).edge();
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(200.0, 100.0));
        let (over, _) = painted_over(viewport, 0.5, edge);
        let color = to_egui_color(Theme::brand().palette().accent_line);
        assert!(
            matches!(&over[..], [egui::Shape::Rect(rect)]
                if rect.stroke.color == color && rect.stroke_kind == egui::StrokeKind::Outside),
            "{over:?}"
        );
    }

    /// The rect a tooltip paints an image of `size` pixels in.
    fn tip_size(size: [usize; 2], kind: ImageKind) -> egui::Vec2 {
        let ctx = egui::Context::default();
        let mut textures = TextureStore::new();
        let mut painted = egui::Rect::NOTHING;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let image = egui::ColorImage::filled(size, egui::Color32::WHITE);
            let tex = ui
                .ctx()
                .load_texture("tip", image, egui::TextureOptions::default());
            let max = kind.hover_box();
            let theme = Theme::brand();
            painted = paint_hover_texture(ui, &mut textures, &theme, &tex, max, kind.edge());
        })
        .drop_without_applying_deltas();
        painted.size()
    }

    /// An icon's preview stops at a grid cell's size, in a tooltip and
    /// in a form of any width; a screen picture's keeps its room
    /// (layout.md).
    #[test]
    fn an_icons_preview_is_no_larger_than_a_grid_cell() {
        use sqyre_domain::{EntityKind, ProgramEntityKind};
        let cell = sqyre_theme::Size::GridCell.points();
        let icon = ImageKind::of(EntityKind::Of(ProgramEntityKind::Item));
        let area = ImageKind::of(EntityKind::Of(ProgramEntityKind::SearchArea));

        assert_eq!(tip_size([32, 32], icon), egui::Vec2::splat(cell));
        assert_eq!(tip_size([128, 256], icon), egui::vec2(cell / 2.0, cell));
        assert_eq!(tip_size([720, 540], area), HOVER_BOX);

        for width in [200.0, 600.0] {
            assert_eq!(icon.preview_size(width), egui::Vec2::splat(cell));
            assert_eq!(area.preview_size(width), preview_size(width));
        }
    }

    /// How far dragging a zoomed preview with `button` moves it.
    fn panned_by(button: egui::PointerButton) -> egui::Vec2 {
        let ctx = egui::Context::default();
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(200.0, 200.0));
        let image = egui::Vec2::new(200.0, 200.0);
        let mut state = ImageViewState {
            zoom: 4.0,
            ..ImageViewState::default()
        };
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let from = egui::pos2(100.0, 100.0);
        let to = egui::pos2(140.0, 120.0);
        for events in [
            vec![egui::Event::PointerMoved(from)],
            vec![press(from, true)],
            vec![egui::Event::PointerMoved(from + egui::vec2(10.0, 0.0))],
            vec![egui::Event::PointerMoved(to)],
            vec![press(to, false)],
        ] {
            let input = egui::RawInput {
                screen_rect: Some(viewport),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                let id = ui.scope_id().with("preview");
                let resp = ui.interact(viewport, id, egui::Sense::click_and_drag());
                handle_zoom_and_pan(ui, &resp, viewport, image, &mut state);
            })
            .drop_without_applying_deltas();
        }
        assert!(!state.is_pan_dragging(), "the drag ended with the button");
        state.pan
    }

    #[test]
    fn a_zoomed_preview_is_dragged_with_the_left_or_middle_button() {
        let left = panned_by(egui::PointerButton::Primary);
        assert!(left.x > 0.0 && left.y > 0.0, "it follows the drag: {left}");
        assert_eq!(left, panned_by(egui::PointerButton::Middle));
        assert_eq!(panned_by(egui::PointerButton::Secondary), egui::Vec2::ZERO);
    }

    /// Wheel over the preview zooms at the cursor and consumes
    /// the scroll delta (parents do not also scroll).
    #[test]
    fn scroll_wheel_zooms_and_consumes_the_delta() {
        let ctx = egui::Context::default();
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(200.0, 200.0));
        let image = egui::Vec2::new(100.0, 100.0);
        let mut state = ImageViewState::default();
        // A wheel gesture spans frames (Start, then Move carrying
        // the delta; End would clear it in the same batch).
        let start = egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![
                egui::Event::PointerMoved(egui::pos2(150.0, 150.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::Vec2::ZERO,
                    modifiers: egui::Modifiers::NONE,
                    phase: egui::TouchPhase::Start,
                    source: egui::MouseWheelSource::Wheel,
                },
            ],
            ..Default::default()
        };
        ctx.run_ui(start, |ui| {
            handle_scroll_zoom(ui, viewport, image, &mut state, true);
        })
        .drop_without_applying_deltas();
        let movement = egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, 600.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            }],
            ..Default::default()
        };
        ctx.run_ui(movement, |ui| {
            handle_scroll_zoom(ui, viewport, image, &mut state, true);
        })
        .drop_without_applying_deltas();
        assert!(state.is_zoomed(), "wheel zoomed in (zoom {})", state.zoom);
        let leftover = ctx.input(|i| i.smooth_scroll_delta);
        assert_eq!(leftover, egui::Vec2::ZERO, "the delta was consumed");
    }

    #[test]
    fn zoom_at_cursor_keeps_the_point_under_it() {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(200.0, 200.0));
        let image = egui::Vec2::new(100.0, 100.0);
        let cursor = egui::pos2(150.0, 150.0);
        let (zoom, pan) = zoom_image_at_cursor(viewport, image, 1.0, egui::Vec2::ZERO, cursor, 2.0);
        assert_eq!(zoom, 2.0);
        let after = image_content_rect(viewport, image, zoom, pan);
        // Before: fit scale 2 centred → point (150,150) sat at u=v=0.75.
        let u = (cursor.x - after.left()) / after.width();
        let v = (cursor.y - after.top()) / after.height();
        assert!(
            (u - 0.75).abs() < 0.01 && (v - 0.75).abs() < 0.01,
            "u={u} v={v}"
        );
    }
}
