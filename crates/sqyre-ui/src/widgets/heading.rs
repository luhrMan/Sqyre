//! Section and group headings (`layout.md`): a section titles in
//! the bold heading size with a line after it, a group in bold body
//! size; no other size titles either, but for the small titles of a
//! tooltip's sections.

use sqyre_theme::{Space, Theme};

/// A section's title row, two gaps below what is above it: the title, its
/// count in a bubble on its corner when given, its `help` as a tooltip on the title, a line
/// across the room left, and its actions at the right end of the row.
pub(crate) fn section_heading(
    ui: &mut egui::Ui,
    theme: &Theme,
    title: &str,
    count: Option<usize>,
    help: &str,
    actions: impl FnOnce(&mut egui::Ui),
) {
    let above = theme.space(Space::Lg) * 2.0;
    let color = theme.palette().section_title();
    let look = (egui::TextStyle::Heading, color);
    title_row(ui, above, title, look, |ui, title| {
        if let Some(count) = count {
            let shown = super::count::CountBubble::new(ui, theme, count).on_name(ui, &title);
            super::labeled(&shown, egui::Role::Label, true, &count.to_string());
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

/// The title row of a section of a tooltip: [`section_heading`]'s, small
/// and with one gap above it.
pub(crate) fn tip_section_heading(ui: &mut egui::Ui, theme: &Theme, title: &str) {
    let above = theme.space(Space::Lg);
    let look = (
        egui::TextStyle::Small,
        theme.palette().small_section_title(),
    );
    // Its line takes no room, so the tooltip is as wide as its fields.
    title_row(ui, above, title, look, |ui, _| line_across(ui));
}

/// A title in the style and colour of its `look`, `above` below what is
/// above it, then the `rest` of its row.
fn title_row(
    ui: &mut egui::Ui,
    above: f32,
    title: &str,
    (style, color): (egui::TextStyle, sqyre_theme::Color),
    rest: impl FnOnce(&mut egui::Ui, egui::Response),
) {
    if ui.cursor().top() > ui.max_rect().top() {
        ui.add_space(above);
    }
    crate::layout::centred_row(ui, |ui| {
        let title = egui::RichText::new(title)
            .text_style(style)
            .color(crate::shell::to_egui_color(color))
            .strong();
        let title = ui.add(egui::Label::new(title).wrap());
        rest(ui, title);
    });
}

/// A line over the room `ui` has left in a row: to the panel's or popup's
/// edge when nothing stands there.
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
