//! Section and group headings (`layout.md`): a section titles in
//! the bold heading size with a line after it, a group in bold body
//! size; no other size titles either.

use sqyre_theme::{Space, Theme};

/// A section's title row, two gaps below what is above it: the title, its
/// weak `(n)` count when given, its `help` as a tooltip on the title, a line
/// across the room left, and its actions at the right end of the row.
pub(crate) fn section_heading(
    ui: &mut egui::Ui,
    theme: &Theme,
    title: &str,
    count: Option<usize>,
    help: &str,
    actions: impl FnOnce(&mut egui::Ui),
) {
    if ui.cursor().top() > ui.max_rect().top() {
        ui.add_space(theme.space(Space::Lg) * 2.0);
    }
    crate::layout::centred_row(ui, |ui| {
        let title = egui::RichText::new(title)
            .text_style(egui::TextStyle::Heading)
            .color(crate::shell::to_egui_color(theme.palette().section_title()))
            .strong();
        let title = ui.add(egui::Label::new(title).wrap());
        if let Some(count) = count {
            let weak = crate::shell::to_egui_color(theme.palette().text_muted);
            ui.label(egui::RichText::new(format!("({count})")).color(weak));
        }
        if !help.is_empty() {
            crate::surface::tip(ui, &title, help);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            actions(ui);
            line_across(ui);
        });
    });
}

/// A line over the room `ui` has left in a row filled from the right: to
/// the panel's or popup's edge when nothing stands there.
fn line_across(ui: &egui::Ui) {
    let room = ui.available_rect_before_wrap();
    let gap = ui.spacing().item_spacing.x;
    let end = if room.right() < ui.max_rect().right() {
        room.right()
    } else {
        crate::layout::container_width(ui).max
    };
    let start = room.left() + gap;
    if end - start > gap {
        let y = ui.max_rect().center().y;
        let ends = [egui::pos2(start, y), egui::pos2(end, y)];
        let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        super::drawn::Pen::new(ui.painter()).segment(ends, stroke);
    }
}

/// A group's title inside a section: bold body size, nothing else.
/// Returns the title's response (a help tooltip anchors to it).
pub(crate) fn group_heading(ui: &mut egui::Ui, _theme: &Theme, title: &str) -> egui::Response {
    ui.label(
        egui::RichText::new(title)
            .text_style(egui::TextStyle::Body)
            .strong(),
    )
}
