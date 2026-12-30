//! Names in a column (`layout.md`): what follows a group's names stands
//! at one x, set by the widest name. The one place form
//! fields, a tree row's tooltip and the palette line up.

use sqyre_theme::Size;

use super::drawn::{Measured, Pen};

/// What stands between a name and its value in a tooltip.
const DELIMITER: &str = ":";

/// The most lines a name takes in a panel too narrow for it.
const MOST_LINES: usize = 2;

/// The width of the widest of `texts` in `style`.
pub(crate) fn widest<'a>(
    ui: &egui::Ui,
    style: egui::TextStyle,
    texts: impl IntoIterator<Item = &'a str>,
) -> f32 {
    let font = style.resolve(ui.style());
    let color = ui.visuals().text_color();
    let widths = texts.into_iter().map(|text| {
        let text = Measured::text(ui, text, font.clone(), color);
        text.width().get()
    });
    widths.fold(0.0, f32::max)
}

/// A name laid out for a cell of one width.
pub(crate) struct NameCell {
    name: std::sync::Arc<egui::Galley>,
    delimiter: Option<std::sync::Arc<egui::Galley>>,
    width: f32,
}

impl NameCell {
    /// `name` in a cell `width` wide, on a second line where it is too
    /// long for one.
    pub(crate) fn new(ui: &egui::Ui, name: &str, width: f32) -> Self {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let color = ui.visuals().text_color();
        // A name exactly as wide as its room stays on one line.
        let room = width + sqyre_theme::Line::Hairline.width();
        let mut job = egui::text::LayoutJob::simple(name.to_owned(), font, color, room);
        job.wrap.max_rows = MOST_LINES;
        let name = ui.painter().layout_job(job);
        Self {
            name,
            delimiter: None,
            width,
        }
    }

    /// [`Self::new`] with a delimiter after the cell, a gap clear of what
    /// stands on either side.
    pub(crate) fn delimited(ui: &egui::Ui, name: &str, width: f32) -> Self {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let color = ui.visuals().text_color();
        let delimiter = Pen::new(ui.painter()).layout_no_wrap(DELIMITER.into(), font, color);
        let gaps = ui.spacing().item_spacing.x * 2.0;
        Self {
            width: width + delimiter.size().x + gaps,
            delimiter: Some(delimiter),
            ..Self::new(ui, name, width)
        }
    }

    pub(crate) fn height(&self) -> f32 {
        self.name.size().y
    }

    /// Paint the name at the cell's left and any delimiter near its right
    /// end. It has no widget node: what stands beside it is named.
    pub(crate) fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let size = egui::vec2(self.width, self.height());
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
        let color = ui.visuals().text_color();
        let pen = Pen::new(ui.painter());
        pen.galley(rect.min, self.name, color);
        if let Some(delimiter) = self.delimiter {
            let size = delimiter.size();
            let gap = ui.spacing().item_spacing.x;
            let at = rect.right_center() - egui::vec2(size.x + gap, size.y / 2.0);
            pen.galley(at, delimiter, color);
        }
        response
    }
}

/// A row led by a name: `lead`, `lead_height` tall, then `value`, whose
/// first line is `line` tall and shares the lead's centre. What more
/// `value` shows stands under that line, not under the name.
pub(crate) fn led_row<R>(
    ui: &mut egui::Ui,
    lead_height: f32,
    line: f32,
    lead: impl FnOnce(&mut egui::Ui),
    value: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let height = lead_height.max(line);
    let size = egui::vec2(ui.available_width(), height);
    let row = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(size, row, |ui| {
        lead(ui);
        ui.vertical(|ui| {
            if height > line {
                let gap = std::mem::take(&mut ui.spacing_mut().item_spacing.y);
                ui.add_space((height - line) / 2.0);
                ui.spacing_mut().item_spacing.y = gap;
            }
            value(ui)
        })
        .inner
    })
    .inner
}

/// `name`, then `rest` starting `column` after the name's left edge; right
/// after the name where that is longer. One text, so a row of it is read,
/// highlighted and cut short as one.
pub(crate) fn aligned_text(
    ui: &egui::Ui,
    name: &str,
    rest: &str,
    column: f32,
) -> egui::text::LayoutJob {
    let style = egui::TextStyle::Button;
    let after = (column - widest(ui, style.clone(), [name])).max(0.0);
    let font = style.resolve(ui.style());
    let format = egui::TextFormat::simple(font, egui::Color32::PLACEHOLDER);
    let mut job = egui::text::LayoutJob::default();
    job.append(name, 0.0, format.clone());
    job.append(rest, after, format);
    job
}

/// How far right a group's names may push what follows them in a space
/// `width` wide: a longer one pushes only its own.
pub(crate) fn most_width(width: f32) -> f32 {
    (width / 2.0).max(Size::EditorMin.points())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What follows names of different lengths starts at one x, and the
    /// name too long for the column pushes only its own (`shell.md`).
    #[test]
    fn what_follows_a_name_starts_at_the_column() {
        let ctx = egui::Context::default();
        let mut starts = Vec::new();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let column = widest(ui, egui::TextStyle::Button, ["Farm", "Fishing"]);
            starts = ["Farm", "Fishing", "A name longer than the column"]
                .map(|name| {
                    let job = aligned_text(ui, name, " — Macro", column);
                    assert_eq!(job.text, format!("{name} — Macro"), "it reads as one");
                    let galley = ui.painter().layout_job(job);
                    let after = egui::text::CCursor::new(name.chars().count() + 1);
                    galley.pos_from_cursor(after).left()
                })
                .to_vec();
        })
        .textures_delta
        .clear();
        assert!((starts[0] - starts[1]).abs() < 1.5, "{starts:?}");
        assert!(starts[2] > starts[1] + 1.5, "{starts:?}");
    }

    /// The values after a tooltip's names start at one x (`fields.md`).
    #[test]
    fn values_led_by_names_start_at_one_x() {
        let ctx = egui::Context::default();
        let mut starts = Vec::new();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let names = ["Blur", "Search area"];
            let width = widest(ui, egui::TextStyle::Body, names);
            starts = names
                .map(|name| {
                    let cell = NameCell::delimited(ui, name, width);
                    let height = cell.height();
                    let line = ui.text_style_height(&egui::TextStyle::Body);
                    assert!(height < line * 1.5, "{name} fits on one line");
                    let show = |ui: &mut egui::Ui| {
                        cell.show(ui);
                    };
                    led_row(ui, height, line, show, |ui| ui.label("value").rect.left())
                })
                .to_vec();
        })
        .textures_delta
        .clear();
        assert_eq!(starts[0], starts[1]);
    }
}
