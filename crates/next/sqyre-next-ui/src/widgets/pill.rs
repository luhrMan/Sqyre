//! The one pill: a rounded fill with Small contrast text, so
//! summary pills, tag chips and markers share one radius, padding
//! and text colour everywhere (layout.md: pills are one look).
//! Today's `widgets/pill.rs` chrome, rebuilt on theme steps: the
//! radius is `Radius::Md`, the insets are `Space::Sm` × `Space::Xs`
//! (today's 4×2 pad), and the text colour is the theme's
//! `readable_on` answer for the fill.

use sqyre_next_theme::{Color, Radius, Space};

use super::drawn::{Measured, Pen, Points};
use crate::shell::to_egui_color;

/// Inset between a pill's edge and its text, per side: today's
/// 4×2 pad as theme steps.
const PAD_X: Points = Points::measured(Space::Sm.points());
const PAD_Y: Points = Points::measured(Space::Xs.points());

/// Outer size of a pill around laid-out `text` (today's `pill_size`).
pub(crate) fn pill_size(text: Measured) -> egui::Vec2 {
    egui::vec2(
        text.width().get() + PAD_X.get() * 2.0,
        text.height().get() + PAD_Y.get() * 2.0,
    )
}

/// Paint pill chrome at `rect` with `galley` inside, for labels
/// placed with a painter over a canvas rather than laid out in a `Ui`.
pub(crate) fn paint_pill_galley(
    pen: &Pen<'_>,
    rect: egui::Rect,
    fill: egui::Color32,
    galley: std::sync::Arc<egui::Galley>,
    fg: egui::Color32,
) {
    pen.rect_filled(rect, Points::from(Radius::Md), fill);
    pen.galley(
        egui::pos2(rect.min.x + PAD_X.get(), rect.min.y + PAD_Y.get()),
        galley,
        fg,
    );
}

/// A one-line text pill in `fill`.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "exercised by the Pill fixture until its page consumers (tag editors, row summaries) land"
    )
)]
#[must_use = "a pill that is not shown does nothing"]
pub(crate) struct Pill<'a> {
    text: &'a str,
    fill: Color,
}

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "exercised by the Pill fixture until its page consumers (tag editors, row summaries) land"
    )
)]
impl<'a> Pill<'a> {
    pub(crate) fn new(text: &'a str, fill: Color) -> Self {
        Self { text, fill }
    }

    /// Allocate the pill's measured size, paint its fill and text,
    /// and return the response (hover sense; the text is its
    /// accessible name).
    pub(crate) fn show(&self, ui: &mut egui::Ui) -> egui::Response {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let fill = to_egui_color(self.fill);
        let fg = to_egui_color(self.fill.readable_on());
        let text = Measured::text(ui, self.text, font.clone(), fg);
        let size = egui::vec2(
            text.width().get() + PAD_X.get() * 2.0,
            text.height().get() + PAD_Y.get() * 2.0,
        );
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
        let pen = Pen::new(ui.painter());
        pen.rect_filled(rect, Points::from(Radius::Md), fill);
        let galley = pen.layout_no_wrap(self.text.to_owned(), font, fg);
        pen.galley(
            egui::pos2(rect.min.x + PAD_X.get(), rect.min.y + PAD_Y.get()),
            galley,
            fg,
        );
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, self.text));
        response
    }
}
