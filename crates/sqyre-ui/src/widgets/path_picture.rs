//! The drawing of a mouse path, fitted to its own size: a dot where it
//! starts, its line, and a ring where it ends (`data-editor-forms.md`).

use std::sync::Arc;
use std::time::Duration;

use sqyre_domain::PathStep;
use sqyre_theme::{Line, Marker, Picture, Radius, Theme};

use super::drawn::{Pen, Points};
use super::image_view::{allocate_fitted, fit_scale};
use crate::shell::to_egui_color;
use crate::view::ShowCx;

/// The shape of the drawing, whatever the path's.
const SHAPE: egui::Vec2 = egui::vec2(16.0, 9.0);

/// What a mouse path's steps are, in words.
pub fn path_words(steps: &[PathStep]) -> String {
    let count = steps.len();
    let noun = if count == 1 { "step" } else { "steps" };
    let ms = steps.iter().map(|step| u64::from(step.ms)).sum();
    format!(
        "{count} {noun}, {:.1} s",
        Duration::from_millis(ms).as_secs_f64()
    )
}

/// A mouse path as the form of it shows it: as wide as the form.
pub fn path_canvas(cx: &mut ShowCx<'_>, steps: &[PathStep], alt: &str) {
    let (ui, rest) = cx.split();
    let width = ui.available_width();
    let height = Picture::Form.height(width * SHAPE.y / SHAPE.x);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    paint_path(ui.painter(), rest.theme, rect, steps);
    super::labeled(&response, egui::Role::Label, true, alt);
}

/// A mouse path in a tooltip, no larger than `max`, and where `worded` its
/// steps and time in words.
pub(super) fn show_path(
    ui: &mut egui::Ui,
    theme: &Theme,
    steps: &Arc<[PathStep]>,
    max: egui::Vec2,
    worded: bool,
) {
    crate::layout::centred_row(ui, |ui| {
        let (rect, _) = allocate_fitted(ui, SHAPE, max);
        paint_path(ui.painter(), theme, rect, steps);
        if worded {
            ui.label(path_words(steps));
        }
    });
}

/// Draw `steps` fitted into `rect`.
pub(super) fn paint_path(
    painter: &egui::Painter,
    theme: &Theme,
    rect: egui::Rect,
    steps: &[PathStep],
) {
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let pen = Pen::new(&painter);
    let palette = theme.palette();
    pen.rect_filled(
        rect,
        Points::from(Radius::Sm),
        to_egui_color(palette.canvas),
    );
    let accent = to_egui_color(palette.accent);
    let ring = Points::from(Marker::PointDot);
    let line = fitted(steps, rect.shrink(2.0 * ring.get()));
    let (Some(&start), Some(&end)) = (line.first(), line.last()) else {
        return;
    };
    pen.line(line, pen.stroke(Points::from(Line::Hairline), accent));
    pen.circle_filled(start, ring, accent);
    pen.circle_stroke(end, ring, pen.stroke(Points::from(Line::Focus), accent));
}

/// Where the path goes inside `room`, its start first. Places nearer to each
/// other than half a point are one.
fn fitted(steps: &[PathStep], room: egui::Rect) -> Vec<egui::Pos2> {
    let mut at = egui::Vec2::ZERO;
    let mut places = vec![at];
    places.extend(steps.iter().map(|step| {
        at += egui::vec2(step.dx as f32, step.dy as f32);
        at
    }));
    let bounds = egui::Rect::from_points(
        &places
            .iter()
            .map(|place| place.to_pos2())
            .collect::<Vec<_>>(),
    );
    let scale = fit_scale(bounds.width(), bounds.height(), room.width(), room.height());
    let fit = |place: &egui::Vec2| room.center() + (*place - bounds.center().to_vec2()) * scale;
    let mut line: Vec<egui::Pos2> = Vec::new();
    for place in places.iter().map(fit) {
        if line.last().is_none_or(|last| last.distance(place) >= 0.5) {
            line.push(place);
        }
    }
    if let (Some(last), Some(end)) = (line.last_mut(), places.last().map(fit)) {
        *last = end;
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(steps: &[(i32, i32)]) -> Vec<PathStep> {
        let steps = steps.iter().map(|&(dx, dy)| PathStep { ms: 400, dx, dy });
        steps.collect()
    }

    #[test]
    fn a_path_fills_its_room_and_keeps_its_shape() {
        let room = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(200.0, 100.0));
        // Right 50, then down 50: a square's two sides, as high as the room.
        assert_eq!(
            fitted(&steps(&[(50, 0), (0, 50)]), room),
            [
                egui::pos2(60.0, 10.0),
                egui::pos2(160.0, 10.0),
                egui::pos2(160.0, 110.0)
            ]
        );
        assert_eq!(fitted(&[], room), [room.center()]);
    }

    #[test]
    fn a_paths_words_are_its_steps_and_time() {
        assert_eq!(
            path_words(&steps(&[(1, 0), (1, 0), (1, 0)])),
            "3 steps, 1.2 s"
        );
        assert_eq!(path_words(&steps(&[(1, 0)])), "1 step, 0.4 s");
    }
}
