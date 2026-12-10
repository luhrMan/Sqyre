//! One action under edit in a floating tip — shared by the tree's edit tip
//! and the Add Action defaults edit.

use super::edit::paint_edit_fields;
use super::edit_header::paint_action_edit_header;
use crate::model::Draft;
use crate::paint_ctx::{CatalogPaint, EditFieldsCtx};
use crate::pickers::{ActivePicker, PickerResult};
use crate::widgets::ConfirmCancel;
use sqyre_domain::{Action, ActionKind};

/// A recorder a session can start from its fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recording {
    /// The chord recorder (continue keys, Nav chords, a Key's key).
    Chord,
    /// The screen color dropper (Find Pixel's target color).
    Color,
}

/// The draft against its baseline, the last save error, where the tip
/// opened, the field picker that owns the page's right panel while open,
/// and the recorder this session started, if its result is still due.
#[derive(Debug, Clone)]
pub struct ActionEditSession {
    pub(crate) draft: Draft<Action>,
    pub error: Option<String>,
    /// Screen position when edit opened (pinned, not mouse-follow).
    pub anchor: egui::Pos2,
    pub picker: ActivePicker,
    /// The recorder this session started and the pass it started in; its
    /// result comes back to the session that started it last.
    awaiting: Option<(Recording, u64)>,
}

impl ActionEditSession {
    pub(crate) fn new(action: Action, anchor: egui::Pos2) -> Self {
        Self {
            draft: Draft::new(action),
            error: None,
            anchor,
            picker: ActivePicker::None,
            awaiting: None,
        }
    }

    /// The action as edited so far.
    pub fn draft(&self) -> &Action {
        &self.draft.value
    }

    /// The pass in which this session started `recording`, while its result
    /// is still due.
    pub fn awaits(&self, recording: Recording) -> Option<u64> {
        match self.awaiting {
            Some((r, pass)) if r == recording => Some(pass),
            _ => None,
        }
    }

    /// This session started `recording` in pass `pass`.
    pub fn start(&mut self, recording: Recording, pass: u64) {
        self.awaiting = Some((recording, pass));
    }

    /// Stop waiting for `recording` (another session started it later).
    pub fn forget(&mut self, recording: Recording) {
        if self.awaits(recording).is_some() {
            self.awaiting = None;
        }
    }

    /// The chord this session recorded; true when the draft took it.
    pub fn take_recorded_chord(
        &mut self,
        recorded: Vec<sqyre_domain::Key>,
        target: crate::record::target::ChordRecordTarget,
    ) -> bool {
        self.forget(Recording::Chord);
        crate::record::target::apply_recorded_chord(&mut self.draft.value.kind, recorded, target)
    }

    /// The color this session sampled, or why sampling failed.
    pub fn take_recorded_color(&mut self, recorded: Result<String, String>) {
        self.forget(Recording::Color);
        match recorded {
            Ok(hex) => crate::record::target::apply_recorded_color(&mut self.draft.value.kind, hex),
            Err(msg) => self.error = Some(msg),
        }
    }

    /// Paint the open field picker into the right panel; a Save lands on the draft.
    pub fn paint_picker(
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

    /// The action's fields, editing the draft. A recorder its fields start
    /// is claimed for this session; a chord recorder that closed without a
    /// result is no longer awaited.
    pub(crate) fn paint_fields(&mut self, ui: &mut egui::Ui, fields: &mut EditFieldsCtx<'_>) {
        let chord_was_open = fields.bridges.chord_record.is_open();
        let color_was_armed = fields.bridges.screen_click.is_armed();
        paint_edit_fields(ui, &mut self.draft.value, &mut self.picker, fields);
        let pass = ui.ctx().cumulative_pass_nr();
        if !chord_was_open && fields.bridges.chord_record.is_open() {
            self.start(Recording::Chord, pass);
        } else if !color_was_armed && fields.bridges.screen_click.is_armed() {
            self.start(Recording::Color, pass);
        } else if !fields.bridges.chord_record.is_open() {
            self.forget(Recording::Chord);
        }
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
    use super::{ActionEditSession, Recording};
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

    struct Fields {
        session: ActionEditSession,
        catalog: sqyre_persist::ProgramCatalog,
        icons: crate::icons::cache::IconCache,
        previews: crate::preview_tooltip::PreviewTooltipCache,
        chord_record: crate::record::chord::ChordRecordUi,
        macro_hotkeys: sqyre_hotkeys::MacroHotkeyBridge,
        screen_click: sqyre_hotkeys::ScreenClickBridge,
        known_vars: sqyre_domain::KnownVariableNames,
    }

    fn fields_harness(action: Action) -> egui_kittest::Harness<'static, Fields> {
        crate::widgets::test_util::harness_ui(
            egui::vec2(700.0, 900.0),
            |ui, f: &mut Fields| {
                let mut fields = crate::paint_ctx::EditFieldsCtx {
                    paint: crate::paint_ctx::CatalogPaint {
                        catalog: sqyre_persist::CatalogView::from(&f.catalog),
                        icons: &mut f.icons,
                        previews: &mut f.previews,
                    },
                    bridges: crate::paint_ctx::RecordBridges {
                        chord_record: &mut f.chord_record,
                        macro_hotkeys: &f.macro_hotkeys,
                        screen_click: &f.screen_click,
                    },
                    vars: crate::paint_ctx::VarScope {
                        theme: crate::vars::VarTheme {
                            known_vars: &f.known_vars,
                            is_dark: true,
                        },
                        active_macro: None,
                    },
                    macros: &[],
                };
                f.session.paint_fields(ui, &mut fields);
            },
            Fields {
                session: ActionEditSession::new(action, egui::Pos2::ZERO),
                catalog: sqyre_persist::ProgramCatalog::default(),
                icons: crate::icons::cache::IconCache::new(),
                previews: crate::preview_tooltip::PreviewTooltipCache::without_capture(),
                chord_record: crate::record::chord::ChordRecordUi::default(),
                macro_hotkeys: sqyre_hotkeys::MacroHotkeyBridge::new(),
                screen_click: sqyre_hotkeys::ScreenClickBridge::new(),
                known_vars: sqyre_domain::KnownVariableNames::default(),
            },
        )
    }

    /// Recording a chord from a session's fields makes the session await it;
    /// closing the recorder without a chord ends the wait.
    #[test]
    fn a_session_awaits_the_chord_it_started_until_the_recorder_closes() {
        use egui_kittest::kittest::Queryable;

        let mut h = fields_harness(Action::blank(sqyre_domain::ActionType::NavigateKey));
        h.run();
        assert_eq!(h.state().session.awaits(Recording::Chord), None);
        h.get_by_label("Record hotkey").click();
        h.run();
        assert!(h.state().chord_record.is_open());
        assert!(h.state().session.awaits(Recording::Chord).is_some());

        let f = h.state_mut();
        f.chord_record.cancel(&f.macro_hotkeys);
        h.run();
        assert_eq!(h.state().session.awaits(Recording::Chord), None);
    }

    /// Arming the screen dropper from Find Pixel makes the session await
    /// the color; the color lands on its draft.
    #[test]
    fn a_session_awaits_the_color_it_started() {
        use egui_kittest::kittest::Queryable;

        let mut h = fields_harness(Action::blank(sqyre_domain::ActionType::FindPixel));
        h.run();
        h.get_by_label("Click on screen to sample pixel color")
            .click();
        h.run();
        assert!(h.state().session.awaits(Recording::Color).is_some());

        let session = &mut h.state_mut().session;
        session.take_recorded_color(Ok("ab12cd".into()));
        assert_eq!(session.awaits(Recording::Color), None);
        match &session.draft.value.kind {
            ActionKind::FindPixel(d) => assert_eq!(d.target_color, "ab12cd"),
            other => panic!("unexpected {other:?}"),
        }
    }
}
