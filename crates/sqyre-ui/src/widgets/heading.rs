//! Section and group headings (`layout.md`): a section titles in
//! the bold heading size, a group in bold body size; no other size
//! titles either.

use sqyre_theme::{Space, Theme};

/// A section's title row, a gap below what is above it: the title, its weak
/// `(n)` count when given, its `help` as a tooltip on the title,
/// and its actions at the right end of the row.
pub(crate) fn section_heading(
    ui: &mut egui::Ui,
    theme: &Theme,
    title: &str,
    count: Option<usize>,
    help: &str,
    actions: impl FnOnce(&mut egui::Ui),
) {
    if ui.cursor().top() > ui.max_rect().top() {
        ui.add_space(theme.space(Space::Lg));
    }
    crate::layout::centred_row(ui, |ui| {
        let title = egui::RichText::new(title)
            .text_style(egui::TextStyle::Heading)
            .strong();
        let title = ui.add(egui::Label::new(title).wrap());
        if let Some(count) = count {
            let weak = crate::shell::to_egui_color(theme.palette().text_muted);
            ui.label(egui::RichText::new(format!("({count})")).color(weak));
        }
        if !help.is_empty() {
            crate::surface::tip(ui, &title, help);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions);
    });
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
