//! MatchCheck overlay paint helpers (boxes, heatmap texture).

use super::heatmap::{closeness_percent, heatmap_hover_allowed, hover_at_image};
use super::{
    no_match_box_caption, paint_mouse_follow_tooltip, score_passes, MatchCheckCache,
    MatchCheckData, MatchCheckHover, Scoring,
};
use crate::theme::tokens;
use crate::widgets::image_view::{self, ImageViewTransform};
use egui::{self, Color32};

pub(super) fn paint_match_box_caption(
    painter: &egui::Painter,
    content: egui::Rect,
    box_rect: egui::Rect,
    text: &str,
    color: Color32,
) {
    let font = painter.ctx().global_style().text_styles[&egui::TextStyle::Small].clone();
    let galley = painter.layout_no_wrap(text.to_owned(), font, color);
    let size = crate::widgets::pill::pill_size(galley.size());
    // Prefer above the box; fall inside the top edge if that would clip.
    let mut origin = egui::pos2(
        box_rect.center().x - size.x * 0.5,
        box_rect.min.y - size.y - 4.0,
    );
    if origin.y < content.min.y {
        origin.y = box_rect.min.y + 2.0;
    }
    origin.x = origin
        .x
        .clamp(content.min.x, (content.max.x - size.x).max(content.min.x));
    let badge = egui::Rect::from_min_size(origin, size);
    crate::widgets::pill::paint_pill_galley(
        painter,
        badge,
        crate::theme::tokens().scrim,
        galley,
        color,
    );
}

/// Template-sized boxes over `data`'s tolerance matches (or its best miss).
pub(crate) fn paint_tolerance_match_boxes(
    painter: &egui::Painter,
    content: egui::Rect,
    image_size: egui::Vec2,
    data: &MatchCheckData,
    scoring: Scoring,
) {
    let Scoring { method, tolerance } = scoring;
    let summary = &data.summary;
    let tolerance_matches = &data.tolerance_matches;
    let (tmpl_w, tmpl_h) = (data.tmpl_w, data.tmpl_h);
    if tmpl_w == 0 || tmpl_h == 0 || !summary.best_score.is_finite() {
        return;
    }
    let to_screen = crate::widgets::image_view::image_to_screen(image_size, content);
    let tmpl_size = egui::vec2(tmpl_w as f32, tmpl_h as f32);
    let match_rect = |x: f32, y: f32| {
        to_screen.transform_rect(egui::Rect::from_min_size(egui::pos2(x, y), tmpl_size))
    };
    if tolerance_matches.is_empty() {
        if score_passes(summary.best_score, method, tolerance) {
            return;
        }
        let rect = match_rect(summary.best_x as f32, summary.best_y as f32);
        let color = tokens().viz_fail;
        painter.rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(crate::theme::STROKE_FOCUS, color),
            egui::StrokeKind::Outside,
        );
        let pct = closeness_percent(summary.best_score, method);
        paint_match_box_caption(painter, content, rect, &no_match_box_caption(pct), color);
        return;
    }
    for m in tolerance_matches {
        if !score_passes(m.score, method, tolerance) {
            continue;
        }
        let is_best = m.x == summary.best_x && m.y == summary.best_y;
        let rect = match_rect(m.x as f32, m.y as f32);
        let color = if is_best {
            tokens().viz_pass
        } else {
            tokens().viz_within
        };
        painter.rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(if is_best { 2.0 } else { 1.5 }, color),
            egui::StrokeKind::Outside,
        );
        if is_best {
            let pct = closeness_percent(m.score, method);
            paint_match_box_caption(painter, content, rect, &format!("{pct:.1}%"), color);
        }
    }
}

pub(crate) fn paint_heatmap_overlay(
    ui: &mut egui::Ui,
    viewport: egui::Rect,
    view: &ImageViewTransform,
    cache: &MatchCheckCache,
    hover: &mut Option<MatchCheckHover>,
    scoring: Scoring,
) {
    let stamp = cache.data.stamp;
    let image_size = egui::vec2(stamp.display_w as f32, stamp.display_h as f32);
    let content = image_view::image_content_rect(viewport, image_size, view.zoom, view.pan);
    let painter = ui.painter_at(viewport);
    painter.image(
        cache.heatmap.id(),
        content,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    paint_tolerance_match_boxes(&painter, content, image_size, &cache.data, scoring);

    *hover = None;
    // Read the pointer without `ui.interact` — a second interactable over the
    // panel's click_and_drag rect steals the drag and interrupts pan/scroll.
    let pointer_down = ui.input(|i| i.pointer.any_down());
    let hover_pos = heatmap_hover_allowed(pointer_down, view.pan_drag.is_some())
        .then(|| ui.input(|i| i.pointer.hover_pos()))
        .flatten()
        .filter(|p| content.contains(*p));
    if let Some(pos) = hover_pos {
        let at = crate::widgets::image_view::image_to_screen(image_size, content).inverse() * pos;
        let (ix, iy) = (at.x.floor() as i32, at.y.floor() as i32);
        *hover = hover_at_image(
            &cache.data.match_map,
            (ix, iy),
            cache.data.tmpl_match_w,
            cache.data.tmpl_match_h,
            scoring,
            stamp,
        );
    }
    if let (Some(h), Some(pointer)) = (hover.as_ref(), hover_pos) {
        let tol_pct = Some(scoring.tolerance * 100.0);
        paint_mouse_follow_tooltip(ui.ctx(), pointer, viewport, h, tol_pct);
        ui.ctx().request_repaint();
    }
}
