//! One action under edit in a floating tip — shared by the tree's edit tip
//! and the Add Action defaults edit.

use super::edit::paint_edit_fields;
use super::edit_header::paint_action_edit_header;
use crate::model::Draft;
use crate::paint_ctx::{CatalogPaint, EditFieldsCtx};
use crate::pickers::{ActivePicker, PickerResult};
use crate::widgets::ConfirmCancel;
use sqyre_domain::{Action, ActionKind};

/// The draft against its baseline, the last save error, where the tip
/// opened, and the field picker that owns the page's right panel while open.
#[derive(Debug, Clone)]
pub struct ActionEditSession {
    pub(crate) draft: Draft<Action>,
    pub error: Option<String>,
    /// Screen position when edit opened (pinned, not mouse-follow).
    pub anchor: egui::Pos2,
    pub picker: ActivePicker,
}

impl ActionEditSession {
    pub(crate) fn new(action: Action, anchor: egui::Pos2) -> Self {
        Self {
            draft: Draft::new(action),
            error: None,
            anchor,
            picker: ActivePicker::None,
        }
    }

    /// Paint the open field picker into the right panel; a Save lands on the draft.
    pub(crate) fn paint_picker(
        &mut self,
        ui: &mut egui::Ui,
        paint: &mut CatalogPaint<'_>,
        macros: &[(String, Vec<String>)],
        compact_program_headers: bool,
    ) {
        let result = crate::pickers::paint_picker_panel(
            ui,
            &mut self.picker,
            paint,
            macros,
            compact_program_headers,
        );
        apply_picker_result(&mut self.draft.value, result);
    }

    /// Apply a chord from the chord recorder. Returns true when the draft took it.
    pub(crate) fn apply_recorded_chord(
        &mut self,
        recorded: Vec<sqyre_domain::Key>,
        target: crate::record::target::ChordRecordTarget,
    ) -> bool {
        crate::record::target::apply_recorded_chord(&mut self.draft.value.kind, recorded, target)
    }

    /// Apply a hex color from the Find Pixel screen dropper.
    pub(crate) fn apply_recorded_color(&mut self, recorded: String) {
        crate::record::target::apply_recorded_color(&mut self.draft.value.kind, recorded);
    }

    /// Esc steps back through the open field picker: a cell pick returns to
    /// its list, a list closes.
    pub(crate) fn escape_picker(&mut self) {
        match &mut self.picker {
            ActivePicker::Coord {
                cell_pick: cell @ Some(_),
                ..
            } => *cell = None,
            picker => *picker = ActivePicker::None,
        }
    }

    /// Type pill, optional subtitle, the save error, and Save (plus Close
    /// when `show_close`).
    pub(crate) fn paint_header(
        &self,
        ui: &mut egui::Ui,
        label: &str,
        pastel: egui::Color32,
        subtitle: Option<&str>,
        save_enabled: bool,
        show_close: bool,
    ) -> ConfirmCancel {
        paint_action_edit_header(
            ui,
            label,
            pastel,
            subtitle,
            self.error.as_deref(),
            save_enabled,
            show_close,
        )
    }

    /// The action's fields, editing the draft.
    pub(crate) fn paint_fields(&mut self, ui: &mut egui::Ui, fields: &mut EditFieldsCtx<'_>) {
        paint_edit_fields(ui, &mut self.draft.value, &mut self.picker, fields);
    }
}

fn apply_picker_result(draft: &mut Action, result: PickerResult) {
    {
        match result {
            PickerResult::None => {}
            PickerResult::Items {
                targets,
                target_tags,
            } => {
                if let ActionKind::ImageSearch(d) = &mut draft.kind {
                    d.targets = targets;
                    if let Some(next_tags) = target_tags {
                        d.target_tags = next_tags;
                    }
                }
            }
            PickerResult::Point(coord) => {
                if let ActionKind::Move { point, .. } = &mut draft.kind {
                    *point = coord;
                }
            }
            PickerResult::SearchArea(coord) => match &mut draft.kind {
                ActionKind::ImageSearch(d) => d.search_area = coord,
                ActionKind::Ocr(d) => d.search_area = coord,
                ActionKind::FindPixel(d) => d.search_area = coord,
                ActionKind::ForEachCell { cells, .. } => *cells = coord,
                _ => {}
            },
            PickerResult::MacroName(name) => {
                if let ActionKind::RunMacro { macro_name } = &mut draft.kind {
                    *macro_name = name;
                }
            }
            PickerResult::Window {
                process_path,
                window_title,
            } => {
                if let ActionKind::FocusWindow {
                    process_path: path,
                    window_title: title,
                    ..
                } = &mut draft.kind
                {
                    *path = process_path;
                    *title = window_title;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ActionEditSession;
    use crate::pickers::{ActivePicker, CollectionCellPick};
    use sqyre_domain::CoordKind;
    use sqyre_domain::{Action, ActionKind, ScalarValue};

    /// Esc backs out of a cell pick to its list, then closes the picker.
    #[test]
    fn escape_steps_back_through_the_picker() {
        let action = Action::new(ActionKind::timed_wait(ScalarValue::Int(1)));
        let mut s = ActionEditSession::new(action, egui::Pos2::ZERO);
        s.picker = ActivePicker::Coord {
            kind: CoordKind::SearchArea,
            search: String::new(),
            value: String::new(),
            cell_pick: Some(CollectionCellPick::new("Game", "Grid", 2, 2)),
            scroll_to_selection: false,
        };
        s.escape_picker();
        assert!(
            matches!(
                s.picker,
                ActivePicker::Coord {
                    cell_pick: None,
                    ..
                }
            ),
            "first Esc returns to the list"
        );
        s.escape_picker();
        assert!(!s.picker.is_open(), "second Esc closes the picker");
    }
}
