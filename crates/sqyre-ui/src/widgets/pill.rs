//! **The** pill: a rounded fill with Small contrast text and an optional
//! leading icon. Summary pills, tag chips, `+N` overflow markers and filter
//! groups all paint through here so radius, padding and text match everywhere.
//!
//! The one exception is [`Pill::nested`], a smaller chip that sits *inside* an
//! outer pill (variable references in a value pill) so the outer pill keeps the
//! standard height.

use crate::text::elide::{single_line_galley, text_hover_if};
use crate::text::paint_galley_centered;
use crate::theme::contrast_fg;
use egui::{Color32, CornerRadius, Margin, Sense, TextureHandle, Vec2};

/// Corner radius of every pill.
pub(crate) const PILL_RADIUS: f32 = crate::theme::RADIUS_MD as f32;
/// Inset between a pill's edge and its content, per side.
pub(crate) const PILL_PAD: Vec2 = Vec2::new(4.0, 2.0);
/// Gap between a pill's leading icon and its text.
pub(crate) const PILL_ICON_GAP: f32 = 4.0;

/// Nested chip radius: concentric with the outer pill's corner.
pub(crate) const NESTED_RADIUS: f32 = PILL_RADIUS - 1.0;
/// Nested chip inset, per side. Smaller than [`PILL_PAD`] so an outer pill
/// holding a nested chip is as tall as one holding plain text plus this pad.
pub(crate) const NESTED_PAD: Vec2 = Vec2::new(3.0, 1.0);

/// Side of a pill's leading icon for Small text of height `text_h`.
pub(crate) fn pill_icon_side(text_h: f32) -> f32 {
    text_h.clamp(12.0, crate::widgets::image_view::PROCESS_ICON_SIDE)
}

/// Paint `tex` fitted into a `side` square centered on `center`.
pub(crate) fn paint_pill_icon(
    ui: &egui::Ui,
    tex: &TextureHandle,
    center: egui::Pos2,
    side: f32,
) -> egui::Rect {
    let [tw, th] = tex.size();
    let size = crate::widgets::image_view::fit_icon_thumb(tw as f32, th as f32, side, side);
    let rect = egui::Rect::from_center_size(center, size);
    ui.painter().image(
        tex.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    rect
}

/// Frame with pill chrome, for pills whose content is laid out by the caller
/// (wrapping text, thumbnails).
pub(crate) fn pill_frame(fill: Color32) -> egui::Frame {
    egui::Frame::NONE
        .fill(fill)
        .corner_radius(CornerRadius::same(PILL_RADIUS as u8))
        .inner_margin(Margin::symmetric(PILL_PAD.x as i8, PILL_PAD.y as i8))
}

/// Outer size of a pill around a laid-out text of `text` size.
pub(crate) fn pill_size(text: Vec2) -> Vec2 {
    outer_size(text, false, PILL_PAD)
}

/// Paint pill chrome at `rect` (from [`pill_size`]) with `galley` inside, for
/// labels placed with a painter over a canvas rather than laid out in a `Ui`.
pub(crate) fn paint_pill_galley(
    painter: &egui::Painter,
    rect: egui::Rect,
    fill: Color32,
    galley: std::sync::Arc<egui::Galley>,
    fg: Color32,
) {
    painter.rect_filled(rect, PILL_RADIUS, fill);
    painter.galley(rect.min + PILL_PAD, galley, fg);
}

/// Width of a standard pill showing `text` (plus a leading icon when `has_icon`).
pub(crate) fn pill_width(ui: &egui::Ui, text: &str, has_icon: bool) -> f32 {
    let text_size = small_galley(ui, text, Color32::WHITE).size();
    outer_size(text_size, has_icon, PILL_PAD).x
}

/// Height of a standard text pill at the current Small font.
pub(crate) fn pill_height(ui: &egui::Ui) -> f32 {
    let text_size = small_galley(ui, "Ag", Color32::WHITE).size();
    outer_size(text_size, false, PILL_PAD).y
}

fn small_galley(ui: &egui::Ui, text: &str, color: Color32) -> std::sync::Arc<egui::Galley> {
    let font = egui::TextStyle::Small.resolve(ui.style());
    ui.painter().layout_no_wrap(text.to_owned(), font, color)
}

fn outer_size(text: Vec2, has_icon: bool, pad: Vec2) -> Vec2 {
    let (icon_w, icon_h) = if has_icon {
        let side = pill_icon_side(text.y);
        (side + PILL_ICON_GAP, side)
    } else {
        (0.0, 0.0)
    };
    Vec2::new(text.x + icon_w, text.y.max(icon_h)) + pad * 2.0
}

/// A one-line text pill. Build with [`Pill::new`], paint with [`Pill::show`].
#[must_use]
pub(crate) struct Pill<'a> {
    text: &'a str,
    fill: Color32,
    icon: Option<&'a TextureHandle>,
    max_width: Option<f32>,
    hover_elided: bool,
    nested: bool,
}

impl<'a> Pill<'a> {
    pub(crate) fn new(text: &'a str, fill: Color32) -> Self {
        Self {
            text,
            fill,
            icon: None,
            max_width: None,
            hover_elided: false,
            nested: false,
        }
    }

    /// Smaller chip painted inside an outer pill (see module docs).
    pub(crate) fn nested(mut self) -> Self {
        self.nested = true;
        self
    }

    /// Leading icon before the text.
    pub(crate) fn icon(mut self, icon: Option<&'a TextureHandle>) -> Self {
        self.icon = icon;
        self
    }

    /// Elide the text so the whole pill fits in `width`.
    pub(crate) fn max_width(mut self, width: f32) -> Self {
        self.max_width = Some(width);
        self
    }

    /// Show the full text on hover when it was elided.
    pub(crate) fn hover_when_elided(mut self, hover: bool) -> Self {
        self.hover_elided = hover;
        self
    }

    /// Allocate through the parent layout (unlike `Frame::show`, which
    /// top-aligns and ignores `Align::Center`) and paint.
    pub(crate) fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let (pad, radius) = if self.nested {
            (NESTED_PAD, NESTED_RADIUS)
        } else {
            (PILL_PAD, PILL_RADIUS)
        };
        let fg = contrast_fg(self.fill);
        let full = small_galley(ui, self.text, fg);
        let chrome = outer_size(full.size(), self.icon.is_some(), pad).x - full.size().x;
        let galley = match self.max_width {
            Some(w) if full.size().x + chrome > w => {
                let font = egui::TextStyle::Small.resolve(ui.style());
                single_line_galley(ui, self.text, font, fg, (w - chrome).max(0.0))
            }
            _ => full,
        };
        let elided = galley.elided;
        let size = outer_size(galley.size(), self.icon.is_some(), pad);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        if ui.is_rect_visible(rect) {
            ui.painter().rect_filled(rect, radius, self.fill);
            let text_rect = match self.icon {
                Some(tex) => {
                    let side = pill_icon_side(galley.size().y);
                    let icon_center = egui::pos2(rect.left() + pad.x + side * 0.5, rect.center().y);
                    paint_pill_icon(ui, tex, icon_center, side);
                    let left = rect.left() + pad.x + side + PILL_ICON_GAP;
                    egui::Rect::from_min_size(
                        egui::pos2(left, rect.center().y - galley.size().y * 0.5),
                        galley.size(),
                    )
                }
                None => rect,
            };
            paint_galley_centered(ui, text_rect, galley, fg);
        }
        text_hover_if(response, self.text, self.hover_elided && elided)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shapes_of(add: impl FnMut(&mut egui::Ui)) -> Vec<egui::epaint::RectShape> {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let out = ctx.run_ui(egui::RawInput::default(), add);
        let rects = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Rect(r) => Some(r.clone()),
                _ => None,
            })
            .collect();
        out.drop_without_applying_deltas();
        rects
    }

    #[test]
    fn every_pill_uses_the_shared_radius_and_padding() {
        let mut width = 0.0;
        let mut painted = egui::Rect::NOTHING;
        let rects = shapes_of(|ui| {
            width = pill_width(ui, "Click", false);
            painted = Pill::new("Click", Color32::RED).show(ui).rect;
        });
        assert_eq!(painted.width(), width);
        let fill = rects
            .iter()
            .find(|r| r.fill == Color32::RED)
            .expect("pill fill");
        assert_eq!(fill.corner_radius, CornerRadius::same(PILL_RADIUS as u8));
    }

    #[test]
    fn frame_pill_matches_text_pill_chrome() {
        let frame = pill_frame(Color32::RED);
        assert_eq!(frame.corner_radius, CornerRadius::same(PILL_RADIUS as u8));
        assert_eq!(
            frame.inner_margin,
            Margin::symmetric(PILL_PAD.x as i8, PILL_PAD.y as i8)
        );
    }

    #[test]
    fn long_text_elides_to_max_width_and_hovers_full_text() {
        let mut resp = None;
        shapes_of(|ui| {
            resp = Some(
                Pill::new("A very long summary that cannot fit", Color32::RED)
                    .max_width(60.0)
                    .hover_when_elided(true)
                    .show(ui),
            );
        });
        let resp = resp.expect("pill");
        assert!(resp.rect.width() <= 60.0 + 0.5, "{}", resp.rect.width());
    }

    #[test]
    fn nested_chip_is_shorter_than_a_pill() {
        let (mut outer, mut nested) = (0.0, 0.0);
        shapes_of(|ui| {
            outer = Pill::new("x", Color32::RED).show(ui).rect.height();
            nested = Pill::new("x", Color32::RED).nested().show(ui).rect.height();
        });
        assert!(nested < outer);
        assert_eq!(outer - nested, (PILL_PAD.y - NESTED_PAD.y) * 2.0);
    }
}
