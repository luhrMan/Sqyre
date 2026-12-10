//! "Where found" find markers: locate, stroke, chip, and hover previews.

use super::*;

pub(super) fn find_at(entries: &[ActionLogEntry], loc: (usize, usize)) -> Option<&LogFind> {
    entries.get(loc.0)?.finds().get(loc.1)
}

/// A find's context image plus the rect (image pixel coords) to stroke on it.
pub(super) type ContextMark<'a> = (&'a LogImage, (i32, i32, i32, i32));

/// Resolve a find's context to `(image, rect-in-image-pixels)` — `Step`
/// contexts index the parent pipeline's steps; `Image` contexts carry their own.
pub(super) fn find_context_image<'a>(
    entries: &'a [ActionLogEntry],
    entry_idx: usize,
    find: &'a LogFind,
) -> Option<ContextMark<'a>> {
    match &find.context {
        Some(FindContext::Image { image, rect }) => Some((image.as_ref(), *rect)),
        Some(FindContext::Step { step, rect }) => match entries.get(entry_idx) {
            Some(ActionLogEntry::ItemPipeline { steps, .. }) => {
                steps.get(*step).map(|img| (img, *rect))
            }
            _ => None,
        },
        None => None,
    }
}

/// Whether the find's context image is painted somewhere this frame (then the
/// in-place stroke covers it; otherwise the hover tooltip shows it).
/// `visible` is the list of entries currently painted in the scroll.
pub(super) fn context_displayed(
    entries: &[ActionLogEntry],
    visible: &[usize],
    state: &LogsWindowState,
    entry_idx: usize,
    find: &LogFind,
) -> bool {
    match &find.context {
        Some(FindContext::Image { image, .. }) => visible.iter().any(
            |&i| matches!(&entries[i], ActionLogEntry::Image(img) if Arc::ptr_eq(&img.pixels, &image.pixels)),
        ),
        Some(FindContext::Step { .. }) => state.selected_item == Some(entry_idx),
        None => true,
    }
}

/// Context rects of the active (hovered-last-frame / pinned) finds that land
/// inside `img` — matched by shared pixel allocation.
pub(super) fn find_marks_for_image(
    entries: &[ActionLogEntry],
    state: &LogsWindowState,
    img: &LogImage,
) -> Vec<(i32, i32, i32, i32)> {
    [state.hovered_prev, state.pinned_find]
        .into_iter()
        .flatten()
        .filter_map(|loc| find_at(entries, loc).map(|f| (loc.0, f)))
        .filter_map(|(ei, f)| find_context_image(entries, ei, f))
        .filter(|(ctx_img, _)| Arc::ptr_eq(&ctx_img.pixels, &img.pixels))
        .map(|(_, r)| r)
        .collect()
}

/// What the zoom-view click-inspect tooltip shows.
#[derive(Clone)]
pub(super) enum Inspect {
    /// `(entry idx, find idx)` — resolved against `entries` each frame.
    Find(usize, usize),
    /// An in-image annotation (OCR word box) — payload copied out of the image.
    Annotation(ImageAnnotation),
}

/// A mark (find or annotation) resolved against a displayed image.
pub(super) struct ImageMark {
    /// Inspect payload for the click tooltip.
    pub(super) target: Inspect,
    /// Marker rect in `LogImage` pixel coords.
    pub(super) rect: (i32, i32, i32, i32),
}

/// Every find whose context image is `img` — the zoom view strokes and
/// click-inspects all of them.
pub(super) fn finds_for_image(entries: &[ActionLogEntry], img: &LogImage) -> Vec<ImageMark> {
    entries
        .iter()
        .enumerate()
        .flat_map(|(ei, e)| {
            e.finds().iter().enumerate().filter_map(move |(fi, f)| {
                find_context_image(entries, ei, f)
                    .filter(|(ci, _)| Arc::ptr_eq(&ci.pixels, &img.pixels))
                    .map(|(_, rect)| ImageMark {
                        target: Inspect::Find(ei, fi),
                        rect,
                    })
            })
        })
        .collect()
}

/// Inspect target of the smallest mark under `pos` (pointer → image coords).
pub(super) fn mark_at(
    marks: &[ImageMark],
    display: egui::Rect,
    image_size: egui::Vec2,
    pos: egui::Pos2,
) -> Option<Inspect> {
    if !display.is_positive() || !display.contains(pos) {
        return None;
    }
    let at = image_view::image_to_screen(image_size, display).inverse() * pos;
    let (ix, iy) = (at.x as i32, at.y as i32);
    marks
        .iter()
        .filter(|m| {
            let (l, t, r, b) = m.rect;
            ix >= l && ix < r && iy >= t && iy < b
        })
        .min_by_key(|m| {
            let (l, t, r, b) = m.rect;
            (r - l) as i64 * (b - t) as i64
        })
        .map(|m| m.target.clone())
}

/// `rect` (LogImage pixel coords, half-open) → screen rect inside `display`.
pub(super) fn find_rect_on_display(
    display: egui::Rect,
    img_w: u32,
    img_h: u32,
    rect: (i32, i32, i32, i32),
) -> egui::Rect {
    if img_w == 0 || img_h == 0 {
        return egui::Rect::NOTHING;
    }
    let (l, t, r, b) = rect;
    let to_screen = image_view::image_to_screen(egui::vec2(img_w as f32, img_h as f32), display);
    to_screen
        .transform_rect(egui::Rect::from_min_max(
            egui::pos2(l as f32, t as f32),
            egui::pos2(r as f32, b as f32),
        ))
        .intersect(display)
}

/// Stroke `rect` (LogImage pixel coords, half-open) over `display` (screen rect).
pub(super) fn stroke_find_rect(
    painter: &egui::Painter,
    display: egui::Rect,
    img_w: u32,
    img_h: u32,
    rect: (i32, i32, i32, i32),
    stroke: egui::Stroke,
) {
    let mark = find_rect_on_display(display, img_w, img_h, rect);
    if mark.is_positive() {
        painter.rect_stroke(mark, 0.0, stroke, egui::StrokeKind::Inside);
    }
}

/// Rects of every mark on `img`: its finds, then its annotations.
pub(super) fn mark_rects(entries: &[ActionLogEntry], img: &LogImage) -> Vec<(i32, i32, i32, i32)> {
    finds_for_image(entries, img)
        .into_iter()
        .map(|m| m.rect)
        .chain(img.annotations.iter().map(|a| a.rect))
        .collect()
}

/// Stroke `rest` marks over `display` in the resting colour, then the `hot`
/// (hovered / pinned) ones highlighted on top.
pub(super) fn stroke_marks(
    painter: &egui::Painter,
    display: egui::Rect,
    img: &LogImage,
    rest: &[(i32, i32, i32, i32)],
    hot: &[(i32, i32, i32, i32)],
) {
    let strokes = [tokens().image_mark_stroke(), tokens().focus_stroke()];
    for (rects, stroke) in [rest, hot].into_iter().zip(strokes) {
        for &rect in rects {
            stroke_find_rect(painter, display, img.width, img.height, rect, stroke);
        }
    }
}

/// `(entry_idx, find_idx)` locates `find`; `visible` lists the entries painted
/// in the scroll this frame.
pub(super) fn show_find_chip(
    ui: &mut egui::Ui,
    view: LogsView<'_>,
    state: &mut LogsWindowState,
    visible: &[usize],
    (entry_idx, find_idx): (usize, usize),
    find: &LogFind,
    hovered_now: &mut Option<(usize, usize)>,
) {
    let pinned = state.pinned_find == Some((entry_idx, find_idx));
    let resp = ui.add(crate::widgets::Button::chip(&find.label, pinned));
    if resp.hovered() {
        *hovered_now = Some((entry_idx, find_idx));
    }
    if resp.clicked() {
        state.pinned_find = if pinned {
            None
        } else {
            Some((entry_idx, find_idx))
        };
    }
    // On platforms without live desktop outlines the hover tooltip is the only
    // place to see the location — always show the context image there.
    let displayed =
        view.outlines_ok && context_displayed(view.entries, visible, state, entry_idx, find);
    resp.on_hover_ui(|ui| {
        find_hover_ui(ui, view, state, (entry_idx, find_idx), find, !displayed);
    });
}

/// Hover body for a find: its context image with the find stroked (when not
/// already on screen), the screen rect, and the pin hint.
pub(super) fn find_hover_ui(
    ui: &mut egui::Ui,
    view: LogsView<'_>,
    state: &mut LogsWindowState,
    (entry_idx, find_idx): (usize, usize),
    find: &LogFind,
    show_context: bool,
) {
    let LogsView {
        action_id,
        entries,
        outlines_ok,
    } = view;
    let pinned = state.pinned_find == Some((entry_idx, find_idx));
    if show_context {
        if let Some((img, rect)) = find_context_image(entries, entry_idx, find) {
            let key = TexKey::FindCtx {
                entry: entry_idx,
                find: find_idx,
            };
            if let Some(tex) = state.texture(ui.ctx(), action_id, key, img) {
                paint_hover_image(ui, &tex, img, &[], &[rect]);
            }
        }
    }
    let (l, t, r, b) = find.screen;
    ui.small(format!(
        "screen ({l},{t})–({r},{b})\n· {}×{}",
        (r - l).max(0),
        (b - t).max(0)
    ));
    if pinned {
        ui.weak("click to unpin · Esc unpins");
    } else if outlines_ok {
        ui.weak("click to pin on desktop");
    } else {
        ui.weak("click to pin");
    }
}

/// A log image fitted to a hover box (360×270 max) with `rest` and `hot`
/// marks stroked ([`stroke_marks`]).
pub(super) fn paint_hover_image(
    ui: &mut egui::Ui,
    tex: &TextureHandle,
    img: &LogImage,
    rest: &[(i32, i32, i32, i32)],
    hot: &[(i32, i32, i32, i32)],
) {
    let [tw, th] = tex.size();
    let size = image_view::fit_in_box(
        tw as f32,
        th as f32,
        360.0_f32.min(crate::layout::visible_content_width(ui)),
        270.0,
    );
    let (disp, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    image_view::paint_checkered_image(
        ui.painter(),
        disp,
        tex.id(),
        image_view::CheckerboardEdge::Outset,
    );
    stroke_marks(ui.painter(), disp, img, rest, hot);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(find: usize, rect: (i32, i32, i32, i32)) -> ImageMark {
        ImageMark {
            target: Inspect::Find(0, find),
            rect,
        }
    }

    fn hit(marks: &[ImageMark], display: egui::Rect, pos: egui::Pos2) -> Option<usize> {
        match mark_at(marks, display, egui::vec2(10.0, 10.0), pos)? {
            Inspect::Find(_, fi) => Some(fi),
            Inspect::Annotation(_) => None,
        }
    }

    /// A 10×10 image drawn at 2× from (100, 100): the pointer maps back to
    /// image pixels, and the smallest mark under it wins.
    #[test]
    fn mark_at_picks_the_smallest_mark_under_the_pointer() {
        let display = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(20.0, 20.0));
        let marks = [mark(0, (0, 0, 10, 10)), mark(1, (2, 2, 4, 4))];
        assert_eq!(hit(&marks, display, egui::pos2(106.0, 106.0)), Some(1));
        assert_eq!(hit(&marks, display, egui::pos2(116.0, 116.0)), Some(0));
        assert_eq!(hit(&marks, display, egui::pos2(99.0, 106.0)), None);
        assert_eq!(
            hit(&marks, egui::Rect::NOTHING, egui::pos2(106.0, 106.0)),
            None
        );
    }
}
