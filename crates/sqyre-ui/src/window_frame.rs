//! The main window's own frame: the line just inside it and, while the
//! desktop's title bar is off, what stands in for one (edges that resize,
//! a toolbar that moves the window, and its buttons).

use egui::{CursorIcon, ResizeDirection, ViewportCommand};
use sqyre_theme::{Line, Radius, Space, Theme};

use crate::shell::to_egui_color;
use crate::widgets::drawn::{Pen, Points};
use crate::widgets::icon::{glyph, ButtonIcon};

/// How far in from an edge a press resizes the window.
fn grip(theme: &Theme) -> f32 {
    Points::space(Space::Sm, theme.density()).get()
}

fn maximized(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized == Some(true))
}

/// The edge or corner of `rect` that `pos` is within `grip` of, if any.
fn resize_direction_at(rect: egui::Rect, pos: egui::Pos2, grip: f32) -> Option<ResizeDirection> {
    if !rect.is_positive() || !rect.expand(grip).contains(pos) {
        return None;
    }
    let west = pos.x - rect.left() <= grip;
    let east = rect.right() - pos.x <= grip;
    let north = pos.y - rect.top() <= grip;
    let south = rect.bottom() - pos.y <= grip;
    match (north, south, west, east) {
        (true, _, true, _) => Some(ResizeDirection::NorthWest),
        (true, _, _, true) => Some(ResizeDirection::NorthEast),
        (_, true, true, _) => Some(ResizeDirection::SouthWest),
        (_, true, _, true) => Some(ResizeDirection::SouthEast),
        (true, ..) => Some(ResizeDirection::North),
        (_, true, ..) => Some(ResizeDirection::South),
        (_, _, true, _) => Some(ResizeDirection::West),
        (_, _, _, true) => Some(ResizeDirection::East),
        _ => None,
    }
}

const fn cursor_for(direction: ResizeDirection) -> CursorIcon {
    match direction {
        ResizeDirection::North => CursorIcon::ResizeNorth,
        ResizeDirection::South => CursorIcon::ResizeSouth,
        ResizeDirection::East => CursorIcon::ResizeEast,
        ResizeDirection::West => CursorIcon::ResizeWest,
        ResizeDirection::NorthEast => CursorIcon::ResizeNorthEast,
        ResizeDirection::SouthWest => CursorIcon::ResizeSouthWest,
        ResizeDirection::NorthWest => CursorIcon::ResizeNorthWest,
        ResizeDirection::SouthEast => CursorIcon::ResizeSouthEast,
    }
}

/// The edge the pointer is on, while the window's edges are Sqyre's.
fn edge_under_pointer(ctx: &egui::Context, theme: &Theme) -> Option<ResizeDirection> {
    if theme.window().decorations || maximized(ctx) {
        return None;
    }
    let pos = ctx.input(|i| i.pointer.interact_pos())?;
    resize_direction_at(ctx.content_rect(), pos, grip(theme))
}

/// Draw the window's line and serve its edges, after everything else.
pub(crate) fn show(ctx: &egui::Context, theme: &Theme) {
    if theme.window().border {
        let layer = egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("sqyre-window-border"),
        );
        let painter = ctx.layer_painter(layer);
        let pen = Pen::new(&painter);
        let line = pen.stroke(Line::Hairline.into(), to_egui_color(theme.palette().accent));
        let inside = egui::StrokeKind::Inside;
        pen.rect_stroke(ctx.content_rect(), Points::measured(0.0), line, inside);
    }
    if let Some(edge) = edge_under_pointer(ctx, theme) {
        ctx.set_cursor_icon(cursor_for(edge));
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(edge));
        }
    }
}

/// Let the bar `ui` fills move the window, and a double click maximize it.
/// Called before the bar's own controls, which keep their clicks.
pub(crate) fn drag_bar(ui: &egui::Ui, theme: &Theme) {
    if theme.window().decorations {
        return;
    }
    let sense = egui::Sense::click_and_drag();
    let bar = ui.interact(ui.max_rect(), ui.make_persistent_id("window-drag"), sense);
    if bar.double_clicked() {
        let to = !maximized(ui.ctx());
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(to));
    } else if bar.drag_started_by(egui::PointerButton::Primary)
        && edge_under_pointer(ui.ctx(), theme).is_none()
    {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

/// Minimize, maximize and close, at the right end of the row `ui` lays out.
pub(crate) fn window_buttons(ui: &mut egui::Ui, theme: &Theme) {
    if theme.window().decorations {
        return;
    }
    let to = !maximized(ui.ctx());
    let (sized, name) = if to {
        (glyph::ARROWS_OUT_SIMPLE, "Maximize")
    } else {
        (glyph::ARROWS_IN_SIMPLE, "Restore")
    };
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        for (icon, name, command) in [
            (glyph::X, "Close window", ViewportCommand::Close),
            (sized, name, ViewportCommand::Maximized(to)),
            (glyph::MINUS, "Minimize", ViewportCommand::Minimized(true)),
        ] {
            if crate::widgets::icon_button(ui, &ButtonIcon::Glyph(icon), name) {
                ui.ctx().send_viewport_cmd(command);
            }
        }
    });
}

/// A halo of `color` around `rect`, to go under an opaque button. Filled
/// shapes, since rings of strokes leave a seam between them.
pub(crate) fn halo(rect: egui::Rect, color: egui::Color32, strong: bool) -> egui::Shape {
    const RINGS: u8 = 5;
    let step = Points::from(Line::Focus).get();
    let peak = if strong { 0.14 } else { 0.08 };
    let rings = (1..=RINGS).rev().map(|ring| {
        let out = f32::from(ring) * step;
        let radius = Points::from(Radius::Sm).get() + out;
        let fill = color.gamma_multiply(peak / f32::from(ring));
        egui::Shape::rect_filled(rect.expand(out), radius, fill)
    });
    egui::Shape::Vec(rings.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2, Rect};

    #[test]
    fn a_window_edge_resizes_that_way_and_a_corner_both() {
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 100.0));
        let at = |x, y| resize_direction_at(window, pos2(x, y), 6.0);
        assert_eq!(at(2.0, 2.0), Some(ResizeDirection::NorthWest));
        assert_eq!(at(198.0, 2.0), Some(ResizeDirection::NorthEast));
        assert_eq!(at(2.0, 98.0), Some(ResizeDirection::SouthWest));
        assert_eq!(at(198.0, 98.0), Some(ResizeDirection::SouthEast));
        assert_eq!(at(2.0, 50.0), Some(ResizeDirection::West));
        assert_eq!(at(198.0, 50.0), Some(ResizeDirection::East));
        assert_eq!(at(100.0, 2.0), Some(ResizeDirection::North));
        assert_eq!(at(100.0, 98.0), Some(ResizeDirection::South));
        assert_eq!(at(100.0, 50.0), None);
        assert_eq!(at(300.0, 50.0), None);
    }
}
