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

    /// Paint it over the top right corner of `button`. It has no accessible
    /// name: what it stands on says the count.
    pub(crate) fn over_button(self, ui: &egui::Ui, button: egui::Rect) {
        // Inside a panel with no room beside the button.
        let right = (button.right() + Self::overhang(ui)).min(crate::layout::corner_limit(ui));
        let corner = egui::pos2(right - self.size.x, button.top());
        self.paint(ui, corner);
    }

    /// How far it passes the button's edge: half the gap to what follows.
    fn overhang(ui: &egui::Ui) -> f32 {
        ui.spacing().item_spacing.y / 2.0
    }

    /// The room a button's text leaves at its right end, its padding aside,
    /// so that the bubble on the corner covers none of it.
    pub(crate) fn room_beside_text(&self, ui: &egui::Ui) -> f32 {
        let spacing = ui.spacing();
        let covered = self.size.x - Self::overhang(ui) - spacing.button_padding.x;
        if covered > 0.0 {
            covered.max(spacing.item_spacing.x)
        } else {
            0.0
        }
    }

    fn paint(self, ui: &egui::Ui, corner: egui::Pos2) {
        let pen = Pen::new(ui.painter());
        let rect = egui::Rect::from_min_size(corner, self.size);
        let edge = pen.stroke(Points::from(Line::Hairline), self.edge);
        let radius = Points::measured(self.size.y / 2.0);
        pen.rect(rect, radius, self.fill, edge, egui::StrokeKind::Inside);
        let at = rect.center() - self.text.size() / 2.0;
        pen.galley(at, self.text, self.color);
    }

    /// Paint it at the top right corner of `name`, the text just shown in
    /// `ui`'s row, covering none of it.
    pub(crate) fn on_name(self, ui: &mut egui::Ui, name: &egui::Response) -> egui::Response {
        let rect = egui::Rect::from_min_size(name.rect.right_top(), self.size);
        let response = ui.allocate_rect(rect, egui::Sense::hover());
        self.paint(ui, rect.min);
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bubble_stands_at_the_top_right_corner_of_a_name() {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            crate::layout::centred_row(ui, |ui| {
                let name = ui.label("Else");
                let bubble = CountBubble::new(ui, &Theme::default(), 12);
                let shown = bubble.on_name(ui, &name).rect;
                assert_eq!(shown.left_top(), name.rect.right_top());
                let next = ui.label("next").rect;
                assert!(next.left() >= shown.right(), "what follows is clear of it");
            });
        })
        .drop_without_applying_deltas();
    }
}
