//! The names of what the page shows, in the middle of the window's top row
//! (`shell.md`).

use std::ops::RangeInclusive;

use sqyre_theme::Theme;

use super::drawn::Measured;
use super::list::{rename_field, RowRename, RowRenameEvent};
use crate::path::{Path, Segment};

/// Stands between a name and the name of what it holds.
const BETWEEN: &str = "›";

/// One name of the title.
pub struct TitlePart<Id> {
    pub id: Id,
    /// Its accessible name, which says what it names.
    pub label: String,
    pub name: String,
    /// Whether a double click asks to rename it.
    pub editable: bool,
}

/// What the title's names did this frame.
pub struct TitleOutcome<Id> {
    /// The one double clicked, to be renamed.
    pub asked: Option<Id>,
    /// What the one being renamed did.
    pub renamed: Option<RowRenameEvent>,
}

/// How wide each of `natural` gets in `room`: what a narrow one leaves of
/// its even share goes to the wider ones.
fn shares(natural: &[f32], room: f32) -> Vec<f32> {
    if natural.iter().sum::<f32>() <= room {
        return natural.to_vec();
    }
    let even = room / natural.len() as f32;
    let spare: f32 = natural.iter().map(|width| (even - width).max(0.0)).sum();
    let wider = natural.iter().filter(|width| **width > even).count();
    let most = even + spare / wider.max(1) as f32;
    natural.iter().map(|width| width.min(most)).collect()
}

/// Show `parts` in the middle of the row `ui` lays out, cut short to stay
/// inside `free` of it. They take no room of the row. The one that `rename`
/// names is a field.
pub(crate) fn title<Id: PartialEq + Clone>(
    ui: &mut egui::Ui,
    theme: &Theme,
    path: &Path,
    free: RangeInclusive<f32>,
    parts: &[TitlePart<Id>],
    mut rename: Option<RowRename<'_, Id>>,
) -> TitleOutcome<Id> {
    let mut outcome = TitleOutcome {
        asked: None,
        renamed: None,
    };
    let gap = ui.spacing().item_spacing.x;
    let middle = egui::pos2(ui.max_rect().center().x, ui.min_rect().center().y);
    let room = 2.0 * (middle.x - free.start()).min(free.end() - middle.x) - 2.0 * gap;
    if parts.is_empty() || room <= 0.0 {
        return outcome;
    }
    let style = egui::TextStyle::Heading;
    let measured = |text: &str, style: &egui::TextStyle| {
        let font = style.resolve(ui.style());
        let text = Measured::text(ui, text, font, egui::Color32::WHITE);
        text.width().get()
    };
    let natural: Vec<f32> = parts
        .iter()
        .map(|part| match &rename {
            Some(rename) if rename.id == part.id => ui.spacing().text_edit_width,
            _ => measured(&part.name, &style),
        })
        .collect();
    let between = measured(BETWEEN, &egui::TextStyle::Body) + 2.0 * gap;
    let between = between * (parts.len() - 1) as f32;
    let widths = shares(&natural, (room - between).max(0.0));
    let height = super::pair_height(ui);
    let size = egui::vec2(widths.iter().sum::<f32>() + between, height);
    let row = egui::Layout::left_to_right(egui::Align::Center);
    let id = ui.make_persistent_id(path);
    let builder = egui::UiBuilder::new()
        .scope_id(id)
        .max_rect(egui::Rect::from_center_size(middle, size))
        .layout(row);
    let ui = &mut ui.new_child(builder);
    for (at, (part, width)) in parts.iter().zip(widths).enumerate() {
        if at > 0 {
            super::painted_text(ui, BETWEEN);
        }
        if let Some(rename) = rename.take_if(|rename| rename.id == part.id) {
            let field = path.child(Segment::Index(at));
            let size = egui::vec2(width, height);
            let shown = ui.allocate_ui_with_layout(size, row, |ui| {
                rename_field(ui, theme, id, &field, rename)
            });
            outcome.renamed = shown.inner;
        } else if name(ui, part, &style, width) {
            outcome.asked = Some(part.id.clone());
        }
    }
    outcome
}

/// One name as text; whether it was double clicked to be renamed.
fn name<Id>(ui: &mut egui::Ui, part: &TitlePart<Id>, style: &egui::TextStyle, width: f32) -> bool {
    let look = |text| {
        // Not selectable: a double click would select a word, and a drag
        // moves the window.
        let label = egui::Label::new(text).selectable(false).extend();
        if part.editable {
            label.sense(egui::Sense::click())
        } else {
            label
        }
    };
    let (label, cut) = super::elide::elided_label(ui, &part.name, style.clone(), width, look);
    super::labeled(&label, egui::Role::Label, true, &part.label);
    let mut tip = Vec::new();
    if cut {
        tip.push(part.name.as_str());
    }
    if part.editable {
        tip.push("Double-click to rename");
    }
    if !tip.is_empty() {
        crate::surface::tip(ui, &label, tip.join("\n"));
    }
    part.editable && label.double_clicked()
}

#[cfg(test)]
mod tests {
    use super::shares;

    #[test]
    fn a_short_name_leaves_its_room_to_a_long_one() {
        assert_eq!(shares(&[40.0, 50.0], 100.0), [40.0, 50.0]);
        assert_eq!(shares(&[20.0, 200.0], 100.0), [20.0, 80.0]);
        assert_eq!(shares(&[200.0, 20.0], 100.0), [80.0, 20.0]);
        assert_eq!(shares(&[200.0, 300.0], 100.0), [50.0, 50.0]);
        assert_eq!(shares(&[200.0], 100.0), [100.0]);
    }
}
