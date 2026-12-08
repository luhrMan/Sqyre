//! Section headers: the one way a panel, page, or tip titles a block of content.
//!
//! Two levels, both bold: [`Section::new`] at body size titles a section of a
//! panel or page; [`Section::sub`] at small size titles a group inside one.
//! A section header draws a separator above itself when something precedes it
//! in the same `Ui`, so separators follow from the layout and call sites never
//! place one next to a header.

use egui;

/// The `(n)` count string [`count_suffix`] paints — also for width pre-measure.
pub(crate) fn count_text(count: usize) -> String {
    format!("({count})")
}

/// Weak `(count)` label.
pub(crate) fn count_suffix(ui: &mut egui::Ui, count: usize) {
    ui.weak(count_text(count));
}

/// Header level: what a header titles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    /// A section of a panel or page: body-size bold, separator above when preceded.
    Section,
    /// A group inside a section: small bold, no separator.
    Sub,
}

/// Header row for a block of content: bold title, optional hover help, an
/// optional weak `(count)` after the title, and optional actions on the right.
///
/// Actions stay on the title row while they fit and drop to a right-aligned
/// row of their own when the pane is too narrow.
#[must_use = "call `header` or `header_with` to paint it"]
pub(crate) struct Section<'a> {
    title: &'a str,
    level: Level,
    count: Option<usize>,
    tip: &'a str,
}

impl<'a> Section<'a> {
    /// Title of a section of a panel or page.
    pub(crate) fn new(title: &'a str) -> Self {
        Self {
            title,
            level: Level::Section,
            count: None,
            tip: "",
        }
    }

    /// Title of a group inside a section.
    pub(crate) fn sub(title: &'a str) -> Self {
        Self {
            level: Level::Sub,
            ..Self::new(title)
        }
    }

    /// Show a weak `(count)` after the title.
    pub(crate) fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// Hover help on the title; empty means none.
    pub(crate) fn tip(mut self, help: &'a str) -> Self {
        self.tip = help;
        self
    }

    /// Paint the header without actions; returns the title response.
    pub(crate) fn header(self, ui: &mut egui::Ui) -> egui::Response {
        self.paint(ui, None::<fn(&mut egui::Ui)>)
    }

    /// Paint the header with `actions` laid out right to left at its right edge
    /// (the first widget added is rightmost); returns the title response.
    pub(crate) fn header_with(
        self,
        ui: &mut egui::Ui,
        actions: impl FnOnce(&mut egui::Ui),
    ) -> egui::Response {
        self.paint(ui, Some(actions))
    }

    fn rich_title(&self) -> egui::RichText {
        match self.level {
            Level::Section => egui::RichText::new(self.title).strong(),
            Level::Sub => crate::text::caption_heading(self.title),
        }
    }

    fn title_style(&self) -> egui::TextStyle {
        match self.level {
            Level::Section => egui::TextStyle::Body,
            Level::Sub => egui::TextStyle::Small,
        }
    }

    fn paint(
        self,
        ui: &mut egui::Ui,
        actions: Option<impl FnOnce(&mut egui::Ui)>,
    ) -> egui::Response {
        if self.level == Level::Section && preceded(ui) {
            super::section_separator(ui);
        }
        let Some(actions) = actions else {
            return ui.horizontal(|ui| self.title_and_count(ui)).inner;
        };

        // Actions width is remembered from last frame: the title row must know
        // whether they fit before it paints them.
        let width_id = ui.id().with(("section_actions_w", self.title));
        let actions_w: f32 = ui.ctx().data(|d| d.get_temp(width_id)).unwrap_or(0.0);
        let gap = ui.spacing().item_spacing.x;
        let mut need =
            crate::text::text_width(ui, self.title, self.title_style()) + gap + actions_w;
        if let Some(n) = self.count {
            need += crate::text::text_width(ui, &count_text(n), egui::TextStyle::Body) + gap;
        }
        let fits = need <= super::visible_width(ui);

        let mut measured = 0.0;
        let measure = |row: &mut egui::Ui| {
            actions(row);
            measured = row.min_rect().width();
        };
        let title = if fits {
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                super::clamp_row_right_to_clip(ui);
                ui.horizontal(|ui| {
                    let title = self.title_and_count(ui);
                    crate::widgets::right_button_row(ui, measure);
                    title
                })
                .inner
            })
            .inner
        } else {
            let title = ui.horizontal(|ui| self.title_and_count(ui)).inner;
            crate::widgets::right_button_row(ui, measure);
            title
        };
        if (measured - actions_w).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(width_id, measured));
            ui.ctx().request_repaint();
        }
        title
    }

    fn title_and_count(&self, ui: &mut egui::Ui) -> egui::Response {
        let title = ui.add(egui::Label::new(self.rich_title()).selectable(false));
        let title = crate::help::tip(title, self.tip);
        if let Some(n) = self.count {
            count_suffix(ui, n);
        }
        title
    }
}

fn count_row(
    ui: &mut egui::Ui,
    add_title: impl FnOnce(&mut egui::Ui) -> egui::Response,
    count: usize,
) -> egui::Response {
    // Justified layout fills the parent without raising min_size above it.
    // `allocate_ui(available_width)` would claim that width as min_size and
    // ratchet Windows toward max_size (see `crate::layout::visible_width`).
    ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
        crate::layout::clamp_row_right_to_clip(ui);
        ui.horizontal(|ui| {
            let resp = add_title(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                count_suffix(ui, count);
            });
            resp
        })
        .inner
    })
    .inner
}

/// Title with a weak `(count)` right after it. Returns the title response.
///
/// Sized to its text so content-sized sections (framed tips, cards) do not
/// stretch to full width; panel headers use [`heading_with_count`].
pub(crate) fn title_with_count(
    ui: &mut egui::Ui,
    title: impl Into<egui::WidgetText>,
    count: usize,
) -> egui::Response {
    ui.horizontal(|ui| {
        let resp = ui.add(egui::Label::new(title).selectable(false));
        count_suffix(ui, count);
        resp
    })
    .inner
}

/// Heading on the left, `(count)` right-aligned across the panel.
pub(crate) fn heading_with_count(ui: &mut egui::Ui, title: &str, count: usize) -> egui::Response {
    count_row(
        ui,
        |ui| ui.add(egui::Label::new(egui::RichText::new(title).heading()).selectable(false)),
        count,
    )
}

/// Whether anything was already laid out in `ui` above the cursor.
fn preceded(ui: &egui::Ui) -> bool {
    ui.cursor().min.y > ui.max_rect().min.y + 0.5
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::test_util::{input, paint, screen};

    fn separator_count(shapes: &[egui::epaint::ClippedShape]) -> usize {
        shapes
            .iter()
            .filter(|s| matches!(s.shape, egui::Shape::LineSegment { .. }))
            .count()
    }

    fn painted(add: impl FnMut(&mut egui::Ui)) -> Vec<egui::epaint::ClippedShape> {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut add = add;
        paint(&ctx, input(screen(400.0, 300.0)), &mut add)
    }

    #[test]
    fn first_section_has_no_separator() {
        let shapes = painted(|ui| {
            Section::new("First").header(ui);
            ui.label("body");
        });
        assert_eq!(separator_count(&shapes), 0);
    }

    #[test]
    fn later_sections_get_one_separator_each() {
        let shapes = painted(|ui| {
            Section::new("First").header(ui);
            ui.label("body");
            Section::new("Second").header(ui);
            ui.label("body");
            Section::new("Third").count(2).header(ui);
        });
        assert_eq!(separator_count(&shapes), 2);
    }

    #[test]
    fn subsections_never_draw_separators() {
        let shapes = painted(|ui| {
            Section::new("Section").header(ui);
            ui.label("body");
            Section::sub("Group A").header(ui);
            ui.label("row");
            Section::sub("Group B").header(ui);
        });
        assert_eq!(separator_count(&shapes), 0);
    }

    #[test]
    fn section_title_is_body_bold_and_sub_is_small_bold() {
        let section = Section::new("t").rich_title();
        let sub = Section::sub("t").rich_title();
        assert_eq!(
            format!("{section:?}"),
            format!("{:?}", egui::RichText::new("t").strong())
        );
        assert_eq!(
            format!("{sub:?}"),
            format!("{:?}", crate::text::caption_heading("t"))
        );
    }

    fn actions_rect(width: f32) -> (egui::Rect, egui::Rect) {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut title = egui::Rect::NOTHING;
        let mut action = egui::Rect::NOTHING;
        for _ in 0..3 {
            paint(&ctx, input(screen(width, 300.0)), |ui| {
                title = Section::new("Declared variables")
                    .count(3)
                    .header_with(ui, |ui| {
                        action = ui.add(crate::widgets::Button::text("Add variable")).rect;
                    })
                    .rect;
            });
        }
        (title, action)
    }

    #[test]
    fn actions_share_the_title_row_when_they_fit() {
        let (title, action) = actions_rect(400.0);
        assert!(
            action.center().y < title.bottom(),
            "action {action:?} title {title:?}"
        );
        assert!(action.left() > title.right());
    }

    #[test]
    fn actions_drop_below_the_title_when_narrow() {
        let (title, action) = actions_rect(160.0);
        assert!(
            action.top() >= title.bottom(),
            "action {action:?} title {title:?}"
        );
    }
}
