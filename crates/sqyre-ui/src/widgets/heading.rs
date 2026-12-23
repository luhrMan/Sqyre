//! Section and group headings (`layout.md`): a section titles in
//! bold body size, a group in bold small; no other heading size
//! titles a section.

use sqyre_theme::Theme;

/// A section's title row: the bold body-size title, its weak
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
    crate::layout::centred_row(ui, |ui| {
        let title = ui.label(
            egui::RichText::new(title)
                .text_style(egui::TextStyle::Body)
                .strong(),
        );
        if let Some(count) = count {
            let weak = crate::shell::to_egui_color(theme.palette().text_muted);
            ui.label(egui::RichText::new(format!("({count})")).color(weak));
        }
        if !help.is_empty() {
            crate::surface::Surface::tooltip(&title).show(ui, |ui| {
                ui.label(help);
            });
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions);
    });
}

/// A group's title inside a section: bold small, nothing else.
/// Returns the title's response (a help tooltip anchors to it).
pub(crate) fn group_heading(ui: &mut egui::Ui, _theme: &Theme, title: &str) -> egui::Response {
    ui.label(
        egui::RichText::new(title)
            .text_style(egui::TextStyle::Small)
            .strong(),
    )
}
