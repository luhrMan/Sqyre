//! A picker of options that need explaining (`lists.md`): each its name over
//! what it is for, in sections under a search.

use sqyre_domain::OwnSort;
use sqyre_theme::Theme;

use super::combo::{keep_width, searched_sections, sort_sections, Searched, NO_OPTIONS};
use super::drawn::Pen;
use super::list::text_matches;

/// One option, with what it is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DescribedOption {
    /// The section it stands in, with its neighbours of the same one.
    pub section: &'static str,
    pub label: &'static str,
    pub description: &'static str,
}

/// The contents of a popup that picks one of `options`, keyed by `id`, found
/// by name or by what stands in the description, and sorted inside their
/// sections. Returns the place of the one picked.
pub(crate) fn described_picker(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    list: &str,
    options: &[DescribedOption],
) -> Option<usize> {
    keep_width(ui, super::pair_cap(ui, 1));
    let of = Searched {
        id,
        list,
        empty: Some(NO_OPTIONS),
        add: None,
    };
    let find = |query: &str, sort: OwnSort| -> Vec<(usize, &DescribedOption)> {
        let matches = |option: &DescribedOption| {
            crate::name_matches(query, option.label) || text_matches(query, option.description)
        };
        let options = options.iter().enumerate();
        let mut found: Vec<_> = options.filter(|(_, option)| matches(option)).collect();
        let section = |(_, option): &(usize, &DescribedOption)| option.section;
        sort_sections(&mut found, sort, section, |(_, option)| option.label);
        found
    };
    let title = |(_, option): &(usize, &DescribedOption)| option.section;
    let picked = searched_sections(ui, theme, &of, find, title, 1, |ui, (_, option)| {
        option_row(ui, option)
    });
    picked.map(|(at, _)| at)
}

/// One option across the popup: its name, and under it what it is for on as
/// many lines as that takes.
fn option_row(ui: &mut egui::Ui, option: &DescribedOption) -> egui::Response {
    let padding = ui.spacing().button_padding;
    let width = ui.available_width();
    let font = |style: egui::TextStyle, ui: &egui::Ui| style.resolve(ui.style());
    let lay = |text: &str, font: egui::FontId, color: egui::Color32, ui: &egui::Ui| {
        let room = width - padding.x * 2.0;
        ui.painter().layout(text.to_owned(), font, color, room)
    };
    let plain = egui::Color32::PLACEHOLDER;
    let name = lay(option.label, font(egui::TextStyle::Body, ui), plain, ui);
    let plain_text = ui.visuals().text_color();
    let small = font(egui::TextStyle::Small, ui);
    let description = lay(option.description, small, plain_text, ui);
    let height = name.size().y + description.size().y + padding.y * 2.0;
    let row = super::button::button_box(ui, egui::vec2(width, height), true, false);

    let color = ui.visuals().strong_text_color();
    let at = row.rect.min + padding;
    let under = at + egui::vec2(0.0, name.size().y);
    let pen = Pen::new(ui.painter());
    pen.galley(at, name, color);
    pen.galley(under, description, plain_text);
    super::labeled(&row, egui::Role::Button, true, option.label);
    row
}
