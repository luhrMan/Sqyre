//! Footers: content painted below a body that fills the height left over.
//!
//! The body is sized before the footer paints, so a [`Footer`] remembers the
//! height it painted last frame and the body reserves that. A footer that
//! wraps to more rows, or grows a status line, resizes the body on the next
//! frame instead of being pushed out of the window.

use egui;

/// Content below a body: a button row, a status line, an edit form.
#[must_use = "reserve its height, then call `show` below the body"]
pub(crate) struct Footer {
    id: egui::Id,
    ruled: bool,
}

impl Footer {
    /// `id` keys the measured height; keep it stable per surface.
    pub(crate) fn new(id: egui::Id) -> Self {
        Self { id, ruled: false }
    }

    /// Draw a section rule between the body and the footer.
    pub(crate) fn ruled(mut self) -> Self {
        self.ruled = true;
        self
    }

    /// Height to leave below the body: what [`Self::show`] painted last
    /// frame, or one button row (and the rule's gap) before it has painted.
    pub(crate) fn reserve(&self, ui: &egui::Ui) -> f32 {
        ui.ctx()
            .data(|d| d.get_temp::<f32>(self.id))
            .unwrap_or_else(|| {
                let row = super::metrics::button_row_reserve(ui);
                if self.ruled {
                    row + ui.spacing().item_spacing.y
                } else {
                    row
                }
            })
    }

    /// Height the body may take from what is left in `ui`.
    pub(crate) fn body_height(&self, ui: &egui::Ui) -> f32 {
        (ui.available_height() - self.reserve(ui)).max(0.0)
    }

    /// Paint the footer (its rule first when [`Self::ruled`]) and remember
    /// its height for the next frame's [`Self::reserve`]. A changed height
    /// repaints so the body resizes at once.
    pub(crate) fn show<R>(
        self,
        ui: &mut egui::Ui,
        add_contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> R {
        let top = ui.cursor().min.y;
        if self.ruled {
            super::section_separator(ui);
        }
        let inner = add_contents(ui);
        let h = (ui.cursor().min.y - top).max(0.0);
        let prev = ui.ctx().data(|d| d.get_temp::<f32>(self.id));
        if prev.is_none_or(|p| (p - h).abs() > 0.5) {
            ui.ctx().data_mut(|d| d.insert_temp(self.id, h));
            ui.ctx().request_repaint();
        }
        inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::test_util::{input, paint, screen};

    fn id() -> egui::Id {
        egui::Id::new("footer_test")
    }

    /// Paint a body that fills what the footer leaves, then `rows` footer
    /// rows; returns (body height, footer reserve) of the last frame.
    fn layout(ctx: &egui::Context, rows: usize, ruled: bool) -> (f32, f32) {
        let mut out = (0.0, 0.0);
        paint(ctx, input(screen(300.0, 400.0)), |ui| {
            let footer = if ruled {
                Footer::new(id()).ruled()
            } else {
                Footer::new(id())
            };
            let body = footer.body_height(ui);
            out = (body, footer.reserve(ui));
            ui.allocate_exact_size(egui::vec2(10.0, body), egui::Sense::hover());
            footer.show(ui, |ui| {
                for _ in 0..rows {
                    ui.add(crate::widgets::Button::text("Copy"));
                }
            });
        });
        out
    }

    #[test]
    fn before_painting_reserves_one_button_row() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut reserve = 0.0;
        let mut row = 0.0;
        paint(&ctx, input(screen(300.0, 400.0)), |ui| {
            reserve = Footer::new(id()).reserve(ui);
            row = crate::layout::metrics::button_row_reserve(ui);
        });
        assert_eq!(reserve, row);
    }

    #[test]
    fn a_taller_footer_shrinks_the_body_next_frame() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        layout(&ctx, 1, true);
        let (one_row_body, _) = layout(&ctx, 1, true);
        layout(&ctx, 3, true);
        let (three_row_body, reserve) = layout(&ctx, 3, true);
        assert!(
            three_row_body < one_row_body,
            "body {three_row_body} should shrink below {one_row_body}"
        );
        assert!(three_row_body + reserve <= 400.0 + 0.5);
    }

    #[test]
    fn a_ruled_footer_draws_one_rule() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let count = |ruled: bool| {
            let shapes = paint(&ctx, input(screen(300.0, 400.0)), |ui| {
                ui.label("body");
                let footer = if ruled {
                    Footer::new(id()).ruled()
                } else {
                    Footer::new(id())
                };
                footer.show(ui, |ui| ui.label("footer"));
            });
            shapes
                .iter()
                .filter(|s| matches!(s.shape, egui::Shape::LineSegment { .. }))
                .count()
        };
        assert_eq!(count(true), 1);
        assert_eq!(count(false), 0);
    }
}
