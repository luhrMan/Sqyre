//! The bubble that says how many things a tab, a list row, a group or a
//! section holds (`layout.md`): one look wherever such a count shows.

use super::drawn::{Pen, Points};
use crate::shell::to_egui_color;
use sqyre_theme::{Line, Space, TextRole, Theme};

/// A count laid out in its bubble, ready to be placed.
pub(crate) struct CountBubble {
    count: usize,
    text: std::sync::Arc<egui::Galley>,
    size: egui::Vec2,
    color: egui::Color32,
    edge: egui::Color32,
    fill: egui::Color32,
}

impl CountBubble {
    pub(crate) fn new(ui: &egui::Ui, theme: &Theme, count: usize) -> Self {
        let palette = theme.palette();
        let font = egui::FontId::proportional(theme.text_size(TextRole::Tiny));
        let color = to_egui_color(palette.text_strong);
        let text = Pen::new(ui.painter()).layout_no_wrap(count.to_string(), font, color);
        let (width, height) = (text.size().x, text.size().y);
        let size = egui::vec2((width + theme.space(Space::Xs)).max(height), height);
        Self {
            count,
            text,
            size,
            color,
            edge: to_egui_color(palette.accent_line),
            fill: to_egui_color(palette.surface),
        }
    }

    pub(crate) fn size(&self) -> egui::Vec2 {
        self.size
    }

    /// The accessible name of what is called `label` and holds this many.
    pub(crate) fn name(&self, label: &str) -> String {
        format!("{label} ({})", self.count)
    }

    /// Paint it with its top left corner at `corner`. It has no accessible
    /// name: what it stands on says the count.
    pub(crate) fn paint(self, ui: &egui::Ui, corner: egui::Pos2) {
        let pen = Pen::new(ui.painter());
        let rect = egui::Rect::from_min_size(corner, self.size);
        let edge = pen.stroke(Points::from(Line::Hairline), self.edge);
        let radius = Points::measured(self.size.y / 2.0);
        pen.rect(rect, radius, self.fill, edge, egui::StrokeKind::Inside);
        let at = rect.center() - self.text.size() / 2.0;
        pen.galley(at, self.text, self.color);
    }

    /// Paint it next in `ui`'s row.
    pub(crate) fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(self.size, egui::Sense::hover());
        self.paint(ui, rect.min);
        response
    }
}
