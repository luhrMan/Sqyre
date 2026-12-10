//! Fit-relative zoom/pan for image previews.

use egui::{self, Pos2, Vec2};

/// How long a marker drawn on a preview stays visible before it hides.
/// A text caret is on for about half a second, then off for the same.
const PREVIEW_MARKER_BLINK_ON: f64 = 0.53;
const PREVIEW_MARKER_BLINK_PERIOD: f64 = PREVIEW_MARKER_BLINK_ON * 2.0;

/// Whether `time_secs` (egui input time) falls in the visible half of the blink.
pub(crate) fn preview_marker_visible_at(time_secs: f64) -> bool {
    let t = if time_secs.is_finite() {
        time_secs.max(0.0)
    } else {
        0.0
    };
    t.rem_euclid(PREVIEW_MARKER_BLINK_PERIOD) < PREVIEW_MARKER_BLINK_ON
}

/// Square-wave visibility for markers drawn on preview images.
///
/// Schedules a repaint at the next on/off edge so the mark keeps blinking
/// while the preview is on screen, without a continuous repaint.
pub(crate) fn preview_marker_blink_on(ctx: &egui::Context) -> bool {
    let time = ctx.input(|i| i.time);
    let t = if time.is_finite() { time.max(0.0) } else { 0.0 };
    let into = t.rem_euclid(PREVIEW_MARKER_BLINK_PERIOD);
    let until = if into < PREVIEW_MARKER_BLINK_ON {
        PREVIEW_MARKER_BLINK_ON - into
    } else {
        PREVIEW_MARKER_BLINK_PERIOD - into
    };
    // One frame minimum so a pass that lands on the edge does not spin.
    let until = until.clamp(0.016, PREVIEW_MARKER_BLINK_ON);
    if let Ok(duration) = core::time::Duration::try_from_secs_f64(until) {
        ctx.request_repaint_after(duration);
    }
    preview_marker_visible_at(time)
}

const IMAGE_ZOOM_MIN: f32 = 0.5;
const IMAGE_ZOOM_MAX: f32 = 16.0;
/// Fit-relative zoom at reset / first open: slightly under 1 so images aren't flush
/// with the viewport edges (padding on the constraining axis).
pub(crate) const IMAGE_ZOOM_DEFAULT: f32 = 0.92;
/// Relative zoom change per mouse-wheel notch (~50px of `smooth_scroll_delta`).
const IMAGE_ZOOM_WHEEL_STEP: f32 = 0.035;
/// Typical egui wheel notch size in points of `smooth_scroll_delta.y`.
const IMAGE_ZOOM_SCROLL_NOTCH: f32 = 50.0;
const IMAGE_PAN_EDGE_PAD: f32 = 8.0 * 4.0;

/// Zoom 1.0 = fit in viewport; values above enlarge. Pan is in viewport pixels.
/// Default / reset uses [`IMAGE_ZOOM_DEFAULT`] (slightly zoomed out).
#[derive(Debug, Clone)]
pub struct ImageViewTransform {
    pub zoom: f32,
    pub(crate) pan: Vec2,
    /// Pointer start + pan at drag start while panning.
    pub(crate) pan_drag: Option<(Pos2, Vec2)>,
}

impl Default for ImageViewTransform {
    fn default() -> Self {
        Self {
            zoom: IMAGE_ZOOM_DEFAULT,
            pan: Vec2::ZERO,
            pan_drag: None,
        }
    }
}

impl ImageViewTransform {
    pub fn reset(&mut self) {
        self.zoom = IMAGE_ZOOM_DEFAULT;
        self.pan = Vec2::ZERO;
        self.pan_drag = None;
    }

    pub(crate) fn is_zoomed(&self) -> bool {
        self.zoom > 1.01
    }

    pub(crate) fn needs_reset_button(&self) -> bool {
        self.zoom != IMAGE_ZOOM_DEFAULT || self.pan != Vec2::ZERO
    }

    /// Whether to show the zoom percentage (hidden at the default fit-out zoom).
    pub(crate) fn shows_zoom_label(&self) -> bool {
        (self.zoom - IMAGE_ZOOM_DEFAULT).abs() > 0.005
    }
}

pub(crate) fn clamp_image_zoom(z: f32) -> f32 {
    z.clamp(IMAGE_ZOOM_MIN, IMAGE_ZOOM_MAX)
}

pub(crate) fn scroll_zoom_factor(delta_y: f32) -> f32 {
    if delta_y == 0.0 {
        return 1.0;
    }
    // Proportional to delta so trackpads zoom smoothly; one notch ≈ WHEEL_STEP.
    (1.0 + IMAGE_ZOOM_WHEEL_STEP).powf(delta_y / IMAGE_ZOOM_SCROLL_NOTCH)
}

/// Displayed image rect inside the viewport.
pub(crate) fn image_content_rect(
    viewport: egui::Rect,
    image_size: Vec2,
    zoom: f32,
    pan: Vec2,
) -> egui::Rect {
    if viewport.width() <= 0.0 || viewport.height() <= 0.0 {
        return egui::Rect::NOTHING;
    }
    if image_size.x <= 0.0 || image_size.y <= 0.0 {
        return viewport;
    }
    let fit = (viewport.width() / image_size.x).min(viewport.height() / image_size.y);
    let scale = fit * zoom;
    let w = image_size.x * scale;
    let h = image_size.y * scale;
    let x = viewport.left() + (viewport.width() - w) * 0.5 + pan.x;
    let y = viewport.top() + (viewport.height() - h) * 0.5 + pan.y;
    egui::Rect::from_min_size(egui::pos2(x, y), Vec2::new(w, h))
}

pub(crate) fn clamp_image_pan(
    viewport: egui::Rect,
    image_size: Vec2,
    zoom: f32,
    mut pan: Vec2,
) -> Vec2 {
    let content = image_content_rect(viewport, image_size, zoom, pan);
    let pad = IMAGE_PAN_EDGE_PAD;
    if content.width() <= viewport.width() {
        pan.x = 0.0;
    } else {
        let min_x = viewport.right() - content.width() - pad;
        let max_x = viewport.left() + pad;
        if content.left() < min_x {
            pan.x += min_x - content.left();
        }
        if content.left() > max_x {
            pan.x += max_x - content.left();
        }
    }
    if content.height() <= viewport.height() {
        pan.y = 0.0;
    } else {
        let min_y = viewport.bottom() - content.height() - pad;
        let max_y = viewport.top() + pad;
        if content.top() < min_y {
            pan.y += min_y - content.top();
        }
        if content.top() > max_y {
            pan.y += max_y - content.top();
        }
    }
    pan
}

pub(crate) fn zoom_image_at_cursor(
    viewport: egui::Rect,
    image_size: Vec2,
    zoom: f32,
    pan: Vec2,
    cursor: Pos2,
    factor: f32,
) -> (f32, Vec2) {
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

/// Screen-space edge of one checkerboard square, in points.
const TRANSPARENCY_TILE: f32 = 8.0;
const TRANSPARENCY_TEX_NAME: &str = "sqyre_transparency_grid";

/// Lazily uploaded 2×2 checkerboard (power-of-two so `Repeat` wrap works on
/// WebGL). Cached in [`egui::Context`] data so every preview shares one texture.
fn transparency_texture(ctx: &egui::Context) -> egui::TextureHandle {
    crate::widgets::texture::cached_texture(
        ctx,
        TRANSPARENCY_TEX_NAME,
        egui::TextureOptions {
            magnification: egui::TextureFilter::Nearest,
            minification: egui::TextureFilter::Nearest,
            wrap_mode: egui::TextureWrapMode::Repeat,
            mipmap_mode: None,
        },
        || {
            let tokens = crate::theme::tokens();
            let (light, dark) = (tokens.checker_light, tokens.checker_dark);
            egui::ColorImage::new([2, 2], vec![light, dark, dark, light])
        },
    )
}

/// How the transparency checkerboard meets the image rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CheckerboardEdge {
    /// One point past each side, so a capture or collection boundary reads
    /// against the surrounding UI.
    Outset,
    /// Flush with the image. Item icons sit in their own cell and should not
    /// grow a checkerboard halo.
    Flush,
}

/// Checkerboard painted under image content so transparent pixels — and hence
/// the real image edges — are visible. Paint before the image; `corner_radius`
/// matches whatever rounding the image on top applies.
pub(crate) fn paint_checkerboard(
    painter: &egui::Painter,
    rect: egui::Rect,
    corner_radius: f32,
    edge: CheckerboardEdge,
) {
    if !rect.is_positive() {
        return;
    }
    let board = match edge {
        CheckerboardEdge::Outset => rect.expand(1.0),
        CheckerboardEdge::Flush => rect,
    };
    let tex = transparency_texture(painter.ctx());
    // One texture repeat covers two squares in each axis.
    let uv = egui::Rect::from_min_size(egui::Pos2::ZERO, board.size() / (2.0 * TRANSPARENCY_TILE));
    painter.add(
        egui::epaint::RectShape::filled(board, corner_radius, egui::Color32::WHITE)
            .with_texture(tex.id(), uv),
    );
}

/// UV rect covering a whole texture.
pub(crate) const FULL_UV: egui::Rect = egui::Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0));

/// `tex` stretched over `rect` on a square-cornered checkerboard
/// ([`paint_checkerboard`]).
pub(crate) fn paint_checkered_image(
    painter: &egui::Painter,
    rect: egui::Rect,
    tex: egui::TextureId,
    edge: CheckerboardEdge,
) {
    paint_checkerboard(painter, rect, 0.0, edge);
    painter.image(tex, rect, FULL_UV, egui::Color32::WHITE);
}

/// Widget form of [`paint_checkerboard`]: allocate `size`, draw the board under
/// it, then `ui.put` an `egui::Image` on top. Used by previews outside the
/// zoomable viewports, which paint `Painter::image` directly.
pub(crate) fn add_checkered_image(
    ui: &mut egui::Ui,
    tex: &egui::TextureHandle,
    size: Vec2,
    sense: egui::Sense,
    corner_radius: f32,
    edge: CheckerboardEdge,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(size, sense);
    paint_checkerboard(ui.painter(), rect, corner_radius, edge);
    ui.put(
        rect,
        egui::Image::new((tex.id(), size))
            .sense(sense)
            .corner_radius(corner_radius),
    )
}

/// Image pixels (`image_size`, origin top-left) → screen points in `display`;
/// `.inverse()` maps pointer positions back. An empty image maps as 1×1.
pub(crate) fn image_to_screen(image_size: Vec2, display: egui::Rect) -> egui::emath::RectTransform {
    let image = egui::Rect::from_min_size(Pos2::ZERO, image_size.max(Vec2::splat(1.0)));
    egui::emath::RectTransform::from_to(image, display)
}

/// Aspect-preserving scale that fits `w`×`h` inside a `max_w`×`max_h` box.
///
/// Dimensions below 1.0 are treated as 1.0 to avoid a divide-by-zero or
/// negative scale for degenerate source sizes.
pub(crate) fn fit_scale(w: f32, h: f32, max_w: f32, max_h: f32) -> f32 {
    let w = w.max(1.0);
    let h = h.max(1.0);
    (max_w / w).min(max_h / h)
}

/// Fit `w`×`h` inside a `max_w`×`max_h` box, preserving aspect ratio.
///
/// May scale up past the source size; see [`fit_in_box_no_upscale`] to cap at 1×.
pub(crate) fn fit_in_box(w: f32, h: f32, max_w: f32, max_h: f32) -> Vec2 {
    let scale = fit_scale(w, h, max_w, max_h);
    Vec2::new(w.max(1.0) * scale, h.max(1.0) * scale)
}

/// Shortest painted side for catalog thumbs. Hairline sources (e.g. 80×2 UI
/// chrome) otherwise collapse below a pixel at fractional `pixels_per_point`
/// and AA into white noise.
pub(crate) const ICON_THUMB_MIN_SIDE: f32 = 4.0;

/// Letterbox an item icon inside a thumb cell (always show the full image).
///
/// Floors the short side to [`ICON_THUMB_MIN_SIDE`] (clamped to the cell) so
/// extreme-aspect strips stay visible instead of sub-pixel sparkle.
pub(crate) fn fit_icon_thumb(w: f32, h: f32, max_w: f32, max_h: f32) -> Vec2 {
    let size = fit_in_box(w, h, max_w, max_h);
    let min_x = ICON_THUMB_MIN_SIDE.min(max_w);
    let min_y = ICON_THUMB_MIN_SIDE.min(max_h);
    Vec2::new(size.x.clamp(min_x, max_w), size.y.clamp(min_y, max_h))
}

/// Fit `w`×`h` inside a `max_w`×`max_h` box, preserving aspect ratio, without
/// enlarging sources that are already smaller than the box.
pub(crate) fn fit_in_box_no_upscale(w: f32, h: f32, max_w: f32, max_h: f32) -> Vec2 {
    let scale = fit_scale(w, h, max_w, max_h).min(1.0);
    Vec2::new(w.max(1.0) * scale, h.max(1.0) * scale)
}

/// [`fit_in_box_no_upscale`] into `max`, the width also capped at `ui`'s
/// visible content width: tooltips and tip bodies do not clip children
/// horizontally, so a fixed-size image would paint past a narrow host.
pub(crate) fn fit_in_visible(ui: &egui::Ui, w: f32, h: f32, max: Vec2) -> Vec2 {
    let max_w = max.x.min(crate::layout::visible_content_width(ui));
    fit_in_box_no_upscale(w, h, max_w, max.y)
}

/// Apply wheel zoom while the pointer hovers `viewport`; updates `view` in place.
///
/// Consumes [`egui::InputState::smooth_scroll_delta`] so a nesting
/// [`egui::ScrollArea`] does not also scroll when the user zooms the preview.
pub(crate) fn handle_scroll_zoom(
    ui: &egui::Ui,
    viewport: egui::Rect,
    image_size: Vec2,
    view: &mut ImageViewTransform,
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
    // Content runs before ScrollArea applies wheel offset; clear so parents stay put.
    ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
}

/// Primary-drag pans when zoomed. Returns true if this interaction consumed the drag.
pub(crate) fn handle_pan_drag(
    resp: &egui::Response,
    viewport: egui::Rect,
    image_size: Vec2,
    view: &mut ImageViewTransform,
) -> bool {
    if !view.is_zoomed() {
        view.pan_drag = None;
        return false;
    }
    if resp.drag_started() {
        if let Some(pos) = resp.interact_pointer_pos() {
            view.pan_drag = Some((pos, view.pan));
        }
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
    true
}

/// Middle-drag pans when zoomed. Returns true while that pan owns the pointer,
/// so a selection drag can use the primary and secondary buttons.
pub(crate) fn handle_middle_pan(
    ui: &egui::Ui,
    resp: &egui::Response,
    viewport: egui::Rect,
    image_size: Vec2,
    view: &mut ImageViewTransform,
) -> bool {
    if !view.is_zoomed() {
        view.pan_drag = None;
        return false;
    }
    if resp.drag_started() && !ui.input(|i| i.pointer.button_down(egui::PointerButton::Middle)) {
        view.pan_drag = None;
        return false;
    }
    let middle = ui.input(|i| i.pointer.button_down(egui::PointerButton::Middle))
        || resp.dragged_by(egui::PointerButton::Middle);
    if !middle && view.pan_drag.is_none() {
        return false;
    }
    if resp.drag_started() && ui.input(|i| i.pointer.button_down(egui::PointerButton::Middle)) {
        if let Some(pos) = resp.interact_pointer_pos() {
            view.pan_drag = Some((pos, view.pan));
        }
    }
    if view.pan_drag.is_none() {
        return false;
    }
    if resp.dragged() {
        if let (Some((start, base)), Some(pos)) = (view.pan_drag, resp.interact_pointer_pos()) {
            view.pan = clamp_image_pan(viewport, image_size, view.zoom, base + (pos - start));
        }
    }
    if resp.drag_stopped() {
        view.pan_drag = None;
    }
    true
}

/// Side of a catalog process icon (matches the list row icon size).
pub(crate) const PROCESS_ICON_SIDE: f32 = crate::layout::metrics::ICON_SIZE;

/// Draw a square process icon (non-interactive).
pub(crate) fn paint_process_icon(ui: &mut egui::Ui, tex: &egui::TextureHandle, side: f32) {
    let side = side.max(1.0);
    ui.add(
        egui::Image::new((tex.id(), egui::Vec2::splat(side)))
            .fit_to_exact_size(egui::Vec2::splat(side))
            .maintain_aspect_ratio(true)
            .sense(egui::Sense::hover()),
    );
}

#[cfg(test)]
mod tests {

    #[test]
    fn fit_in_visible_caps_width_at_the_visible_content() {
        use crate::widgets::test_util::{input, paint, screen};
        let ctx = egui::Context::default();
        let mut fitted = (Vec2::ZERO, 0.0);
        paint(&ctx, input(screen(120.0, 400.0)), |ui| {
            let visible = crate::layout::visible_content_width(ui);
            fitted = (
                fit_in_visible(ui, 400.0, 100.0, Vec2::new(340.0, 240.0)),
                visible,
            );
        });
        let (size, visible) = fitted;
        assert!(visible < 340.0, "the host is narrower than the box");
        assert!(
            (size.x - visible).abs() < 0.01,
            "width capped: {size:?} vs {visible}"
        );
        assert!(
            (size.x / size.y - 4.0).abs() < 0.01,
            "aspect kept: {size:?}"
        );
    }

    #[test]
    fn checkered_image_paints_board_then_the_whole_texture() {
        let ctx = egui::Context::default();
        let tex = ctx.load_texture(
            "t",
            egui::ColorImage::filled([2, 2], egui::Color32::RED),
            egui::TextureOptions::NEAREST,
        );
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(40.0, 30.0));
        let shapes = crate::widgets::test_util::paint(&ctx, egui::RawInput::default(), |ui| {
            paint_checkered_image(ui.painter(), rect, tex.id(), CheckerboardEdge::Flush);
        });
        let [board, image] = shapes.as_slice() else {
            panic!("board and image: {shapes:?}");
        };
        assert!(matches!(&board.shape, egui::Shape::Rect(r) if r.rect == rect));
        let egui::Shape::Mesh(mesh) = &image.shape else {
            panic!("image mesh: {image:?}");
        };
        assert_eq!(mesh.texture_id, tex.id());
        let uv = egui::Rect::from_points(&mesh.vertices.iter().map(|v| v.uv).collect::<Vec<_>>());
        assert_eq!(uv, FULL_UV);
    }

    use super::*;

    #[test]
    fn zoom_clamps_and_scroll_factor_is_symmetric() {
        assert_eq!(clamp_image_zoom(0.1), IMAGE_ZOOM_MIN);
        assert_eq!(clamp_image_zoom(100.0), IMAGE_ZOOM_MAX);
        let up = scroll_zoom_factor(IMAGE_ZOOM_SCROLL_NOTCH);
        let down = scroll_zoom_factor(-IMAGE_ZOOM_SCROLL_NOTCH);
        assert!((up - (1.0 + IMAGE_ZOOM_WHEEL_STEP)).abs() < 1e-5);
        assert!((up * down - 1.0).abs() < 1e-5);
        let half = scroll_zoom_factor(IMAGE_ZOOM_SCROLL_NOTCH * 0.5);
        assert!(half > 1.0 && half < up);
    }

    #[test]
    fn default_zoom_is_slightly_under_fit() {
        const { assert!(IMAGE_ZOOM_DEFAULT < 1.0) };
        let v = ImageViewTransform::default();
        assert_eq!(v.zoom, IMAGE_ZOOM_DEFAULT);
        assert!(!v.needs_reset_button());
        assert!(!v.shows_zoom_label());
        let mut z = v;
        z.zoom = 1.0;
        assert!(z.needs_reset_button());
        assert!(z.shows_zoom_label());
        z.reset();
        assert_eq!(z.zoom, IMAGE_ZOOM_DEFAULT);
    }

    #[test]
    fn fit_in_box_preserves_aspect_and_bounds() {
        let wide = fit_in_box(64.0, 32.0, 30.0, 18.0);
        assert!((wide.x / wide.y - 2.0).abs() < 0.01);
        assert!(wide.x <= 30.0 + 0.01 && wide.y <= 18.0 + 0.01);

        let tall = fit_in_box(16.0, 32.0, 30.0, 18.0);
        assert!((tall.x / tall.y - 0.5).abs() < 0.01);
        assert!((tall.y - 18.0).abs() < 0.01);

        // A square box degenerates to the common "fit_thumb(w, h, max)" shape.
        let square = fit_in_box(200.0, 100.0, 50.0, 50.0);
        assert!((square.x - 50.0).abs() < 0.01);
        assert!((square.y - 25.0).abs() < 0.01);
    }

    #[test]
    fn fit_icon_thumb_letterboxes() {
        let wide = fit_icon_thumb(64.0, 48.0, 30.0, 18.0);
        assert!((wide.x - 24.0).abs() < 0.01);
        assert!((wide.y - 18.0).abs() < 0.01);

        let square = fit_icon_thumb(64.0, 64.0, 18.0, 18.0);
        assert!((square.x - 18.0).abs() < 0.01);
        assert!((square.y - 18.0).abs() < 0.01);
    }

    #[test]
    fn fit_icon_thumb_floors_hairline_strips() {
        // 80×2 chrome strip in a 12×12 tip cell: natural fit is 12×0.3.
        let tip = fit_icon_thumb(80.0, 2.0, 12.0, 12.0);
        assert!((tip.x - 12.0).abs() < 0.01);
        assert!((tip.y - ICON_THUMB_MIN_SIDE).abs() < 0.01);

        let tall = fit_icon_thumb(2.0, 80.0, 12.0, 12.0);
        assert!((tall.x - ICON_THUMB_MIN_SIDE).abs() < 0.01);
        assert!((tall.y - 12.0).abs() < 0.01);
    }

    #[test]
    fn fit_in_box_no_upscale_never_grows_small_sources() {
        let grown = fit_in_box(10.0, 10.0, 96.0, 96.0);
        assert!(grown.x > 10.0);

        let capped = fit_in_box_no_upscale(10.0, 10.0, 96.0, 96.0);
        assert_eq!(capped, Vec2::splat(10.0));

        let shrunk = fit_in_box_no_upscale(200.0, 100.0, 96.0, 96.0);
        assert!((shrunk.x - 96.0).abs() < 0.01);
        assert!((shrunk.y - 48.0).abs() < 0.01);
    }

    #[test]
    fn checkerboard_tiles_the_preview_rect() {
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 8.0), egui::vec2(40.0, 24.0));
        let out = crate::widgets::test_util::paint(&ctx, egui::RawInput::default(), |ui| {
            paint_checkerboard(ui.painter(), rect, 0.0, CheckerboardEdge::Outset);
        });
        let board = rect.expand(1.0);
        let expected_uv =
            egui::Rect::from_min_size(egui::Pos2::ZERO, board.size() / (2.0 * TRANSPARENCY_TILE));
        let painted = out.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(r) => {
                r.rect == board && r.brush.as_ref().is_some_and(|b| b.uv == expected_uv)
            }
            _ => false,
        });
        assert!(
            painted,
            "checkerboard did not paint a padded textured rect over {rect:?}"
        );
    }

    #[test]
    fn checkerboard_flush_stays_on_the_image_rect() {
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 8.0), egui::vec2(40.0, 24.0));
        let out = crate::widgets::test_util::paint(&ctx, egui::RawInput::default(), |ui| {
            paint_checkerboard(ui.painter(), rect, 0.0, CheckerboardEdge::Flush);
        });
        let expected_uv =
            egui::Rect::from_min_size(egui::Pos2::ZERO, rect.size() / (2.0 * TRANSPARENCY_TILE));
        let painted = out.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(r) => {
                r.rect == rect && r.brush.as_ref().is_some_and(|b| b.uv == expected_uv)
            }
            _ => false,
        });
        assert!(painted, "flush checkerboard did not stay on {rect:?}");
        let halo = rect.expand(1.0);
        let spilled = out.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(r) => r.rect == halo,
            _ => false,
        });
        assert!(!spilled, "flush checkerboard painted an outset edge");
    }

    #[test]
    fn image_to_screen_maps_pixels_and_pointer_back() {
        let display = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), Vec2::new(200.0, 100.0));
        let to_screen = image_to_screen(Vec2::new(100.0, 50.0), display);
        assert_eq!(to_screen * Pos2::ZERO, display.min);
        assert_eq!(to_screen * egui::pos2(100.0, 50.0), display.max);
        assert_eq!(to_screen * egui::pos2(25.0, 10.0), egui::pos2(60.0, 40.0));
        assert_eq!(
            to_screen.inverse() * egui::pos2(60.0, 40.0),
            egui::pos2(25.0, 10.0)
        );
        // An empty image maps as 1×1 instead of dividing by zero.
        let empty = image_to_screen(Vec2::ZERO, display);
        assert_eq!(empty * egui::pos2(1.0, 1.0), display.max);
    }

    #[test]
    fn content_rect_centers_at_zoom_one() {
        let vp = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(200.0, 100.0));
        let img = Vec2::new(100.0, 100.0);
        let r = image_content_rect(vp, img, 1.0, Vec2::ZERO);
        assert!((r.height() - 100.0).abs() < 0.01);
        assert!((r.center().x - 100.0).abs() < 0.01);
        let padded = image_content_rect(vp, img, IMAGE_ZOOM_DEFAULT, Vec2::ZERO);
        assert!(padded.height() < r.height());
        assert!((padded.center().y - r.center().y).abs() < 0.01);
    }

    #[test]
    fn preview_marker_blink_matches_a_caret() {
        assert!(preview_marker_visible_at(0.0));
        assert!(preview_marker_visible_at(0.4));
        assert!(!preview_marker_visible_at(0.6));
        assert!(!preview_marker_visible_at(1.0));
        assert!(preview_marker_visible_at(1.1));

        let ctx = egui::Context::default();
        let screen = crate::widgets::test_util::screen(80.0, 40.0);
        let phase = |time: f64| {
            let on = std::cell::Cell::new(false);
            crate::widgets::test_util::paint(
                &ctx,
                egui::RawInput {
                    time: Some(time),
                    ..crate::widgets::test_util::input(screen)
                },
                |ui| {
                    on.set(preview_marker_blink_on(ui.ctx()));
                },
            );
            on.get()
        };
        assert!(phase(0.0));
        assert!(!phase(0.6));
        assert!(phase(1.1));
    }
}
